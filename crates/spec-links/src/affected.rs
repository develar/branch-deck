//! The E2E spec files a change can reach (`pnpm e2e:affected`, `scripts/e2e-affected.mjs`; docs/contributing/checks.md
//! "The affected E2E tests"), by the links the repository already keeps:
//! - a changed path that a spec lists in its `targets:` reaches the E2E tests of that spec: the tests its `[@test]`
//!   links name by their titles (every test of the file where a title is no literal, `${…}`), and every test of a spec
//!   file whose `// @spec` header names it;
//! - a changed file of the page or of the E2E tests that no spec lists reaches the nearest files that import it, through
//!   the imports of `src/` and `tests/e2e/` (`@/` and relative): a target stops the walk at its specs, a spec file at
//!   itself;
//! - a changed Rust file that no spec lists reaches the specs that list a file of its package;
//! - a changed spec file runs itself, a changed snapshot or data file the spec files of its directory, a changed spec its
//!   own E2E tests;
//! - a path of what every test runs (`WHOLE`: the configuration, the setup, the test server, the build, the start of the
//!   page) and a file that one of them imports are the whole suite; a selection of most spec files stays one, as it
//!   runs only the linked titles of most of them;
//! - prose, a test of Vitest or of Rust, the shell and the scripts reach none.
//!
//! The whole suite stays the check before landing: a selection only shortens an iteration.

use crate::{LINK, NAME, SPECS, files_of, lines_of, normalize, read, targets_of};
use regex::Regex;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::Path;
use std::sync::LazyLock;

/// The E2E spec files
const E2E_SPECS: &str = "tests/e2e/**/*.spec.ts";
/// The directory of the E2E tests
const E2E: &str = "tests/e2e/";
/// The files whose imports are read: the page and the E2E tests
const IMPORTING: &[&str] = &["src/**", "tests/e2e/**"];
/// The most names a reason lists before it counts the rest
const NAMES: usize = 3;

/// The paths of what every E2E test runs, each with why: a change of one, or of a file one of them imports, is the
/// whole suite
const WHOLE: &[(&str, &str)] = &[
  ("playwright.config.ts", "the configuration of the run"),
  ("tests/e2e/setup/**", "the setup of every test"),
  ("tests/e2e/fixtures/**", "the fixtures of every test"),
  ("crates/test-server/**", "the test server, the backend of every test"),
  ("crates/test-utils/**", "the repositories of the test server"),
  ("Cargo.toml", "the build of the test server"),
  ("Cargo.lock", "the build of the test server"),
  (".cargo/**", "the build of the test server"),
  ("rust-toolchain.toml", "the build of the test server"),
  ("package.json", "the dependencies of the page and the tests"),
  ("pnpm-lock.yaml", "the dependencies of the page and the tests"),
  ("pnpm-workspace.yaml", "the dependencies of the page and the tests"),
  ("patches/**", "the dependencies of the page and the tests"),
  ("index.html", "the build of the page"),
  ("vite.config.ts", "the build of the page"),
  ("tsconfig.json", "the build of the page"),
  ("tsconfig.app.json", "the build of the page"),
  ("tsconfig.e2e.json", "the build of the tests"),
  ("src/main.tsx", "the start of every window"),
  ("src/router.ts", "the start of every window"),
  ("src/index.css", "the styles of every window"),
  ("src/lib/bindings.ts", "the commands of every page"),
];

/// A module a file imports: `from "<module>"`, `import "<module>"`, `import("<module>")`
static IMPORT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?:\bfrom|\bimport)\s*\(?\s*["']([^"'\n]+)["']"#).expect("a valid pattern"));

/// The tests of a spec file to run
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
  /// Every test of the file
  All,
  /// The tests of these titles, which the `[@test]` links of a spec name
  Titles(BTreeSet<String>),
}

/// The tests to run, by their spec files
pub type Tests = BTreeMap<String, Part>;

