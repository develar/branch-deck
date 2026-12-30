use super::{Batch, Decoding, Limits, Store, WaitLimits, in_use, lay_out, remove_tree};
use crate::home::Home;
use crate::run::RunDir;
use host_link::digest::Sha256;
use host_link::proto::{ArtifactFile, ArtifactLink, ArtifactObject, ArtifactSet, RunSpec};
use host_link::refusal::Code;
use pretty_assertions::assert_eq;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, SystemTime};

fn sha256_of(bytes: &[u8]) -> String {
  let mut digest = Sha256::default();
  digest.update(bytes);
  digest.hex()
}

fn object(bytes: &[u8]) -> ArtifactObject {
  ArtifactObject {
    sha256: sha256_of(bytes),
    size: bytes.len() as u64,
  }
}

/// Puts `bytes` into the store through the zstd stream of a `PutObject`, as the agent takes it
fn put(store: &Store, bytes: &[u8], limits: Limits, keep: &HashSet<String>) -> String {
  let sha256 = sha256_of(bytes);
  let (reserve, _) = store.make_room(bytes.len() as u64, limits, keep).expect("room");
  let mut decoding = Decoding::new(store.batch(vec![object(bytes)], reserve).expect("staged")).expect("a decoder");
  decoding.write_all(&zstd::encode_all(bytes, 3).expect("compressed")).expect("written");
  decoding.finish().and_then(Batch::finish).expect("stored");
  sha256
}

const ROOMY: Limits = Limits { max_bytes: 1 << 30, min_free: 0 };

/// An object goes in by its zstd stream, read-only, and only with its own size and SHA-256; a staged file of a refused
/// one goes, and the store counts a hit as a use
#[test]
fn an_object_goes_in_by_its_stream_with_its_size_and_sha256_only() {
  let home = tempfile::tempdir().unwrap();
  let store = Store::of(&Home::new(home.path().to_path_buf()));
  let sha256 = put(&store, b"a test binary", ROOMY, &HashSet::new());
  assert_eq!(fs::read(store.path(&sha256)).unwrap(), b"a test binary");
  assert_eq!(fs::metadata(store.path(&sha256)).unwrap().permissions().mode() & 0o777, 0o400);
  let other = sha256_of(b"another");
  assert_eq!(store.missing(&[sha256, other.clone()]).unwrap(), vec![other.clone()]);
  assert_eq!(store.missing(&["A".repeat(64)]).unwrap_err().code, Code::BadRequest);

  let refuse = |claimed: &str, size: u64, bytes: &[u8]| {
    let (reserve, _) = store.make_room(size, ROOMY, &HashSet::new()).unwrap();
    let sha256 = claimed.to_owned();
    let mut decoding = Decoding::new(store.batch(vec![ArtifactObject { sha256, size }], reserve).unwrap()).unwrap();
    decoding.write_all(bytes).unwrap();
    decoding.finish().and_then(Batch::finish).unwrap_err()
  };
  let wrong = refuse(&other, 7, &zstd::encode_all(&b"nothing"[..], 3).unwrap());
  assert_eq!(wrong.code, Code::BadRequest);
  assert!(wrong.message.contains(&format!("not the {other} of the request")), "{}", wrong.message);
  let short = refuse(&other, 9, &zstd::encode_all(&b"another"[..], 3).unwrap());
  assert!(short.message.contains("has 7 bytes, not the 9 of the request"), "{}", short.message);
  let garbage = refuse(&other, 7, b"not zstd");
  assert!(garbage.message.contains("does not decompress"), "{}", garbage.message);
  assert!(!store.has(&other));
  assert_eq!(
    fs::read_dir(home.path().join(".cache/brd-host/objects/.staging")).unwrap().count(),
    0,
    "no staged file stays"
  );
}

/// The objects of one stream go in together, an empty one and one that the store has among them, or none of them does
/// when one does not match
#[test]
fn the_objects_of_one_stream_go_in_together_or_none_does() {
  let home = tempfile::tempdir().unwrap();
  let store = Store::of(&Home::new(home.path().to_path_buf()));
  let has = put(&store, b"here already", ROOMY, &HashSet::new());
  let send = |objects: Vec<ArtifactObject>, stream: &[u8]| {
    let (reserve, _) = store.make_room(100, ROOMY, &HashSet::new()).unwrap();
    let mut decoding = Decoding::new(store.batch(objects, reserve).unwrap()).unwrap();
    // chunks that end inside the objects
    for chunk in zstd::encode_all(stream, 3).unwrap().chunks(5) {
      decoding.write_all(chunk).unwrap();
    }
    decoding.finish().and_then(Batch::finish)
  };
  let objects = || vec![object(b"first"), object(b"here already"), object(b"second"), object(b"")];
  let refusal = send(objects(), b"firsthere alreadysecOnd").unwrap_err();
  assert_eq!(refusal.code, Code::BadRequest);
  assert!(refusal.message.contains(&sha256_of(b"second")), "{}", refusal.message);
  assert!(!store.has(&sha256_of(b"first")), "none of a refused stream");
  let short = send(objects(), b"firsthere alreadysec").unwrap_err();
  assert!(short.message.contains("has 3 bytes, not the 6 of the request"), "{}", short.message);
  let long = send(objects(), b"firsthere alreadysecond and more").unwrap_err();
  assert!(long.message.contains("goes on after its last object"), "{}", long.message);
  let staging = home.path().join(".cache/brd-host/objects/.staging");
  assert_eq!(fs::read_dir(&staging).unwrap().count(), 0, "no staged file stays");

  send(objects(), b"firsthere alreadysecond").unwrap();
  for (sha256, content) in [
    (sha256_of(b"first"), &b"first"[..]),
    (has, b"here already"),
    (sha256_of(b"second"), b"second"),
    (sha256_of(b""), b""),
  ] {
    assert_eq!(fs::read(store.path(&sha256)).unwrap(), content);
  }
}

