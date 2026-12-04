use crate::affected::{Part, Reach, Selection, Tests, select};
use crate::lib_test::repository_of;
use serde_json::json;

/// A spec whose front matter lists `targets` and whose body links `tests`, each `<file> (`<title>`)`
fn spec_of(targets: &[&str], tests: &[&str]) -> String {
  let mut lines = vec!["---".to_string(), "name: Example".to_string(), "targets:".to_string()];
  lines.extend(targets.iter().map(|target| format!("  - {target}")));
  lines.extend(["---".to_string(), String::new(), "- A requirement.".to_string()]);
  lines.extend(tests.iter().map(|test| format!("  [@test] {test}")));
  lines.join("\n")
}

/// The spec files the repository's fixtures hold beside the ones a test names
const OTHER_SPEC_FILES: &[(&str, &str)] = &[
  ("tests/e2e/other/one.spec.ts", "test(\"one\", () => {})\n"),
  ("tests/e2e/other/two.spec.ts", "test(\"two\", () => {})\n"),
  ("tests/e2e/other/three.spec.ts", "test(\"three\", () => {})\n"),
  ("tests/e2e/other/four.spec.ts", "test(\"four\", () => {})\n"),
  ("tests/e2e/other/five.spec.ts", "test(\"five\", () => {})\n"),
  ("tests/e2e/other/six.spec.ts", "test(\"six\", () => {})\n"),
];

/// The repository of `files` and the other spec files
fn repository_with_others(files: &[(&str, &str)]) -> tempfile::TempDir {
  repository_of(&[files, OTHER_SPEC_FILES].concat())
}

/// The selection of the changed `paths` in the repository at `root`
fn selection_of(root: &tempfile::TempDir, paths: &[&str]) -> Selection {
  select(root.path(), &paths.iter().map(|path| (*path).to_string()).collect::<Vec<_>>())
}

/// The tests as one line: each spec file, the titles of one run in part in brackets
fn line_of(tests: &Tests) -> String {
  tests
    .iter()
    .map(|(file, part)| match part {
      Part::All => file.clone(),
      Part::Titles(titles) => format!("{file}[{}]", titles.iter().cloned().collect::<Vec<_>>().join("|")),
    })
    .collect::<Vec<_>>()
    .join(" ")
}

/// What each changed path reached and why: `whole`, `none` or the tests (`line_of`)
fn reaches(selection: &Selection) -> Vec<(String, String, String)> {
  selection
    .changes
    .iter()
    .map(|change| {
      let reach = match &change.reach {
        Reach::Whole => "whole".to_string(),
        Reach::None => "none".to_string(),
        Reach::Tests { tests, .. } => line_of(tests),
      };
      (change.path.clone(), reach, change.why.clone())
    })
    .collect()
}

/// The owned triple of a reach
fn reach(path: &str, files: &str, why: &str) -> (String, String, String) {
  (path.to_string(), files.to_string(), why.to_string())
}

#[test]
fn a_changed_target_reaches_the_titles_its_specs_link_and_every_test_of_a_spec_file_whose_header_names_one() {
  let root = repository_with_others(&[
    ("src/presenters/row.ts", ""),
    (
      "openspec/specs/branch/row/spec.md",
      &spec_of(
        &["src/presenters/row.ts"],
        &[
          "tests/e2e/row/row.spec.ts (`shows the row`)",
          "tests/e2e/row/row.spec.ts (`hides the \"row\"`, `shows the row`)",
          "tests/e2e/rows/rows.spec.ts (`shows ${count} rows`)",
        ],
      ),
    ),
    ("tests/e2e/row/row.spec.ts", "test(\"shows the row\", () => {})\n"),
    ("tests/e2e/rows/rows.spec.ts", ""),
    (
      "tests/e2e/layout/layout.spec.ts",
      "// @spec openspec/specs/area/layout/spec.md\n// @spec openspec/specs/branch/row/spec.md\nimport { test } from \"x\"\n",
    ),
    ("tests/e2e/late/late.spec.ts", "import { test } from \"x\"\n// @spec openspec/specs/branch/row/spec.md\n"),
  ]);
  let selection = selection_of(&root, &["src/presenters/row.ts"]);
  assert_eq!(
    reaches(&selection),
    [reach(
      "src/presenters/row.ts",
      "tests/e2e/layout/layout.spec.ts tests/e2e/row/row.spec.ts[hides the \"row\"|shows the row] tests/e2e/rows/rows.spec.ts",
      "a target of branch/row"
    )],
    "a title of a template literal runs every test of its file; a `// @spec` header after the leading comments is none"
  );
  assert_eq!(selection.whole, None);
  assert_eq!(selection.total, 10);
  let files = ["tests/e2e/layout/layout.spec.ts", "tests/e2e/row/row.spec.ts", "tests/e2e/rows/rows.spec.ts"];
  let titles = json!({ "tests/e2e/row/row.spec.ts": ["hides the \"row\"", "shows the row"] });
  assert_eq!(
    selection.to_json(),
    json!({
      "whole": null,
      "files": files,
      "titles": titles,
      "total": 10,
      "changes": [{
        "path": "src/presenters/row.ts",
        "reach": "tests",
        "why": "a target of branch/row",
        "specs": ["branch/row"],
        "files": files,
        "titles": titles,
      }],
    })
  );
}