/// `tests` and the tests of `more`: a file of every test in either keeps every test
fn merge(tests: &mut Tests, more: &Tests) {
  for (file, part) in more {
    match (tests.get_mut(file), part) {
      (None, _) => {
        tests.insert(file.clone(), part.clone());
      }
      (Some(Part::All), _) => {}
      (Some(slot), Part::All) => *slot = Part::All,
      (Some(Part::Titles(titles)), Part::Titles(more)) => titles.extend(more.iter().cloned()),
    }
  }
}

/// The tests as JSON: the spec files, and the titles of each file run in part
fn tests_json(tests: &Tests) -> (Vec<&String>, BTreeMap<&String, &BTreeSet<String>>) {
  let titles = tests
    .iter()
    .filter_map(|(file, part)| match part {
      Part::All => None,
      Part::Titles(titles) => Some((file, titles)),
    })
    .collect();
  (tests.keys().collect(), titles)
}

/// Whether Playwright sees the title as the link writes it: no interpolation of a template literal, no escape
fn literal(title: &str) -> bool {
  !title.contains("${") && !title.contains('\\')
}

/// What a changed path reaches
#[derive(Debug, PartialEq, Eq)]
pub enum Reach {
  /// The whole suite
  Whole,
  /// The tests of `tests`, by the specs of `specs` (their ids, `<area>/<name>`)
  Tests { specs: BTreeSet<String>, tests: Tests },
  /// No E2E test
  None,
}

/// A changed path, what it reaches and why
#[derive(Debug, PartialEq, Eq)]
pub struct Change {
  pub path: String,
  pub reach: Reach,
  pub why: String,
}

/// The E2E spec files a change reaches
#[derive(Debug, PartialEq, Eq)]
pub struct Selection {
  /// Each changed path
  pub changes: Vec<Change>,
  /// Why the whole suite runs, if it does
  pub whole: Option<String>,
  /// The tests to run when not the whole suite
  pub tests: Tests,
  /// The number of the spec files of the suite
  pub total: usize,
}

impl Selection {
  /// The selection as `spec-links affected` prints it
  #[must_use]
  pub fn to_json(&self) -> Value {
    let changes: Vec<Value> = self
      .changes
      .iter()
      .map(|change| {
        let none = Tests::new();
        let (reach, specs, tests) = match &change.reach {
          Reach::Whole => ("whole", Vec::new(), &none),
          Reach::Tests { specs, tests } => ("tests", specs.iter().collect(), tests),
          Reach::None => ("none", Vec::new(), &none),
        };
        let (files, titles) = tests_json(tests);
        json!({ "path": change.path, "reach": reach, "why": change.why, "specs": specs, "files": files, "titles": titles })
      })
      .collect();
    let (files, titles) = tests_json(&self.tests);
    json!({ "whole": self.whole, "files": files, "titles": titles, "total": self.total, "changes": changes })
  }
}

/// The links of the repository a selection follows
struct Index {
  /// The E2E spec files
  e2e: BTreeSet<String>,
  /// The specs that list each target
  specs_of: HashMap<String, BTreeSet<String>>,
  /// The E2E tests of each spec: those its `[@test]` links name, and every test of a spec file whose `// @spec`
  /// header names it
  tests_of: HashMap<String, Tests>,
  /// The files of the page and of the E2E tests that import each file
  importers: HashMap<String, BTreeSet<String>>,
}

/// The id of a spec, `<area>/<name>` of `openspec/specs/<area>/<name>/spec.md`
fn spec_id(spec: &str) -> String {
  spec
    .strip_prefix("openspec/specs/")
    .and_then(|rest| rest.strip_suffix("/spec.md"))
    .unwrap_or(spec)
    .to_string()
}