/// The set of a listing gets its files, its links as they are and its empty directories, and the objects that the
/// listing of a run names stay in the store while the run goes on
#[test]
fn a_listing_lays_out_links_and_empty_directories_and_its_objects_stay_for_the_run() {
  let home = tempfile::tempdir().unwrap();
  let home = Home::new(home.path().to_path_buf());
  let store = Store::of(&home);
  let mut set = set_of(&[("A.app/Versions/1/tool", "a tool", true)], &store);
  set.links = [("A.app/Versions/Current", "1"), ("A.app/tool", "Versions/Current/tool"), ("bin/gone", "/nowhere")]
    .map(|(path, target)| ArtifactLink {
      path: path.to_owned(),
      target: target.to_owned(),
    })
    .to_vec();
  set.dirs = vec!["logs/old".to_owned()];
  let json = set.to_json();
  let start = ArtifactSet {
    listing: Some(object(&json)),
    ..ArtifactSet::default()
  };
  let run = RunDir::new(home.runs_dir().join("1-1"));
  fs::create_dir_all(run.path()).unwrap();
  let spec = RunSpec {
    run: "1-1".to_owned(),
    artifacts: Some(start.clone()),
    ..RunSpec::default()
  };
  fs::write(run.path().join("spec.json"), serde_json::to_vec(&spec).unwrap()).unwrap();
  let listing = sha256_of(&json);
  assert_eq!(in_use(&home), [listing.clone()].into(), "the listing did not come yet");
  put(&store, &json, ROOMY, &HashSet::new());
  let keep: HashSet<String> = [listing, sha256_of(b"a tool")].into();
  assert_eq!(in_use(&home), keep);
  assert_eq!(store.trim(&in_use(&home), false).removed, 0);

  assert!(lay_out(&home, &run, &start, SOON, &|| false, &mut |_| {}, Duration::from_mins(1)).unwrap());
  let tree = run.artifacts_path();
  assert_eq!(fs::read(tree.join("A.app/tool")).unwrap(), b"a tool", "through both links");
  assert_eq!(fs::read_link(tree.join("bin/gone")).unwrap().to_str(), Some("/nowhere"));
  assert!(tree.join("logs/old").is_dir());
  assert!(remove_tree(&run).unwrap());
}

/// Past its budget the store evicts the objects used longest ago, a hit counting as a use, but never one of a run that
/// goes on
#[test]
fn past_its_budget_the_store_evicts_the_objects_used_longest_ago_but_those_of_a_run() {
  let home = tempfile::tempdir().unwrap();
  let store = Store::of(&Home::new(home.path().to_path_buf()));
  let limits = Limits { max_bytes: 30, min_free: 0 };
  let old = put(&store, &[1; 10], limits, &HashSet::new());
  let kept = put(&store, &[2; 10], limits, &HashSet::new());
  let used = put(&store, &[3; 10], limits, &HashSet::new());
  let ago = |sha256: &str, seconds: u64| {
    File::open(store.path(sha256))
      .unwrap()
      .set_modified(SystemTime::now() - Duration::from_secs(seconds))
      .unwrap();
  };
  ago(&old, 300);
  ago(&kept, 400);
  ago(&used, 500);
  // a HaveObjects hit is a use
  assert_eq!(store.missing(std::slice::from_ref(&used)).unwrap(), Vec::<String>::new());
  let keep: HashSet<String> = [kept.clone()].into();
  let (_reserve, evicted) = store.make_room(10, limits, &keep).unwrap();
  assert_eq!(evicted.iter().map(|entry| entry.sha256.clone()).collect::<Vec<_>>(), vec![old.clone()]);
  assert!(!store.has(&old) && store.has(&kept) && store.has(&used));

  // the objects of a run stay over the budget, and a trim deletes every other one
  let (_reserve, evicted) = store.make_room(25, limits, &[kept.clone(), used.clone()].into()).unwrap();
  assert_eq!(evicted, Vec::new());
  assert_eq!(store.report(limits).objects, 2);
  let plan = store.trim(&keep, true);
  assert_eq!((plan.removed, plan.freed_bytes, store.has(&used)), (1, 10, true));
  let trimmed = store.trim(&keep, false);
  assert_eq!((trimmed.removed, store.has(&used), store.has(&kept)), (1, false, true));
}

