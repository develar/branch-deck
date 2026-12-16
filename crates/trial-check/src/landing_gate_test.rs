//! What the Safe Push of each branch needs that a branch outside it adds (`landing_needs`): the refusals the start's gate
//! would give, by one trial check of every branch

use crate::check::CheckSession;
use crate::landing_gate::{check_landing_gate, landing_needs, landing_needs_of};
use domain_types::landing::{LandingFix, LandingRefusal, Subject};
use domain_types::repository_view::RobotOf;
use git_executor::git_command_executor::GitCommandExecutor;
use object_cache::cache::ObjectCache;
use pretty_assertions::assert_eq;
use std::collections::{BTreeMap, HashSet};
use test_utils::git_test_utils::TestRepo;
use test_utils::process_budget::repo_on_origin;

const PREFIX: &str = "test";

/// On `origin/master`: `util` adds `controlUrl`, `flow` uses it, `flow/ui` is stacked on `flow`;
/// returns the repository and the commit of `util`
pub(crate) fn repo() -> (TestRepo, String) {
  let repo = repo_on_origin();
  let declares = repo.create_commit_with_files("(util) Add controlUrl", &[("src/a/Util.kt", "package a\n\nfun controlUrl(): String = \"\"\n")]);
  repo.create_commit_with_files(
    "(flow) Start with controlUrl",
    &[("src/b/Use.kt", "package b\n\nimport a.controlUrl\n\nfun start() = controlUrl()\n")],
  );
  repo.create_commit_with_files("(flow/ui) Show the start", &[("src/c/Ui.kt", "package c\n\nfun show() = 1\n")]);
  (repo, declares)
}

fn needs_of(repo: &TestRepo, landed: &HashSet<String>) -> BTreeMap<String, Vec<LandingRefusal>> {
  landing_needs_of(&GitCommandExecutor::new(), &ObjectCache::disabled(), repo.path_str(), PREFIX, landed)
    .unwrap()
    .refusals
}

/// The branch the start needs and its fix, of each refusal; the gate builds no declared need, which has neither
fn needed(refusals: &[LandingRefusal]) -> Vec<(&str, &LandingFix)> {
  refusals
    .iter()
    .map(|refusal| {
      let needed = refusal.needed().unwrap_or_else(|| panic!("{refusal:?}"));
      (needed.branch.as_str(), refusal.fix().unwrap_or_else(|| panic!("{refusal:?}")))
    })
    .collect()
}

/// `flow` uses a name `util` adds, and `flow/ui` lands `flow`: both need `util`, the fix a restack of `flow`, the root of
/// what lands, on `util`; `util` needs nothing
#[test]
fn a_branch_that_uses_a_name_of_a_branch_outside_it_needs_that_branch_and_so_does_a_branch_built_on_it() {
  let (repo, _) = repo();
  let needs = needs_of(&repo, &HashSet::new());
  let restack = LandingFix::Restack {
    branch: "flow".to_string(),
    onto: "util".to_string(),
  };
  assert_eq!(needs.keys().collect::<Vec<_>>(), ["flow", "ui"]);
  assert_eq!(needed(&needs["flow"]), [("util", &restack)]);
  assert_eq!(needed(&needs["ui"]), [("util", &restack)]);
  let LandingRefusal::MissingDeclaration { identifier, file, line, .. } = &needs["flow"][0] else {
    panic!("{needs:?}")
  };
  assert_eq!((identifier.as_str(), file.as_str(), *line), ("controlUrl", "src/b/Use.kt", 3));
}

/// What `landing_needs` gives a branch is what the gate of its start refuses, one rule
#[test]
fn the_needs_of_a_branch_are_the_refusals_of_its_start() {
  let (repo, _) = repo();
  let git = GitCommandExecutor::new();
  let cache = ObjectCache::disabled();
  let session = CheckSession::open(&git, repo.path_str(), PREFIX, &cache).unwrap();
  let needs = landing_needs(&session, &HashSet::new()).unwrap();
  for name in ["flow", "ui", "util"] {
    let gate = check_landing_gate(&session, &Subject::Branch { name: name.to_string() }, &HashSet::new()).unwrap();
    assert_eq!(gate.refusals(&session), needs.get(name).cloned().unwrap_or_default(), "{name}");
  }
}

