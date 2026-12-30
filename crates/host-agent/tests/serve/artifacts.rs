//! The artifact sets of the runs: the object store of `HaveObjects` and `PutObject`, the phase `artifacts` of a run and
//! its tree in `BD_HOST_ARTIFACTS`, the budget of the store, and the store in the disk report and the trim

use super::{ALL_PHASES, Agent, World};
use host_link::digest::Sha256;
use host_link::proto::{ArtifactFile, ArtifactLink, ArtifactObject, ArtifactSet, Reply, Request, RunSpec, Stream};
use pretty_assertions::assert_eq;
use std::fs;
use std::os::unix::fs::PermissionsExt;

pub(super) fn sha256_of(bytes: &[u8]) -> String {
  let mut digest = Sha256::default();
  digest.update(bytes);
  digest.hex()
}

impl Agent<'_> {
  /// The objects of `bytes` that the store lacks
  fn missing(&self, objects: &[&[u8]]) -> Vec<String> {
    match self.reply(&Request::HaveObjects {
      sha256s: objects.iter().map(|bytes| sha256_of(bytes)).collect(),
    }) {
      Reply::Objects { missing } => missing,
      other => panic!("{other:?}"),
    }
  }

  /// Sends `bytes` as the object `sha256` of `size` bytes in a zstd stream, and answers the reply
  fn put_as(&self, sha256: &str, size: u64, bytes: &[u8]) -> Reply {
    self.stream(&Request::PutObject { sha256: sha256.to_owned(), size }, bytes)
  }

  /// Sends the zstd stream of `bytes` after `request`, and answers the reply
  fn stream(&self, request: &Request, bytes: &[u8]) -> Reply {
    let mut channel = self.ask(request);
    let mut stream = zstd::stream::read::Encoder::new(bytes, 3).expect("an encoder");
    channel.send_stream(&mut stream, &mut |_| {}).expect("the stream");
    loop {
      match channel.recv().expect("the reply") {
        Reply::Heartbeat { .. } => {}
        reply => return reply,
      }
    }
  }

  pub(super) fn put(&self, bytes: &[u8]) -> Reply {
    self.put_as(&sha256_of(bytes), bytes.len() as u64, bytes)
  }
}

impl World {
  fn object(&self, bytes: &[u8]) -> std::path::PathBuf {
    self.home.path().join(".cache/brd-host/objects").join(sha256_of(bytes))
  }
}

fn file(path: &str, bytes: &[u8], executable: bool) -> ArtifactFile {
  ArtifactFile {
    path: path.to_owned(),
    sha256: sha256_of(bytes),
    size: bytes.len() as u64,
    executable,
  }
}

/// An object goes up once, read-only, and a repeat transfers nothing; another size or SHA-256 than the request is
/// refused, and the store keeps no part of it
#[test]
fn an_object_goes_into_the_store_once_and_only_with_its_own_sha256() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  let binary: &[u8] = b"\x7fELF a test binary";
  assert_eq!(agent.missing(&[binary]), vec![sha256_of(binary)]);
  assert!(matches!(agent.put(binary), Reply::Done { message } if message.starts_with("stored the object")));
  assert_eq!(fs::read(world.object(binary)).expect("the object"), binary);
  assert_eq!(fs::metadata(world.object(binary)).expect("the object").permissions().mode() & 0o777, 0o400);
  assert_eq!(agent.missing(&[binary]), Vec::<String>::new(), "a repeat asks for nothing");
  assert!(matches!(agent.put(binary), Reply::Done { message } if message.ends_with("already")));

  let other: &[u8] = b"another binary";
  let refused = agent.put_as(&sha256_of(other), other.len() as u64, b"not the bytes of its name");
  assert!(
    matches!(&refused, Reply::Refused { code, message } if code == "bad_request" && message.contains("not the")),
    "{refused:?}"
  );
  assert!(!world.object(other).exists());
  let refused = agent.put_as("A", 1, b"a");
  assert!(matches!(&refused, Reply::Refused { code, .. } if code == "bad_request"), "{refused:?}");
  let staging = world.home.path().join(".cache/brd-host/objects/.staging");
  assert_eq!(fs::read_dir(&staging).map_or(0, Iterator::count), 0, "no staged part stays");
}

