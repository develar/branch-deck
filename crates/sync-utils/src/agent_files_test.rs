use crate::agent_files::{Bundle, Found};
use pretty_assertions::assert_eq;
use std::fs;

const MARKER: &str = ".test.sha256";
const OLD: Bundle = Bundle {
  marker: MARKER,
  files: &[("SKILL.md", "old"), ("references/gone.md", "old reference")],
};
const NEW: Bundle = Bundle {
  marker: MARKER,
  files: &[("SKILL.md", "new")],
};

#[test]
fn a_marker_path_that_no_file_of_a_bundle_can_have_counts_as_no_line() {
  let dir = tempfile::tempdir().unwrap();
  let sha256 = "a".repeat(64);
  let paths = [
    "SKILL.md",
    "references/spec.md",
    "index.ts",
    "references/a.ts",
    ".hidden.ts",
    "../a.ts",
    "../escape.md",
    "/abs.md",
    "C:x.md",
    "references/../x.md",
    "references/.hidden.md",
    "references/a/b.md",
    "references/a\\b.md",
    "references/.md",
    "notes.md",
    "references/spec.txt",
  ];
  let marker: String = paths.iter().map(|path| format!("{sha256}  {path}\n")).chain(["not a line\n".to_owned()]).collect();
  fs::write(dir.path().join(MARKER), marker).unwrap();
  assert_eq!(NEW.marked(dir.path()), ["SKILL.md", "index.ts", "references/spec.md"]);
}

/// A build replaces the files of another one and removes what it lacks itself; a removal takes only the files of the
/// install, and the directory with the last of them
#[test]
fn a_build_replaces_another_one_and_a_removal_keeps_the_files_of_the_user() {
  let home = tempfile::tempdir().unwrap();
  let dir = home.path().join("skill");
  assert_eq!(NEW.found_in(&dir).unwrap(), Found::Missing);
  OLD.write(&dir, &[]).unwrap();
  let Found::Other { paths, build } = NEW.found_in(&dir).unwrap() else {
    panic!("a copy of another build")
  };
  assert_eq!(build, OLD.build());
  NEW.write(&dir, &paths).unwrap();
  assert_eq!(NEW.found_in(&dir).unwrap(), Found::Current);
  assert!(!dir.join("references/gone.md").exists());

  fs::write(dir.join("notes.md"), "mine").unwrap();
  NEW.remove(&dir, &NEW.marked(&dir)).unwrap();
  assert_eq!(NEW.found_in(&dir).unwrap(), Found::Missing);
  assert!(dir.join("notes.md").exists());
  fs::remove_file(dir.join("notes.md")).unwrap();
  NEW.write(&dir, &[]).unwrap();
  NEW.remove(&dir, &NEW.marked(&dir)).unwrap();
  assert!(!dir.exists());
}

#[test]
fn a_file_changed_or_missing_or_a_copy_without_a_marker_is_edited() {
  let dir = tempfile::tempdir().unwrap();
  let dir = dir.path();
  fs::write(dir.join("SKILL.md"), "by hand").unwrap();
  assert_eq!(NEW.found_in(dir).unwrap(), Found::Edited(format!("no {MARKER}")));
  OLD.write(dir, &[]).unwrap();
  fs::write(dir.join("SKILL.md"), "by hand").unwrap();
  fs::remove_file(dir.join("references/gone.md")).unwrap();
  assert_eq!(NEW.found_in(dir).unwrap(), Found::Edited("SKILL.md, references/gone.md is missing".to_string()));
}
