use super::{Artifacts, Contents, PARCEL_BYTES, PARCEL_OBJECTS, Source, native_platforms, parcels_of};
use crate::host::AgentInfo;
use host_link::digest::sha256_file;
use host_link::proto::{ArtifactObject, ArtifactSet};
use host_link::refusal::Code;
use pretty_assertions::assert_eq;
use std::fs;
use std::io::Read as _;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Writes `files` into `dir` and a manifest of `entries` beside them, and answers the path of the manifest
pub(crate) fn manifest(dir: &Path, files: &[(&str, &str, bool)], entries: &str) -> PathBuf {
  for (name, content, executable) in files {
    let path = dir.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, content).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(if *executable { 0o755 } else { 0o644 })).unwrap();
  }
  let path = dir.join("manifest.json");
  fs::write(&path, entries).unwrap();
  path
}

/// A manifest names each file of the set by its path in the set and a local file below the directory of the manifest;
/// each file gets its SHA-256, its size and its executable bit, and two files of one content share one object
#[test]
fn a_manifest_names_the_files_of_the_set_and_each_gets_its_sha256() {
  let dir = tempfile::tempdir().unwrap();
  let path = manifest(
    dir.path(),
    &[("target/debug/deps/a-1", "binary a", true), ("target/meta.json", "{}", false)],
    r#"[{"path": "target/debug/deps/a-1", "file": "target/debug/deps/a-1"}, {"path": "meta.json", "file": "target/meta.json"}, {"path": "again", "file": "target/debug/deps/a-1"}]"#,
  );
  let artifacts = Artifacts::read(&path).unwrap();
  let binary = sha256_file(&dir.path().join("target/debug/deps/a-1")).unwrap();
  let files: Vec<(&str, &str, u64, bool)> = artifacts
    .set
    .files
    .iter()
    .map(|file| (file.path.as_str(), file.sha256.as_str(), file.size, file.executable))
    .collect();
  assert_eq!(
    files,
    vec![
      ("target/debug/deps/a-1", binary.as_str(), 8, true),
      ("meta.json", sha256_file(&dir.path().join("target/meta.json")).unwrap().as_str(), 2, false),
      ("again", binary.as_str(), 8, true),
    ]
  );
  assert_eq!(artifacts.set.objects().len(), 2);
}