/// A run of an artifact set waits for its objects before its slot, in the phase `artifacts`, and its command finds a
/// copy of each in `BD_HOST_ARTIFACTS` with its executable bit; a write of the run to its copy leaves the object as it
/// was, and the tree goes at the end of the run. The disk report counts the store, and a trim deletes the objects that
/// no run that goes on names
#[test]
fn a_run_finds_the_copies_of_its_objects_in_bd_host_artifacts_and_the_tree_goes_at_its_end() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  let tool: &[u8] = b"#!/bin/sh\necho the tool ran\n";
  let data: &[u8] = b"the data\n";
  let set = ArtifactSet {
    files: vec![file("bin/tool", tool, true), file("data/x", data, false)],
    ..ArtifactSet::default()
  };
  // the start comes before the objects, as a client sends them beside its pack
  agent.start(RunSpec {
    artifacts: Some(set),
    ..world.spec(
      "1-1",
      r#"cat "$BD_HOST_ARTIFACTS/data/x" && "$BD_HOST_ARTIFACTS/bin/tool" && echo changed > "$BD_HOST_ARTIFACTS/data/x" && cat "$BD_HOST_ARTIFACTS/data/x""#,
    )
  });
  for object in [tool, data] {
    assert!(matches!(agent.put(object), Reply::Done { .. }));
  }
  let followed = agent.follow("1-1");
  assert_eq!(followed.end, Reply::Exit { code: 0 }, "{followed:?}; {}", agent.dump("1-1"));
  assert_eq!(followed.of(Stream::Stdout), ["the data", "the tool ran", "changed"]);
  let mut phases = vec!["artifacts"];
  phases.extend(ALL_PHASES);
  assert_eq!(followed.phase_names(), phases);
  assert!(
    followed
      .lines
      .iter()
      .any(|(_, line)| line.starts_with("brd-host: laid out the 2 files of the artifact set")),
    "{followed:?}"
  );
  assert_eq!(fs::read(world.object(data)).expect("the object"), data, "the write of the run changed its copy only");
  super::eventually("the tree of the run goes", || !world.run_dir("1-1").join("artifacts").exists());

  let Reply::Disk { report } = agent.reply(&Request::Disk { fresh: false }) else {
    panic!("no disk report");
  };
  assert_eq!(report["objects"]["objects"], 2, "{report}");
  assert_eq!(report["objects"]["max_bytes"], 20u64 << 30, "the default budget");
  let Reply::Trimmed { report } = agent.reply(&Request::Trim { max: None, plan: false }) else {
    panic!("no trim report");
  };
  assert_eq!(report["objects"]["removed"], 2, "no run that goes on names them: {report}");
  assert!(!world.object(tool).exists());
}