#[test]
fn a_file_no_spec_lists_reaches_the_nearest_targets_that_import_it_and_the_spec_files_that_import_it() {
  let root = repository_with_others(&[
    ("src/lib/format/index.ts", "export const format = 1\n"),
    ("src/lib/words.ts", "import { format } from \"./format\"\n"),
    ("src/components/Row.tsx", "import {\n  words,\n} from \"@/lib/words\"\n"),
    ("src/components/Page.tsx", "import { Row } from \"./Row\"\n"),
    ("src/components/Unused.tsx", ""),
    ("src/lib/words.test.ts", "import { words } from \"./words\"\n"),
    ("tests/e2e/helpers/row-helpers.ts", "import words from \"@/lib/words?raw\"\n"),
    (
      "openspec/specs/branch/row/spec.md",
      &spec_of(&["src/components/Row.tsx"], &["tests/e2e/row/row.spec.ts (`row`)"]),
    ),
    (
      "openspec/specs/branch/page/spec.md",
      &spec_of(&["src/components/Page.tsx"], &["tests/e2e/page/page.spec.ts (`page`)"]),
    ),
    ("tests/e2e/row/row.spec.ts", "test(\"row\", () => {})\n"),
    ("tests/e2e/page/page.spec.ts", "test(\"page\", () => {})\n"),
    ("tests/e2e/review/review.spec.ts", "const helpers = await import(\"../helpers/row-helpers\")\n"),
  ]);
  let selection = selection_of(&root, &["src/lib/format/index.ts", "src/components/Unused.tsx"]);
  assert_eq!(
    reaches(&selection),
    [
      reach(
        "src/lib/format/index.ts",
        "tests/e2e/review/review.spec.ts tests/e2e/row/row.spec.ts[row]",
        "imported by the targets src/components/Row.tsx of branch/row; imported by the spec files tests/e2e/review/review.spec.ts"
      ),
      reach(
        "src/components/Unused.tsx",
        "none",
        "no spec lists it or a file that imports it, and no spec file imports it"
      ),
    ],
    "the walk stops at the nearest target, Row.tsx, not at Page.tsx that imports it; a test of Vitest imports nothing"
  );
  assert_eq!(selection.tests.len(), 2);
}

#[test]
fn what_every_test_runs_is_the_whole_suite_and_so_is_a_file_it_imports_and_a_selection_of_most_files_stays_one() {
  let root = repository_of(&[
    ("tests/e2e/helpers/toast-helpers.ts", ""),
    ("tests/e2e/fixtures/test-fixtures.ts", "import { toast } from \"../helpers/toast-helpers\"\n"),
    ("tests/e2e/helpers/rare-helpers.ts", ""),
    ("tests/e2e/a/a.spec.ts", "import { rare } from \"../helpers/rare-helpers\"\n"),
    ("tests/e2e/b/b.spec.ts", "import { rare } from \"../helpers/rare-helpers\"\n"),
    ("tests/e2e/c/c.spec.ts", ""),
  ]);
  let selection = selection_of(
    &root,
    &["playwright.config.ts", "tests/e2e/helpers/toast-helpers.ts", "crates/test-server/src/templates.rs"],
  );
  assert_eq!(
    reaches(&selection),
    [
      reach("playwright.config.ts", "whole", "the configuration of the run"),
      reach(
        "tests/e2e/helpers/toast-helpers.ts",
        "whole",
        "imported by tests/e2e/fixtures/test-fixtures.ts, the fixtures of every test"
      ),
      reach("crates/test-server/src/templates.rs", "whole", "the test server, the backend of every test"),
    ]
  );
  assert_eq!(selection.whole.as_deref(), Some("playwright.config.ts: the configuration of the run"));

  let selection = selection_of(&root, &["tests/e2e/helpers/rare-helpers.ts"]);
  assert_eq!(selection.whole, None, "2 of the 3 spec files stay a selection");
  assert_eq!(line_of(&selection.tests), "tests/e2e/a/a.spec.ts tests/e2e/b/b.spec.ts");
}