/// A manifest that is not of its shape, a file that is not there and a set that cannot be laid out refuse with
/// `usage`, before anything goes to a host
#[test]
fn a_manifest_of_another_shape_or_a_missing_file_refuses_with_usage() {
  let dir = tempfile::tempdir().unwrap();
  let refused = |entries: &str| {
    let refusal = Artifacts::read(&manifest(dir.path(), &[("a", "a", false)], entries)).unwrap_err();
    assert_eq!(refusal.code, Code::Usage, "{}", refusal.message);
    refusal.message
  };
  assert!(refused(r#"{"path": "a"}"#).contains("neither a directory nor a JSON array of {\"path\", \"file\"}"));
  assert!(refused(r#"[{"path": "a", "file": "a", "mode": 7}]"#).contains("unknown field"));
  assert!(refused(r#"[{"path": "b", "file": "missing"}]"#).contains("cannot read"));
  assert!(refused(r#"[{"path": "../a", "file": "a"}]"#).contains("is not a relative path inside the set"));
  assert!(refused(r#"[{"path": "a", "file": "a"}, {"path": "a", "file": "a"}]"#).contains("the path a is in the set twice"));
  let missing = Artifacts::read(&dir.path().join("nowhere.json")).unwrap_err();
  assert_eq!(missing.code, Code::Usage);
}

fn agent(features: &[&str], os: &str, arch: &str) -> AgentInfo {
  AgentInfo {
    version: "0.37.0".to_owned(),
    schema: 1,
    os: os.to_owned(),
    arch: arch.to_owned(),
    features: features.iter().map(|feature| (*feature).to_owned()).collect(),
    build: None,
    address: "127.0.0.1:7742".parse().unwrap(),
    profile: None,
  }
}

/// The start of a native binary of the platform of the test, which [`native_platforms`] reads
pub(crate) fn native_binary() -> Vec<u8> {
  let mut head = vec![0u8; 64];
  if cfg!(target_os = "macos") {
    head[..4].copy_from_slice(&[0xcf, 0xfa, 0xed, 0xfe]);
    head[4..8].copy_from_slice(if cfg!(target_arch = "aarch64") { &[0x0c, 0, 0, 1] } else { &[0x07, 0, 0, 1] });
  } else {
    head[..4].copy_from_slice(b"\x7fELF");
    head[18] = if cfg!(target_arch = "aarch64") { 0xb7 } else { 0x3e };
  }
  head
}

/// Only an agent with the feature `artifacts` takes a run of an artifact set, and only one with `artifact_trees` a set
/// that no start holds: else `predates`
#[test]
fn only_an_agent_of_the_features_of_the_set_takes_it() {
  let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
  let dir = tempfile::tempdir().unwrap();
  fs::write(dir.path().join("a"), "data").unwrap();
  let plain = Artifacts::read(dir.path()).unwrap();
  assert_eq!(plain.fits("studio", &agent(&["artifacts"], os, arch)), Ok(()));
  let older = plain.fits("studio", &agent(&["heavy"], os, arch)).unwrap_err();
  assert_eq!(older.code, Code::Predates);
  assert_eq!(
    older.message,
    "the agent on studio predates artifact sets, so it would run the command without the files of --artifacts: `brd-host upgrade studio` sends this build"
  );
  symlink("a", dir.path().join("b")).unwrap();
  let linked = Artifacts::read(dir.path()).unwrap();
  let older = linked.fits("studio", &agent(&["artifacts"], os, arch)).unwrap_err();
  assert_eq!(older.code, Code::Predates);
  assert_eq!(
    older.message,
    "the agent on studio predates the set of --artifacts: it has 1 symbolic links; `brd-host upgrade studio` sends this build, which takes a set of any size"
  );
  assert_eq!(linked.fits("studio", &agent(&["artifacts", "artifact_trees"], os, arch)), Ok(()));
}

/// Data and scripts go to a host of any platform. A set with native binaries of the platform of this client goes to
/// another one only with a binary of that platform beside them, else it refuses with `platform`
#[test]
fn a_set_goes_to_another_platform_unless_its_binaries_run_only_here() {
  let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
  let dir = tempfile::tempdir().unwrap();
  fs::write(dir.path().join("run.sh"), "#!/bin/sh\n").unwrap();
  let agent = |os: &str, arch: &str| agent(&["artifacts"], os, arch);
  assert_eq!(Artifacts::read(dir.path()).unwrap().fits("linux", &agent("linux", "riscv64")), Ok(()));
  fs::write(dir.path().join("tool"), native_binary()).unwrap();
  let native = Artifacts::read(dir.path()).unwrap();
  assert_eq!(native.fits("studio", &agent(os, arch)), Ok(()));
  let other = native.fits("linux", &agent("plan9", arch)).unwrap_err();
  assert_eq!(other.code, Code::Platform);
  assert_eq!(
    other.message,
    format!("linux is plan9 {arch}, and the binaries of --artifacts are of this client, {os} {arch}: they would not run there")
  );
  assert_eq!(native.fits("x", &agent(os, "m68k")).unwrap_err().code, Code::Platform);
  // a build for the host beside a tool of this machine
  let (elsewhere, elf) = if cfg!(target_arch = "aarch64") { ("x86_64", 0x3e) } else { ("aarch64", 0xb7) };
  let mut binary = b"\x7fELF".to_vec();
  binary.resize(64, 0);
  binary[18] = elf;
  fs::write(dir.path().join("server"), binary).unwrap();
  assert_eq!(Artifacts::read(dir.path()).unwrap().fits("linux", &agent("linux", elsewhere)), Ok(()));
}

/// The header of a file names the platforms of a native binary, both of a universal one, and none for a class file of
/// Java, which starts with the bytes of a universal binary
#[test]
fn a_native_binary_names_its_platforms_by_its_header() {
  let universal = |count: u32, cpus: &[u32]| {
    let mut head = vec![0xca, 0xfe, 0xba, 0xbe];
    head.extend(count.to_be_bytes());
    for cpu in cpus {
      head.extend(cpu.to_be_bytes());
      head.extend([0; 16]);
    }
    head
  };
  assert_eq!(native_platforms(&native_binary()), vec![(std::env::consts::OS, std::env::consts::ARCH)]);
  assert_eq!(
    native_platforms(&universal(2, &[0x0100_0007, 0x0100_000c])),
    vec![("macos", "x86_64"), ("macos", "aarch64")]
  );
  assert_eq!(native_platforms(&universal(65, &[0x0100_0007])), Vec::new(), "a class file of Java 21");
  for text in [&b"#!/bin/sh"[..], b"", b"\x7fEL", b"\x7fELF"] {
    assert_eq!(native_platforms(text), Vec::new());
  }
}

/// A directory is a set of its whole content, by itself at the root of the set or below the path of its manifest entry:
/// its links as they are, never followed, its executable bits and its empty directories
#[test]
fn a_directory_is_a_set_with_its_links_and_empty_directories() {
  let dir = tempfile::tempdir().unwrap();
  let app = dir.path().join("A.app");
  fs::create_dir_all(app.join("Versions/1")).unwrap();
  fs::create_dir_all(app.join("empty")).unwrap();
  fs::write(app.join("Versions/1/tool"), "a tool").unwrap();
  fs::set_permissions(app.join("Versions/1/tool"), fs::Permissions::from_mode(0o755)).unwrap();
  fs::write(app.join(".hidden"), "").unwrap();
  symlink("1", app.join("Versions/Current")).unwrap();
  // a link to a directory above would never end when followed
  symlink("..", app.join("up")).unwrap();
  let shape = |set: &ArtifactSet| {
    let files: Vec<_> = set.files.iter().map(|file| (file.path.clone(), file.size, file.executable)).collect();
    let links: Vec<_> = set.links.iter().map(|link| format!("{} -> {}", link.path, link.target)).collect();
    (files, links, set.dirs.clone())
  };
  let whole = Artifacts::read(&app).unwrap();
  assert_eq!(
    shape(&whole.set),
    (
      vec![(".hidden".to_owned(), 0, false), ("Versions/1/tool".to_owned(), 6, true)],
      vec!["Versions/Current -> 1".to_owned(), "up -> ..".to_owned()],
      vec!["empty".to_owned()]
    )
  );
  let manifest = dir.path().join("manifest.json");
  fs::write(&manifest, r#"[{"path": "ide/before", "file": "A.app"}, {"path": "tool", "file": "A.app/Versions/1/tool"}]"#).unwrap();
  let below = Artifacts::read(&manifest).unwrap();
  assert_eq!(
    shape(&below.set),
    (
      vec![
        ("ide/before/.hidden".to_owned(), 0, false),
        ("ide/before/Versions/1/tool".to_owned(), 6, true),
        ("tool".to_owned(), 6, true)
      ],
      vec!["ide/before/Versions/Current -> 1".to_owned(), "ide/before/up -> ..".to_owned()],
      vec!["ide/before/empty".to_owned()]
    )
  );
  assert_eq!(below.set.objects().len(), 2, "the tool is one object");
}

/// Small objects share a parcel up to its bytes and its count, a larger one goes alone, and an older agent gets one
/// object at a time
#[test]
fn small_objects_share_a_parcel_and_an_older_agent_gets_one_at_a_time() {
  let objects = |sizes: &[u64]| -> Vec<(ArtifactObject, Source)> {
    sizes
      .iter()
      .map(|size| {
        let object = ArtifactObject {
          sha256: String::new(),
          size: *size,
        };
        (object, Source::File(PathBuf::new()))
      })
      .collect()
  };
  let counts = |sizes: &[u64], trees: bool| parcels_of(objects(sizes), trees).iter().map(Vec::len).collect::<Vec<_>>();
  assert_eq!(counts(&[1, 2, PARCEL_BYTES - 3, 1, PARCEL_BYTES * 40, 1], true), [3, 1, 1, 1]);
  assert_eq!(counts(&vec![0; PARCEL_OBJECTS + 1], true), [PARCEL_OBJECTS, 1]);
  assert_eq!(counts(&[1, 2, 3], false), [1, 1, 1]);
  assert_eq!(counts(&[], true), Vec::<usize>::new());
}

/// The contents of a parcel come one after another; a file that changed after its hash ends them with an error that
/// names it
#[test]
fn the_contents_of_a_parcel_end_with_an_error_at_a_file_that_changed() {
  let dir = tempfile::tempdir().unwrap();
  let read = |after: &str| {
    for (name, content) in [("a", "first"), ("b", ""), ("c", "second")] {
      fs::write(dir.path().join(name), content).unwrap();
    }
    let parcel = ["a", "b", "c"].map(|name| {
      let path = dir.path().join(name);
      let object = ArtifactObject {
        sha256: sha256_file(&path).unwrap(),
        size: fs::metadata(&path).unwrap().len(),
      };
      (object, Source::File(path))
    });
    fs::write(dir.path().join("c"), after).unwrap();
    let mut contents = Contents {
      parcel: parcel.to_vec().into(),
      current: None,
      read: Arc::default(),
    };
    let mut bytes = Vec::new();
    contents.read_to_end(&mut bytes).map(|_| bytes).map_err(|error| error.to_string())
  };
  assert_eq!(read("second"), Ok(b"firstsecond".to_vec()));
  let changed = format!("{} changed after its hash, so nothing ran", dir.path().join("c").display());
  assert_eq!(read("secOnd"), Err(changed.clone()));
  assert_eq!(read("sec"), Err(changed));
}