fn set_of(files: &[(&str, &str, bool)], store: &Store) -> ArtifactSet {
  ArtifactSet {
    files: files
      .iter()
      .map(|(path, content, executable)| ArtifactFile {
        path: (*path).to_owned(),
        sha256: put(store, content.as_bytes(), ROOMY, &HashSet::new()),
        size: content.len() as u64,
        executable: *executable,
      })
      .collect(),
    ..ArtifactSet::default()
  }
}

const SOON: WaitLimits = WaitLimits {
  deadline: Duration::from_mins(1),
  stall: Duration::from_mins(1),
};

/// The phase `artifacts` copies each object into the tree of the run with its executable bit; a run that writes its
/// copy leaves the object as it was, and the end of the run removes the tree
#[test]
fn the_tree_of_a_run_is_a_copy_of_its_objects_that_the_run_may_change() {
  let home = tempfile::tempdir().unwrap();
  let home = Home::new(home.path().to_path_buf());
  let store = Store::of(&home);
  let set = set_of(
    &[("target/debug/deps/a-1", "binary a", true), ("target/meta.json", "{}", false), ("b", "binary a", false)],
    &store,
  );
  let run = RunDir::new(home.runs_dir().join("1-1"));
  fs::create_dir_all(run.path()).unwrap();
  let mut said = Vec::new();
  assert!(lay_out(&home, &run, &set, SOON, &|| false, &mut |line| said.push(line.to_owned()), Duration::from_mins(1)).unwrap());
  let tree = run.artifacts_path();
  let mode = |path: &str| fs::metadata(tree.join(path)).unwrap().permissions().mode() & 0o777;
  assert_eq!((mode("target/debug/deps/a-1"), mode("target/meta.json"), mode("b")), (0o700, 0o600, 0o600));
  assert_eq!(fs::metadata(tree.join("target/debug")).unwrap().permissions().mode() & 0o777, 0o700);
  assert_eq!(said, vec![format!("laid out the 3 files of the artifact set, 18 B, in {}", tree.display())]);

  fs::write(tree.join("target/debug/deps/a-1"), "changed by the run").unwrap();
  assert_eq!(fs::read(store.path(&set.files[0].sha256)).unwrap(), b"binary a", "the object stays");
  assert_eq!(fs::read(tree.join("b")).unwrap(), b"binary a");
  assert!(remove_tree(&run).unwrap());
  assert!(!tree.exists());
  assert!(!remove_tree(&run).unwrap(), "no tree, nothing to remove");
}

/// The wait of the phase ends with `artifacts_missing` when no object of the set comes for its stall time, and at once
/// on a stop
#[test]
fn a_set_whose_objects_do_not_come_ends_with_artifacts_missing() {
  let home = tempfile::tempdir().unwrap();
  let home = Home::new(home.path().to_path_buf());
  let store = Store::of(&home);
  let mut set = set_of(&[("a", "here", false)], &store);
  set.files.push(ArtifactFile {
    path: "b".to_owned(),
    sha256: sha256_of(b"never sent"),
    size: 10,
    executable: false,
  });
  let run = RunDir::new(home.runs_dir().join("1-1"));
  fs::create_dir_all(run.path()).unwrap();
  let stalled = WaitLimits {
    deadline: Duration::from_mins(1),
    stall: Duration::from_millis(300),
  };
  let refusal = lay_out(&home, &run, &set, stalled, &|| false, &mut |_| {}, Duration::from_mins(1)).unwrap_err();
  assert_eq!(refusal.code, Code::ArtifactsMissing);
  assert_eq!(
    refusal.message,
    "1 of the 2 objects of the artifact set of the run (10 B) did not come, and none came for 0.3 s, so its client is gone: nothing ran"
  );
  assert!(!run.artifacts_path().exists());
  assert!(
    !lay_out(&home, &run, &set, SOON, &|| true, &mut |_| {}, Duration::from_mins(1)).unwrap(),
    "a stop ends the wait"
  );
}

/// A staged file that a stop of the agent left goes after an hour
#[test]
fn the_cleanup_removes_a_staged_object_that_a_stop_left() {
  let home = tempfile::tempdir().unwrap();
  let store = Store::of(&Home::new(home.path().to_path_buf()));
  // the staged file of an upload that a stop of the agent cut, as no drop ran
  let staging = home.path().join(".cache/brd-host/objects/.staging");
  fs::create_dir_all(&staging).unwrap();
  fs::write(staging.join(format!("{}.1-0", sha256_of(b"cut"))), b"c").unwrap();
  assert_eq!(store.sweep_staging(SystemTime::now()), Vec::<String>::new(), "a recent one may be an upload that goes on");
  let lines = store.sweep_staging(SystemTime::now() + Duration::from_hours(2));
  assert_eq!(lines.len(), 1, "{lines:?}");
  assert_eq!(fs::read_dir(&staging).unwrap().count(), 0);
}