/// The first `NAMES` of `names`, then how many more
fn listed<'a>(names: impl IntoIterator<Item = &'a String>) -> String {
  let names: Vec<&String> = names.into_iter().collect();
  let shown: Vec<&str> = names.iter().take(NAMES).map(|name| name.as_str()).collect();
  match names.len().saturating_sub(NAMES) {
    0 => shown.join(", "),
    more => format!("{} and {more} more", shown.join(", ")),
  }
}

/// Why a path is of what every test runs, if it is
fn whole_of(path: &str) -> Option<&'static str> {
  WHOLE.iter().find(|(glob, _)| spec_syntax::glob_matches(glob, path)).map(|(_, why)| *why)
}

/// Whether the file is a test of Vitest
fn is_unit_test(path: &str) -> bool {
  [".test.ts", ".test.tsx", ".test.mjs"].iter().any(|suffix| path.ends_with(suffix))
}

/// Whether the file is a Rust test: `<name>_test.rs`, `tests.rs`, or a file under `tests/` of a crate
fn is_rust_test(path: &str) -> bool {
  path.ends_with("_test.rs") || path.ends_with("/tests.rs") || path.contains("/tests/")
}

/// Whether the file is TypeScript whose imports are read
fn is_typescript(path: &str) -> bool {
  [".ts", ".tsx", ".mts"].iter().any(|suffix| path.ends_with(suffix))
}

/// The directory of a path from the root, `""` for a file of the root
fn parent_of(path: &str) -> &str {
  path.rfind('/').map_or("", |at| &path[..at])
}

/// The file of `files` that `module`, imported by `file`, names: `@/` from `src/`, `./` and `../` from the file, with
/// the extension or the `index` the bundler adds; none for a package
fn resolve(file: &str, module: &str, files: &BTreeSet<String>) -> Option<String> {
  let module = module.split_once('?').map_or(module, |(module, _)| module);
  let base = if let Some(rest) = module.strip_prefix("@/") {
    format!("src/{rest}")
  } else if module.starts_with("./") || module.starts_with("../") {
    normalize(&format!("{}/{module}", parent_of(file)))
  } else {
    return None;
  };
  ["", ".ts", ".tsx", "/index.ts", "/index.tsx"]
    .iter()
    .map(|suffix| format!("{base}{suffix}"))
    .find(|candidate| files.contains(candidate))
}

impl Index {
  /// The links of the repository at `root`
  fn of(root: &Path) -> Self {
    let e2e: BTreeSet<String> = files_of(root, &[E2E_SPECS]).into_iter().collect();
    let mut specs_of: HashMap<String, BTreeSet<String>> = HashMap::new();
    let mut tests_of: HashMap<String, Tests> = HashMap::new();
    for spec in files_of(root, &[SPECS]) {
      let text = read(root, &spec).unwrap_or_default();
      if let Ok((targets, _)) = targets_of(&spec, &text) {
        for target in targets {
          specs_of.entry(normalize(&target.path)).or_default().insert(spec.clone());
        }
      }
      for line in lines_of(&text) {
        if let Some(link) = LINK.captures(line)
          && e2e.contains(&link[1])
        {
          let titles: BTreeSet<String> = NAME.captures_iter(&link[2]).map(|name| name[1].to_string()).collect();
          let part = if titles.iter().all(|title| literal(title)) { Part::Titles(titles) } else { Part::All };
          merge(tests_of.entry(spec.clone()).or_default(), &Tests::from([(link[1].to_string(), part)]));
        }
      }
    }
    for file in &e2e {
      let text = read(root, file).unwrap_or_default();
      for line in lines_of(&text).into_iter().take_while(|line| line.starts_with("//")) {
        if let Some(spec) = line.strip_prefix("// @spec ") {
          merge(tests_of.entry(spec.trim().to_string()).or_default(), &Tests::from([(file.clone(), Part::All)]));
        }
      }
    }
    let files: BTreeSet<String> = files_of(root, IMPORTING).into_iter().collect();
    let mut importers: HashMap<String, BTreeSet<String>> = HashMap::new();
    for file in files.iter().filter(|file| is_typescript(file) && !is_unit_test(file)) {
      let text = read(root, file).unwrap_or_default();
      for module in IMPORT.captures_iter(&text) {
        if let Some(imported) = resolve(file, &module[1], &files) {
          importers.entry(imported).or_default().insert(file.clone());
        }
      }
    }
    Self {
      e2e,
      specs_of,
      tests_of,
      importers,
    }
  }