/// A set of more files than a start holds comes as a listing, and its objects many in one stream; the run finds every
/// file, its links and its empty directories
#[test]
fn a_run_of_a_listing_finds_a_tree_of_any_size_with_its_links() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  let contents: Vec<Vec<u8>> = (0..4200).map(|index| format!("file {index}\n").into_bytes()).collect();
  let set = ArtifactSet {
    files: contents.iter().enumerate().map(|(index, bytes)| file(&format!("tree/{index}"), bytes, false)).collect(),
    links: vec![ArtifactLink {
      path: "last".to_owned(),
      target: "tree/4199".to_owned(),
    }],
    dirs: vec!["empty".to_owned()],
    listing: None,
  };
  let object = |bytes: &[u8]| ArtifactObject {
    sha256: sha256_of(bytes),
    size: bytes.len() as u64,
  };
  let json = set.to_json();
  agent.start(RunSpec {
    artifacts: Some(ArtifactSet {
      listing: Some(object(&json)),
      ..ArtifactSet::default()
    }),
    ..world.spec(
      "1-1",
      r#"cd "$BD_HOST_ARTIFACTS" && ls tree | wc -l | tr -d ' ' && cat last && test -L last && test -d empty && echo whole"#,
    )
  });
  assert!(matches!(agent.put(&json), Reply::Done { .. }));
  let request = Request::PutObjects {
    objects: contents.iter().map(|bytes| object(bytes)).collect(),
  };
  let reply = agent.stream(&request, &contents.concat());
  assert!(matches!(&reply, Reply::Done { message } if message.starts_with("stored 4200 objects")), "{reply:?}");
  let followed = agent.follow("1-1");
  assert_eq!(followed.end, Reply::Exit { code: 0 }, "{followed:?}; {}", agent.dump("1-1"));
  assert_eq!(followed.of(Stream::Stdout), ["4200", "file 4199", "whole"]);
  let reply = agent.stream(&request, &contents.concat());
  assert!(matches!(&reply, Reply::Done { message } if message.ends_with("already")), "{reply:?}");
}

/// A run whose objects do not come ends with `artifacts_missing` after the stall time, before its heavy turn and its
/// slot: nothing ran, and it named no slot; its info says that it has a set, so a wait says that it waits for its files
#[test]
fn a_run_whose_objects_never_come_ends_with_artifacts_missing_before_its_slot() {
  let world = World::new(1, &[]);
  let agent = world.serve_with(&[("BD_HOST_TEST_OBJECTS_STALL_MS", "500")]);
  let never = ArtifactSet {
    files: vec![file("bin/never", b"never sent", true)],
    ..ArtifactSet::default()
  };
  let spec = RunSpec {
    heavy: true,
    artifacts: Some(never),
    ..world.spec("1-1", "exit 3")
  };
  agent.start(spec);
  let Reply::Runs { runs, .. } = agent.reply(&Request::Runs { run: Some("1-1".to_owned()) }) else {
    panic!("the runs of the agent");
  };
  assert!(!runs.is_empty() && runs.iter().all(|run| run.artifacts), "{runs:?}");
  let followed = agent.follow("1-1");
  let Reply::Refused { code, message } = &followed.end else {
    panic!("{followed:?}; {}", agent.dump("1-1"));
  };
  assert_eq!(code, "artifacts_missing");
  assert!(message.starts_with("1 of the 1 objects of the artifact set of the run (10 B) did not come"), "{message}");
  assert_eq!(followed.phase_names(), ["artifacts"], "no heavy turn, no slot, no command");
}

/// Past `branchdeck.hostObjectCacheMaxSize` of the global git config of the host a new object evicts the one used
/// longest ago, at its staging
#[test]
fn past_its_budget_the_store_evicts_the_object_used_longest_ago_at_the_staging() {
  let world = World::new(1, &[]);
  let config = world.home.path().join(".gitconfig");
  fs::write(&config, "[branchdeck]\n\thostObjectCacheMaxSize = 20\n").expect("the global config");
  let agent = world.serve_with(&[("GIT_CONFIG_GLOBAL", &config.to_string_lossy())]);
  let (first, second, third): (&[u8], &[u8], &[u8]) = (b"0123456789", b"abcdefghij", b"ABCDEFGHIJ");
  for object in [first, second] {
    assert!(matches!(agent.put(object), Reply::Done { .. }));
  }
  // a hit is a use: the first object is used last now
  assert_eq!(agent.missing(&[first]), Vec::<String>::new());
  assert!(matches!(agent.put(third), Reply::Done { .. }));
  assert_eq!(agent.missing(&[first, second, third]), vec![sha256_of(second)], "{}", world.serve_log());
  assert!(
    world.serve_log().contains("evicted 1 object(s) of the store, 10 B, used longest ago"),
    "{}",
    world.serve_log()
  );
}