/// A merged Safe Push landed the commit that adds the name: the target has it, nothing is needed
#[test]
fn a_landed_declaration_is_needed_by_nobody() {
  let (repo, declares) = repo();
  assert_eq!(needs_of(&repo, &HashSet::from([declares])), BTreeMap::new());
}

/// While a Safe Push lands `util`, the refusal names it: its robot tests `util` without `flow`, so a start of `flow`
/// beside it fails all the same. The trial check names no robot (`landing_in` stays `None`): the model names the robot
/// of the branch that adds the name (`domain_policy::landing_needs::name_landing_robots`, tested there), and the
/// reason says it
#[test]
fn a_running_safe_push_of_the_branch_that_adds_the_name_is_named_in_the_reason() {
  let (repo, _) = repo();
  let mut needs = needs_of(&repo, &HashSet::new());
  let robot = RobotOf {
    branch: "util".to_string(),
    robot_id: "robot-1".to_string(),
    whole_stack: false,
  };
  let refusals = needs.get_mut("flow").unwrap();
  let LandingRefusal::MissingDeclaration { landing_in, declared_by, .. } = &mut refusals[0] else {
    panic!("{refusals:?}")
  };
  assert_eq!((landing_in.as_ref(), declared_by.branch.as_str()), (None, "util"));
  *landing_in = Some(robot);
  assert_eq!(
    refusals[0].reason(),
    "\"Start with controlUrl\" of flow uses controlUrl in src/b/Use.kt, which \"Add controlUrl\" of util adds; util is landing in its Safe Push, which tests it without this start"
  );
}

/// `keep` drops `fresh`, a use of a property and of an import, then `drop` drops their last use and them: HEAD builds.
/// The branch `drop` is built without `keep`, and its copy keeps `fresh` without the bindings: its Safe Push would fail
/// to compile. The dangling reference of the property names the commit that fixes it; the import, which no line search
/// sees, is a lost binding: the original on HEAD uses neither, so it is what the build of the branch brought
#[test]
fn a_commit_whose_branch_keeps_a_use_of_what_it_removes_refuses_the_start() {
  let repo = repo_on_origin();
  repo.create_commit_with_files("Add Session", &[("src/a/Session.kt", SESSION)]);
  repo.git(&["update-ref", "refs/remotes/origin/master", "HEAD"]);
  let without_fresh = SESSION.replace("  fun fresh() = try { backend() } catch (t: Throwable) { rethrow(t) }\n\n", "");
  repo.create_commit_with_files("(keep) Drop fresh", &[("src/a/Session.kt", &without_fresh)]);
  let dropped = without_fresh
    .replace("import b.rethrow\n\n", "")
    .replace("  private val backend: () -> Int,\n", "")
    .replace("  fun old() = try { backend() } catch (t: Throwable) { rethrow(t) }\n\n", "");
  let drop = repo.create_commit_with_files("(drop) Drop old", &[("src/a/Session.kt", &dropped)]);

  let needs = needs_of(&repo, &HashSet::new());
  assert_eq!(needs.keys().collect::<Vec<_>>(), ["drop"]);
  // the property is a dangling reference, with the commit that fixes it; the import only a lost binding
  let refusals: Vec<(&str, &str, u32, &str)> = needs["drop"]
    .iter()
    .filter_map(|refusal| match refusal {
      LandingRefusal::DanglingReference { identifier, file, line, .. } => Some(("dangling", identifier.as_str(), *line, file.as_str())),
      LandingRefusal::LostBinding {
        identifier,
        file,
        line,
        removed_by,
        ..
      } => {
        assert_eq!(removed_by.id, drop);
        Some(("lost", identifier.as_str(), *line, file.as_str()))
      }
      _ => None,
    })
    .collect();
  assert_eq!(refusals, [("dangling", "backend", 7, "src/a/Session.kt"), ("lost", "rethrow", 7, "src/a/Session.kt")]);
  let lost = needs["drop"].iter().find(|refusal| matches!(refusal, LandingRefusal::LostBinding { .. })).unwrap();
  assert_eq!(lost.reason(), "\"Drop old\" of drop removes the import of rethrow, which src/a/Session.kt:7 still uses");
}