  /// The E2E tests of the specs
  fn tests(&self, specs: &BTreeSet<String>) -> Tests {
    let mut tests = Tests::new();
    for more in specs.iter().filter_map(|spec| self.tests_of.get(spec)) {
      merge(&mut tests, more);
    }
    tests
  }

  /// What the specs reach, as the reach of a changed path that `how` reached them
  fn reach_of_specs(&self, specs: &BTreeSet<String>, how: &str) -> (Reach, String) {
    let ids: BTreeSet<String> = specs.iter().map(|spec| spec_id(spec)).collect();
    let tests = self.tests(specs);
    if tests.is_empty() {
      return (Reach::None, format!("{how} {}, which no E2E test proves", listed(&ids)));
    }
    (Reach::Tests { specs: ids.clone(), tests }, format!("{how} {}", listed(&ids)))
  }

  /// What a changed path reaches and why
  fn reach(&self, root: &Path, path: &str) -> (Reach, String) {
    if path.starts_with("crates/") && is_rust_test(path) {
      return (Reach::None, "a Rust test".to_string());
    }
    if let Some(why) = whole_of(path) {
      return (Reach::Whole, why.to_string());
    }
    if let Some(specs) = self.specs_of.get(path) {
      return self.reach_of_specs(specs, "a target of");
    }
    if path.starts_with(E2E) {
      return self.reach_of_e2e_file(path);
    }
    if spec_syntax::glob_matches(SPECS, path) {
      let specs = BTreeSet::from([path.to_string()]);
      return self.reach_of_specs(&specs, "the spec");
    }
    if Path::new(path).extension().is_some_and(|extension| extension.eq_ignore_ascii_case("md")) || path.starts_with("docs/") || path.starts_with("openspec/") {
      return (Reach::None, "prose".to_string());
    }
    if path.starts_with("src/") {
      if is_unit_test(path) {
        return (Reach::None, "a test of Vitest".to_string());
      }
      return self.reach_by_imports(path);
    }
    if path.starts_with("src-tauri/") {
      return (Reach::None, "the shell of the app, which the E2E tests replace".to_string());
    }
    if path.starts_with("crates/") {
      return self.reach_of_package(root, path);
    }
    (Reach::None, "outside the page, its E2E tests and the test server".to_string())
  }

  /// What a changed file of `tests/e2e/` reaches: a spec file itself, a module the spec files that import it, any
  /// other file (a snapshot, a JSON fixture) the spec files of the nearest directory that has some
  fn reach_of_e2e_file(&self, path: &str) -> (Reach, String) {
    if path.ends_with(".spec.ts") {
      if !self.e2e.contains(path) {
        return (Reach::None, "a spec file that is gone".to_string());
      }
      return (
        Reach::Tests {
          specs: BTreeSet::new(),
          tests: Tests::from([(path.to_string(), Part::All)]),
        },
        "a spec file".to_string(),
      );
    }
    if is_unit_test(path) {
      return (Reach::None, "a test of Vitest".to_string());
    }
    if is_typescript(path) {
      return self.reach_by_imports(path);
    }
    let mut dir = parent_of(path);
    while dir.starts_with(E2E) {
      let tests: Tests = self.e2e.iter().filter(|file| parent_of(file) == dir).map(|file| (file.clone(), Part::All)).collect();
      if !tests.is_empty() {
        return (Reach::Tests { specs: BTreeSet::new(), tests }, format!("a file of the spec files of {dir}/"));
      }
      dir = parent_of(dir);
    }
    (Reach::Whole, "a file of the E2E tests outside a directory of spec files".to_string())
  }

