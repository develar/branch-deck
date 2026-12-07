use crate::checks::parse_patronus_checks;
use pretty_assertions::assert_eq;

/// Checks as the file of a large monorepo writes them, their rules cut to the shapes it has: anchored directories,
/// a name at any depth, `*` of the files of one directory, the negations of the documentation after them, an optional
/// check, a check of every change
const CONFIG: &str = r#"version: "1.0"
checks:
- configurationId: "product_main_Editor_Tests_Aggregator"
  attempts: 3
  executeOnChanges:
  - ".idea/libraries/**"
  - "cpp/*"
  - "plugins/editor/**"
  - ".bazelrc"
  - "!/**/[Dd]ocs/**/*.md"
  - "!/**/README.[Mm][Dd]"
  - "!/.patronus/**.md"
  massiveBuildFailureDetector:
    enabled: true
  name: "Editor Tests"
  passParams: {}
- configurationId: "product_main_AssistantTestsCheck"
  executeOnChanges:
  - "plugins/assistant/**"
  - "build/"
  name: "Assistant Tests"
- configurationId: "product_main_EditorUiTestsOptional"
  executeOnChanges:
  - "plugins/editor/**"
  optional: true
  name: "Editor UI Tests Optional"
  group:
    id: "editor"
- configurationId: "product_main_StrictInspections"
  name: "Strict Inspections"
mergeCommitPolicy:
  allowedPaths: []
"#;

fn started(paths: &[&str]) -> Vec<String> {
  let checks = parse_patronus_checks(CONFIG).unwrap();
  checks.started_by(paths).map(|check| check.name.clone()).collect()
}

/// The last rule that matches decides: a file of the editor plugin starts its checks and the one of every change, its
/// documentation only the one of every change; a rule anchors at the root, a name matches at any depth, `*` the files of
/// one directory, a trailing `/` no file
#[test]
fn a_change_starts_the_checks_whose_last_matching_rule_is_not_negated() {
  let editor = ["Editor Tests", "Editor UI Tests Optional", "Strict Inspections"];
  assert_eq!(started(&["plugins/editor/core/src/Session.kt"]), editor);
  assert_eq!(started(&["plugins/editor/docs/guide/Start.md"]), ["Editor UI Tests Optional", "Strict Inspections"]);
  assert_eq!(started(&["plugins/editor/README.md"]), ["Editor UI Tests Optional", "Strict Inspections"]);
  assert_eq!(started(&["cpp/build.gradle"]), ["Editor Tests", "Strict Inspections"]);
  assert_eq!(started(&["cpp/core/src/A.kt"]), ["Strict Inspections"], "`*` is one directory");
  assert_eq!(started(&["a/b/.bazelrc"]), ["Editor Tests", "Strict Inspections"], "a name at any depth");
  assert_eq!(started(&["xplugins/editor/A.kt"]), ["Strict Inspections"], "anchored at the root");
  assert_eq!(started(&["build/src/A.kt"]), ["Strict Inspections"], "a directory rule matches no file");
  assert_eq!(started(&[".idea/libraries"]), ["Strict Inspections"], "a trailing `**` is what is inside");
  assert_eq!(started(&[".patronus/rules.md"]), ["Strict Inspections"], "`**` inside a segment is `*`");
  assert_eq!(
    started(&["plugins/assistant/A.kt", "plugins/editor/B.kt"]),
    ["Editor Tests", "Assistant Tests", "Editor UI Tests Optional", "Strict Inspections"]
  );
}

/// What the price reads of a check: its id, its name (the id without one) and whether it is optional
#[test]
fn a_check_has_its_id_its_name_and_whether_it_is_optional() {
  let checks = parse_patronus_checks(CONFIG).unwrap();
  let read: Vec<(&str, &str, bool)> = checks
    .checks
    .iter()
    .map(|check| (check.configuration_id.as_str(), check.name.as_str(), check.optional))
    .collect();
  assert_eq!(
    read,
    [
      ("product_main_Editor_Tests_Aggregator", "Editor Tests", false),
      ("product_main_AssistantTestsCheck", "Assistant Tests", false),
      ("product_main_EditorUiTestsOptional", "Editor UI Tests Optional", true),
      ("product_main_StrictInspections", "Strict Inspections", false),
    ]
  );
}

/// The checks fail open: a file without them, or one that does not parse, is the reason they are unknown
#[test]
fn checks_that_cannot_be_read_are_unknown_with_the_reason() {
  assert_eq!(parse_patronus_checks("version: \"1.0\"\n").unwrap_err(), ".patronus/config.yaml has no checks");
  let broken = parse_patronus_checks("checks:\n- name: \"no id\"\n").unwrap_err();
  assert!(broken.starts_with("checks of .patronus/config.yaml does not parse"), "{broken}");
}