/// `lower` removes `old`, which `Use.kt` still calls in its tree; `lower/upper`, built on it, changes that call: HEAD
/// builds. The start of `lower` alone is refused with the commit of `upper`; the start of the whole stack and of `upper`
/// land that commit too, and build
#[test]
fn a_dangling_reference_a_branch_built_on_it_fixes_refuses_only_the_start_without_that_branch() {
  let repo = repo_on_origin();
  repo.create_commit_with_files(
    "Add old",
    &[
      ("src/a/Util.kt", "package a\n\nfun old() = 1\n\nfun fresh() = 2\n"),
      ("src/b/Use.kt", "package b\n\nimport a.old\n\nfun start() = old()\n"),
    ],
  );
  repo.git(&["update-ref", "refs/remotes/origin/master", "HEAD"]);
  repo.create_commit_with_files("(lower) Drop old", &[("src/a/Util.kt", "package a\n\nfun fresh() = 2\n")]);
  let fixed_by = repo.create_commit_with_files("(lower/upper) Start fresh", &[("src/b/Use.kt", "package b\n\nimport a.fresh\n\nfun start() = fresh()\n")]);

  let needs = needs_of(&repo, &HashSet::new());
  assert_eq!(needs.keys().collect::<Vec<_>>(), ["lower"]);
  let [LandingRefusal::DanglingReference { identifier, fixed_by: by, .. }] = needs["lower"].as_slice() else {
    panic!("{:?}", needs["lower"]);
  };
  assert_eq!((identifier.as_str(), by.id.as_str(), by.branch.as_str()), ("old", fixed_by.as_str(), "upper"));

  let session = CheckSession::open(repo.git_executor(), repo.path_str(), PREFIX, &ObjectCache::disabled()).unwrap();
  let gate = check_landing_gate(&session, &Subject::whole_stack("lower"), &HashSet::new()).unwrap();
  assert_eq!(gate.lands, ["lower", "upper"]);
  assert_eq!(gate.refusals(&session), []);
}

const DIST: &str = "build/dist-tools/bins/dist";
const INSTALLER: &str = "community/build/dist-tools/bins/dist-installer";
const GATES: &str = "community/tools/code-gates";
const CLASS_FILES: &str = "#[cfg(test)]
mod tests;

pub(crate) struct Rules;

pub(crate) fn read_rules(files: &[String]) -> Result<Rules, String> {
    Ok(Rules)
}

pub(crate) fn check(rules: &Rules, root: &str) -> Result<(), String> {
    Ok(())
}
";
const CLASS_FILES_TESTS: &str = "use super::{check, read_rules};