#[test]
fn a_spec_file_runs_itself_a_snapshot_the_spec_files_of_its_directory_and_a_spec_its_own_tests() {
  let root = repository_with_others(&[
    ("tests/e2e/row/row.spec.ts", "test(\"row\", () => {})\n"),
    ("tests/e2e/row/snapshots/row.html", ""),
    ("tests/e2e/air/theme.json", ""),
    ("tests/e2e/air/nested/air.spec.ts", ""),
    ("tests/e2e/data.json", ""),
    ("openspec/specs/branch/row/spec.md", &spec_of(&["src/Row.tsx"], &["tests/e2e/row/row.spec.ts (`row`)"])),
  ]);
  let selection = selection_of(
    &root,
    &[
      "tests/e2e/row/row.spec.ts",
      "tests/e2e/gone.spec.ts",
      "tests/e2e/row/snapshots/row.html",
      "openspec/specs/branch/row/spec.md",
      "tests/e2e/air/theme.json",
      "tests/e2e/data.json",
    ],
  );
  assert_eq!(
    reaches(&selection),
    [
      reach("tests/e2e/row/row.spec.ts", "tests/e2e/row/row.spec.ts", "a spec file"),
      reach("tests/e2e/gone.spec.ts", "none", "a spec file that is gone"),
      reach(
        "tests/e2e/row/snapshots/row.html",
        "tests/e2e/row/row.spec.ts",
        "a file of the spec files of tests/e2e/row/"
      ),
      reach("openspec/specs/branch/row/spec.md", "tests/e2e/row/row.spec.ts[row]", "the spec branch/row"),
      reach("tests/e2e/air/theme.json", "whole", "a file of the E2E tests outside a directory of spec files"),
      reach("tests/e2e/data.json", "whole", "a file of the E2E tests outside a directory of spec files"),
    ],
    "a spec file of a directory below is not of the directory"
  );
  assert_eq!(selection.tests.get("tests/e2e/row/row.spec.ts"), Some(&Part::All), "the spec file itself runs every test");
}

#[test]
fn a_rust_file_no_spec_lists_reaches_the_specs_that_list_a_file_of_its_package() {
  let root = repository_with_others(&[
    ("crates/push/Cargo.toml", ""),
    ("crates/push/src/lib.rs", ""),
    ("crates/push/src/push.rs", ""),
    ("crates/push-cli/Cargo.toml", ""),
    ("crates/push-cli/src/main.rs", ""),
    (
      "openspec/specs/branch/push/spec.md",
      &spec_of(&["crates/push/src/push.rs"], &["tests/e2e/push/push.spec.ts (`push`)"]),
    ),
    ("tests/e2e/push/push.spec.ts", "test(\"push\", () => {})\n"),
  ]);
  let selection = selection_of(&root, &["crates/push/src/lib.rs", "crates/push-cli/src/main.rs"]);
  assert_eq!(
    reaches(&selection),
    [
      reach(
        "crates/push/src/lib.rs",
        "tests/e2e/push/push.spec.ts[push]",
        "in the package crates/push, whose files are targets of branch/push"
      ),
      reach("crates/push-cli/src/main.rs", "none", "no spec lists a file of its package crates/push-cli"),
    ],
    "a package whose name starts with another's is not of it"
  );
}

#[test]
fn prose_a_test_of_vitest_or_rust_the_shell_the_scripts_and_a_spec_without_e2e_tests_reach_none() {
  let root = repository_with_others(&[
    ("src/stores/settings.ts", ""),
    ("openspec/specs/cli/status/spec.md", &spec_of(&["src/stores/settings.ts"], &[])),
  ]);
  let selection = selection_of(
    &root,
    &[
      "docs/design/landing.md",
      "AGENTS.md",
      "openspec/changes/x/proposal.md",
      "src/lib/zoom.test.ts",
      "crates/test-server/src/templates_test.rs",
      "src-tauri/src/main.rs",
      "scripts/rust-affected.mjs",
      "src/stores/settings.ts",
    ],
  );
  assert_eq!(
    reaches(&selection),
    [
      reach("docs/design/landing.md", "none", "prose"),
      reach("AGENTS.md", "none", "prose"),
      reach("openspec/changes/x/proposal.md", "none", "prose"),
      reach("src/lib/zoom.test.ts", "none", "a test of Vitest"),
      reach("crates/test-server/src/templates_test.rs", "none", "a Rust test"),
      reach("src-tauri/src/main.rs", "none", "the shell of the app, which the E2E tests replace"),
      reach("scripts/rust-affected.mjs", "none", "outside the page, its E2E tests and the test server"),
      reach("src/stores/settings.ts", "none", "a target of cli/status, which no E2E test proves"),
    ]
  );
  assert_eq!(selection.whole, None);
  assert!(selection.tests.is_empty());
}
