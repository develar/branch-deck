use crate::module_roots::ModuleRoots;
use git_ops::object_texts::TreeEntry;
use pretty_assertions::assert_eq;
use test_utils::git_test_utils::TestRepo;

fn file(name: &str, id: &str) -> TreeEntry {
  TreeEntry {
    mode: "100644".to_string(),
    name: name.to_string(),
    id: id.to_string(),
  }
}

#[test]
fn the_nearest_directory_with_a_build_file_is_the_root() {
  let air = [file("intellij.air.iml", "a")];
  let support = [file("intellij.air.tests.support.iml", "b")];
  let crate_dir = [file("Cargo.toml", "c")];
  let web = [file("package.json", "d"), file("tsconfig.json", "e"), file("tsconfig.app.json", "f")];
  let roots = ModuleRoots::from_entries(&[
    ("plugins/editor", &air),
    ("plugins/editor/tests/integration/support", &support),
    ("tools/vm/crates/avl-guest", &crate_dir),
    ("", &web),
  ]);
  assert_eq!(roots.module_of("plugins/editor/src/com/acme/editor/A.kt"), Some("plugins/editor"));
  // a module inside a module: the nearest one
  assert_eq!(
    roots.module_of("plugins/editor/tests/integration/support/src/Dsl.kt"),
    Some("plugins/editor/tests/integration/support")
  );
  assert_eq!(roots.module_of("tools/other/B.kt"), None);
  assert_eq!(roots.crate_of("tools/vm/crates/avl-guest/src/lane/identity.rs"), Some("tools/vm/crates/avl-guest"));
  assert_eq!(roots.package_of("src/lib/a.ts"), Some(""));
  assert_eq!(
    roots.tsconfigs_of("src/lib/a.ts"),
    [("tsconfig.json".to_string(), "e"), ("tsconfig.app.json".to_string(), "f")]
  );
}

#[test]
fn a_directory_with_a_csproj_is_the_root_of_its_assembly() {
  let app = [file("Example.App.csproj", "a")];
  let tests = [file("Example.App.Tests.CSPROJ", "b")];
  let roots = ModuleRoots::from_entries(&[("src/Example.App", &app), ("test/Example.App.Tests", &tests)]);
  assert_eq!(roots.module_of("src/Example.App/Services/Box.cs"), Some("src/Example.App"));
  assert_eq!(roots.module_of("test/Example.App.Tests/BoxTests.cs"), Some("test/Example.App.Tests"));
  assert_eq!(roots.module_of("tools/Script.cs"), None);
}

/// One `cat-file --batch` reads the directories above the files at HEAD; a directory HEAD lacks has no facts
#[test]
fn reads_the_directories_above_the_files_at_head() {
  let repo = TestRepo::new();
  repo.create_commit_with_files(
    "crate",
    &[("crates/one/Cargo.toml", "[package]\nname = \"one\"\n"), ("crates/one/src/lib.rs", "pub fn f() {}\n")],
  );
  let roots = ModuleRoots::read(repo.git_executor(), repo.path_str(), "HEAD", ["crates/one/src/lib.rs", "gone/x.rs"]).unwrap();
  assert_eq!(roots.crate_of("crates/one/src/lib.rs"), Some("crates/one"));
  assert_eq!(roots.crate_of("gone/x.rs"), None);
  let manifest = repo.git_executor().execute_command(&["rev-parse", "HEAD:crates/one/Cargo.toml"], repo.path_str()).unwrap();
  assert_eq!(roots.manifests().collect::<Vec<_>>(), [("crates/one", manifest.as_str())]);
}

/// A review plan reads the modules of the head it reviews: a pull request that adds a module is not checked out, and its
/// module is in no tree but that head's
#[test]
fn reads_the_directories_of_a_revision_that_is_not_checked_out() {
  let repo = TestRepo::new();
  repo.create_commit_with_files("base", &[("plugins/editor/air.iml", "<module/>\n"), ("plugins/editor/src/A.kt", "class A\n")]);
  let base = repo.head();
  repo.create_commit_with_files(
    "media",
    &[
      ("plugins/editor/media/air.media.iml", "<module/>\n"),
      ("plugins/editor/media/src/Player.kt", "class Player\n"),
    ],
  );
  let head = repo.head();
  repo.git_executor().execute_command(&["update-ref", "--no-deref", "HEAD", &base], repo.path_str()).unwrap();
  let at_head = ModuleRoots::read(repo.git_executor(), repo.path_str(), &head, ["plugins/editor/media/src/Player.kt"]).unwrap();
  assert_eq!(at_head.module_of("plugins/editor/media/src/Player.kt"), Some("plugins/editor/media"));
  let checked_out = ModuleRoots::read(repo.git_executor(), repo.path_str(), "HEAD", ["plugins/editor/media/src/Player.kt"]).unwrap();
  assert_eq!(checked_out.module_of("plugins/editor/media/src/Player.kt"), Some("plugins/editor"));
}