#[test]
fn checks() {
    check(&read_rules(&[]).unwrap(), \".\").unwrap();
}
";
const GATES_MAIN: &str = "mod check;
mod markers;

fn main() {
    if std::env::var_os(check::ACCIO_ENV_VAR).is_some() {
        check::run();
    }
    let violations = markers::check(\"text\");
}
";

/// The two crates of #346 on `origin/master`: `dist`, a crate of a Cargo workspace, calls its own `check`, and
/// `code-gates`, a crate Bazel builds without a manifest (`gates_manifest` false), declares `markers::check`
fn two_crates(gates_manifest: bool) -> TestRepo {
  let repo = repo_on_origin();
  let (dist_main, class_files, class_files_tests) = (
    format!("{DIST}/src/main.rs"),
    format!("{DIST}/src/class_files.rs"),
    format!("{DIST}/src/class_files/tests.rs"),
  );
  let (gates_main, gates_check, gates_markers, gates_manifest_path) = (
    format!("{GATES}/src/main.rs"),
    format!("{GATES}/src/check.rs"),
    format!("{GATES}/src/markers.rs"),
    format!("{GATES}/Cargo.toml"),
  );
  let mut files = vec![
    ("build/dist-tools/Cargo.toml", "[workspace]\nmembers = [\"bins/*\"]\n"),
    ("build/dist-tools/bins/dist/Cargo.toml", "[package]\nname = \"dist\"\n"),
    (
      dist_main.as_str(),
      "mod class_files;\n\nfn main() {\n    let rules = class_files::read_rules(&[]).unwrap();\n    class_files::check(&rules, \".\").unwrap();\n}\n",
    ),
    (class_files.as_str(), CLASS_FILES),
    (class_files_tests.as_str(), CLASS_FILES_TESTS),
    ("community/tools/code-gates/BUILD.bazel", "rust_binary(name = \"code-gates\")\n"),
    (gates_main.as_str(), GATES_MAIN),
    (
      gates_check.as_str(),
      "pub(crate) const ACCIO_ENV_VAR: &str = \"X\";\n\npub(crate) fn run() -> bool {\n    true\n}\n",
    ),
    (gates_markers.as_str(), "pub(crate) fn check(text: &str) -> Vec<String> {\n    vec![text.to_string()]\n}\n"),
  ];
  if gates_manifest {
    files.push((gates_manifest_path.as_str(), "[package]\nname = \"code-gates\"\n"));
  }
  repo.create_commit_with_files("Add the tools", &files);
  repo.git(&["update-ref", "refs/remotes/origin/master", "HEAD"]);
  repo
}

/// #346: `dist-tools-binary` moves the class file check of `dist`, with the call of its `check`, into another crate;
/// `air-teamcity-gates` deletes `markers.rs` of `code-gates`, whose `pub(crate) fn check` no file of `dist` can name,
/// with a manifest of `code-gates` or without one. The tree of `air-teamcity-gates` still has the old files of `dist`,
/// which HEAD lacks, but they use their own `check`: no dangling reference, no need of `dist-tools-binary`
#[test]
fn a_rust_item_removed_from_one_crate_dangles_in_no_file_of_another_crate() {
  for gates_manifest in [false, true] {
    let repo = two_crates(gates_manifest);
    repo.git(&["rm", "-q", "--", &format!("{DIST}/src/class_files.rs"), &format!("{DIST}/src/class_files/tests.rs")]);
    repo.create_commit_with_files(
      "(dist-tools-binary) Move the class file check into the installer",
      &[
        (&format!("{DIST}/src/main.rs"), "fn main() {}\n"),
        (&format!("{INSTALLER}/Cargo.toml"), "[package]\nname = \"dist-installer\"\n"),
        (&format!("{INSTALLER}/src/class_files.rs"), CLASS_FILES),
        (&format!("{INSTALLER}/src/class_files/tests.rs"), &CLASS_FILES_TESTS.replace("\".\"", "\"..\"")),
      ],
    );
    repo.git(&["rm", "-q", "--", &format!("{GATES}/src/check.rs"), &format!("{GATES}/src/markers.rs")]);
    repo.create_commit_with_files(
      "(air-teamcity-gates) Drop the checks of the code gates",
      &[(&format!("{GATES}/src/main.rs"), "fn main() {}\n")],
    );

    assert_eq!(needs_of(&repo, &HashSet::new()), BTreeMap::new(), "a manifest of code-gates: {gates_manifest}");
  }
}

/// The control of the case above: `markers` removes `check` and keeps its call in `main.rs` of the same crate, which
/// `call` removes: the start of `markers` without `call` would fail to compile, with a manifest of the crate or without
#[test]
fn a_rust_item_dangles_where_a_branch_outside_removes_its_call_in_the_same_crate() {
  for gates_manifest in [false, true] {
    let repo = two_crates(gates_manifest);
    let fixed_by = repo.create_commit_with_files(
      "(call) Drop the marker check",
      &[(&format!("{GATES}/src/main.rs"), &GATES_MAIN.replace("    let violations = markers::check(\"text\");\n", ""))],
    );
    repo.create_commit_with_files("(markers) Drop check", &[(&format!("{GATES}/src/markers.rs"), "pub(crate) fn other() {}\n")]);

    let needs = needs_of(&repo, &HashSet::new());
    assert_eq!(needs.keys().collect::<Vec<_>>(), ["markers"], "a manifest of code-gates: {gates_manifest}");
    let dangling: Vec<(&str, &str, &str)> = needs["markers"]
      .iter()
      .filter_map(|refusal| match refusal {
        LandingRefusal::DanglingReference {
          identifier, file, fixed_by: by, ..
        } => Some((identifier.as_str(), file.as_str(), by.id.as_str())),
        _ => None,
      })
      .collect();
    assert_eq!(
      dangling,
      [("check", format!("{GATES}/src/main.rs").as_str(), fixed_by.as_str())],
      "a manifest of code-gates: {gates_manifest}"
    );
  }
}

const SESSION: &str = "package a

import b.rethrow

class Session(
  private val backend: () -> Int,
) {
  fun old() = try { backend() } catch (t: Throwable) { rethrow(t) }

  fun keep1() = 1

  fun fresh() = try { backend() } catch (t: Throwable) { rethrow(t) }

  fun keep2() = 2
}
";