  /// What a changed file of the page or of the E2E tests reaches through the files that import it: the nearest
  /// targets, each stopping the walk at its specs, and the spec files that import it; a file of what every test runs
  /// on the way is the whole suite
  fn reach_by_imports(&self, path: &str) -> (Reach, String) {
    let mut seen = BTreeSet::from([path.to_string()]);
    let mut queue = VecDeque::from([path.to_string()]);
    let mut owners: BTreeMap<String, &BTreeSet<String>> = BTreeMap::new();
    let mut importing = BTreeSet::new();
    while let Some(file) = queue.pop_front() {
      for importer in self.importers.get(&file).into_iter().flatten() {
        if !seen.insert(importer.clone()) {
          continue;
        }
        if let Some(why) = whole_of(importer) {
          return (Reach::Whole, format!("imported by {importer}, {why}"));
        }
        if self.e2e.contains(importer) {
          importing.insert(importer.clone());
        } else if let Some(specs) = self.specs_of.get(importer) {
          owners.insert(importer.clone(), specs);
        } else {
          queue.push_back(importer.clone());
        }
      }
    }
    if owners.is_empty() && importing.is_empty() {
      return (Reach::None, "no spec lists it or a file that imports it, and no spec file imports it".to_string());
    }
    let specs: BTreeSet<String> = owners.values().flat_map(|specs| specs.iter().cloned()).collect();
    let ids: BTreeSet<String> = specs.iter().map(|spec| spec_id(spec)).collect();
    let mut tests = self.tests(&specs);
    merge(&mut tests, &importing.iter().map(|file| (file.clone(), Part::All)).collect());
    let mut how = Vec::new();
    if !owners.is_empty() {
      how.push(format!("imported by the targets {} of {}", listed(owners.keys()), listed(&ids)));
    }
    if !importing.is_empty() {
      how.push(format!("imported by the spec files {}", listed(&importing)));
    }
    if tests.is_empty() {
      return (Reach::None, format!("{}, which no E2E test proves", how.join("; ")));
    }
    (Reach::Tests { specs: ids, tests }, how.join("; "))
  }

  /// What a changed file of a crate that no spec lists reaches: the specs that list a file of its package (the nearest
  /// directory with a `Cargo.toml`)
  fn reach_of_package(&self, root: &Path, path: &str) -> (Reach, String) {
    let mut dir = parent_of(path);
    while !dir.is_empty() && !root.join(dir).join("Cargo.toml").is_file() {
      dir = parent_of(dir);
    }
    if dir.is_empty() {
      return (Reach::None, "no file of a package".to_string());
    }
    let prefix = format!("{dir}/");
    let specs: BTreeSet<String> = self
      .specs_of
      .iter()
      .filter(|(target, _)| target.starts_with(&prefix))
      .flat_map(|(_, specs)| specs.iter().cloned())
      .collect();
    if specs.is_empty() {
      return (Reach::None, format!("no spec lists a file of its package {dir}"));
    }
    self.reach_of_specs(&specs, &format!("in the package {dir}, whose files are targets of"))
  }
}

/// The E2E spec files that the changed paths `changed` (from the root of the repository at `root`, with `/`) reach
#[must_use]
pub fn select(root: &Path, changed: &[String]) -> Selection {
  let index = Index::of(root);
  let mut changes = Vec::new();
  let mut whole = None;
  let mut tests = Tests::new();
  for path in changed {
    let (reach, why) = index.reach(root, path);
    match &reach {
      Reach::Whole => {
        whole.get_or_insert_with(|| format!("{path}: {why}"));
      }
      Reach::Tests { tests: reached, .. } => merge(&mut tests, reached),
      Reach::None => {}
    }
    changes.push(Change { path: path.clone(), reach, why });
  }
  Selection {
    changes,
    whole,
    tests,
    total: index.e2e.len(),
  }
}
