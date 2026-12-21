use super::Artifacts;
use crate::host::AgentInfo;
use host_link::digest::sha256_file;
use host_link::refusal::Code;
use pretty_assertions::assert_eq;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// Writes `files` into `dir` and a manifest of `entries` beside them, and answers the path of the manifest
pub(crate) fn manifest(dir: &Path, files: &[(&str, &str, bool)], entries: &str) -> std::path::PathBuf {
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
  assert!(refused(r#"{"path": "a"}"#).contains("not a JSON array of {\"path\", \"file\"}"));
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

/// Only an agent with the feature `artifacts` on the system and the processor of the client takes a run of an artifact
/// set: else `predates`, or `platform`
#[test]
fn only_an_agent_of_the_feature_and_of_this_platform_takes_an_artifact_set() {
  let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
  assert_eq!(Artifacts::fits("studio", &agent(&["artifacts"], os, arch)), Ok(()));
  let older = Artifacts::fits("studio", &agent(&["heavy"], os, arch)).unwrap_err();
  assert_eq!(older.code, Code::Predates);
  assert_eq!(
    older.message,
    "the agent on studio predates artifact sets, so it would run the command without the files of --artifacts: `brd-host upgrade studio` sends this build"
  );
  let other = Artifacts::fits("linux", &agent(&["artifacts"], "plan9", arch)).unwrap_err();
  assert_eq!(other.code, Code::Platform);
  assert_eq!(
    other.message,
    format!("linux is plan9 {arch}, and the files of --artifacts are of this client, {os} {arch}: they would not run there")
  );
  assert_eq!(Artifacts::fits("x", &agent(&["artifacts"], os, "m68k")).unwrap_err().code, Code::Platform);
}
