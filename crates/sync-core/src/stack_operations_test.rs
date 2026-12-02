//! The rename, the restack, the unstack and the take out of a branch and their undo as the rewrites `Rename`,
//! `Restack`, `Unstack`, `TakeOut` and `Undo` of the engine run them (`operations::rewrite`): the cores of `history_rewrite::regroup`, their result as
//! a move (`move_result`), placed again by the grouping of a sync.

use crate::grouping::group_commits_ahead_of_baseline;
use anyhow::Context;
use domain_types::rewrite::{MoveChange, MoveCommitsResult};
use domain_types::stack::{StackFix, StackProblemView};
use history_rewrite::move_commits::move_result;
use history_rewrite::regroup::{RegroupOptions, Restack, UndoToken, rename_branch_core, restack_core, undo_regroup_core};
use history_rewrite::repository_lock::LockWait;
use history_rewrite::stack_parents::{STACK_PARENTS_FILE, STACK_PARENTS_REF};
use pretty_assertions::assert_eq;
use std::collections::BTreeMap;
use test_log::test;
use test_utils::git_test_utils::TestRepo;

fn stacked_repo() -> TestRepo {
  let test_repo = TestRepo::new();
  test_repo.create_commit("Initial commit", "README.md", "# Test");
  test_repo.create_commit("(auth) Add auth", "auth.rs", "// auth");
  test_repo.create_commit("(auth/login) Add form", "login.rs", "// login");
  test_repo.create_commit("(docs) Document", "docs.md", "docs");
  test_repo
}

fn path(test_repo: &TestRepo) -> String {
  test_repo.path().to_str().unwrap().to_string()
}

/// `branch` renamed to `new_name`, as the rewrite `Rename` runs it
fn rename_branch(test_repo: &TestRepo, branch: &str, new_name: &str) -> anyhow::Result<MoveCommitsResult> {
  let outcome = rename_branch_core(test_repo.git_executor(), &path(test_repo), branch, new_name, &RegroupOptions::default())?;
  Ok(move_result(&outcome, &[], Some(new_name.to_owned())))
}

/// `branch` stacked on `parent`, or made a root (`None`), as the rewrites `Restack` and `Unstack` run it
fn restack_branch(test_repo: &TestRepo, branch: &str, parent: Option<&str>) -> anyhow::Result<MoveCommitsResult> {
  let restack = match parent {
    Some(parent) => Restack::On { leaf: branch, parent },
    None => Restack::Off { leaf: branch },
  };
  let outcome = restack_core(test_repo.git_executor(), &path(test_repo), &restack, &RegroupOptions::default())?;
  Ok(move_result(&outcome, &[], Some(branch.to_owned())))
}

/// The undo of the regroup token `token`, as the rewrite `Undo` runs it
fn undo_regroup(test_repo: &TestRepo, token: &str) -> anyhow::Result<()> {
  let token = UndoToken::parse(token).with_context(|| format!("Not an undo token: {token}"))?;
  undo_regroup_core(test_repo.git_executor(), &path(test_repo), &token, LockWait::default())?;
  Ok(())
}

#[test]
fn renaming_a_parent_renames_it_in_its_children() {
  let test_repo = stacked_repo();
  let result = rename_branch(&test_repo, "auth", "identity").unwrap();

  assert_eq!(test_repo.get_commit_messages(3), ["(docs) Document", "(identity/login) Add form", "(identity) Add auth"]);
  let renamed: Vec<MoveChange> = result.commits.iter().map(|commit| commit.change).collect();
  assert_eq!(renamed, [MoveChange::Prefixed, MoveChange::Prefixed]);
  assert_eq!(result.target.as_deref(), Some("identity"));

  // one undo moves HEAD back
  undo_regroup(&test_repo, &result.undo_token.unwrap()).unwrap();
  assert_eq!(test_repo.get_commit_messages(3), ["(docs) Document", "(auth/login) Add form", "(auth) Add auth"]);
}

#[test]
fn undo_refuses_a_bad_token_and_a_moved_head() {
  let test_repo = stacked_repo();
  let token = rename_branch(&test_repo, "docs", "guide").unwrap().undo_token.unwrap();
  let undo = |token: &str| undo_regroup(&test_repo, token);

  let error = undo("abc..def").unwrap_err();
  assert!(error.to_string().contains("Not an undo token"), "{error:#}");
  test_repo.create_commit("Later", "later.txt", "later");
  let error = undo(&token).unwrap_err();
  assert!(format!("{error:#}").contains("moved"), "{error:#}");
}

#[test]
fn restack_writes_the_store_and_rewrites_only_differing_parent_levels() {
  let test_repo = stacked_repo();
  test_repo.create_commit("(login) Add button", "button.rs", "// button");
  let result = restack_branch(&test_repo, "login", Some("docs")).unwrap();
  // `(auth/login)` declares another parent and loses its parent level; the bare `(login)` stays
  assert_eq!(result.commits.len(), 1);
  assert_eq!(test_repo.get_commit_messages(3), ["(login) Add button", "(docs) Document", "(login) Add form"]);
  assert_eq!(stack_parents(&test_repo), "login\tdocs\n");
  let token = result.undo_token.unwrap();
  assert!(token.contains("+stacks:"), "{token}");

  // a restack onto the parent the store names already rewrites nothing
  let head = test_repo.head();
  let result = restack_branch(&test_repo, "login", Some("docs")).unwrap();
  assert_eq!((result.undo_token, test_repo.head()), (None, head));

  // one undo moves HEAD and the stack parents back
  undo_regroup(&test_repo, &token).unwrap();
  assert_eq!(test_repo.get_commit_messages(3), ["(login) Add button", "(docs) Document", "(auth/login) Add form"]);
  assert_eq!(stack_parents(&test_repo), "");
}

#[test]
fn unstack_removes_the_line_and_the_parent_levels() {
  let test_repo = stacked_repo();
  test_repo.create_commit("(login) Add button", "button.rs", "// button");
  restack_branch(&test_repo, "login", Some("auth")).unwrap();
  assert_eq!(stack_parents(&test_repo), "login\tauth\n");

  let result = restack_branch(&test_repo, "login", None).unwrap();
  assert_eq!(test_repo.get_commit_messages(3), ["(login) Add button", "(docs) Document", "(login) Add form"]);
  assert_eq!(result.commits.len(), 1);
  assert_eq!(stack_parents(&test_repo), "");

  // a root is not stacked
  let error = restack_branch(&test_repo, "login", None).unwrap_err();
  assert!(error.to_string().contains("not stacked"), "{error:#}");
}

/// `branch` taken out of its stack, as the rewrite `TakeOut` runs it
fn take_out(test_repo: &TestRepo, branch: &str) -> anyhow::Result<MoveCommitsResult> {
  let outcome = restack_core(test_repo.git_executor(), &path(test_repo), &Restack::TakeOut { leaf: branch }, &RegroupOptions::default())?;
  Ok(move_result(&outcome, &[], Some(branch.to_owned())))
}

#[test]
fn take_out_of_a_middle_branch_restacks_its_children_onto_its_parent() {
  let test_repo = repo_with(&["(core) Add core", "(core/auth) Add auth", "(core/auth/login) Add form"]);
  let result = take_out(&test_repo, "auth").unwrap();
  // auth a root, login on core: the levels of auth are gone from every path, core stays the parent of login
  assert_eq!(test_repo.get_commit_messages(3), ["(login) Add form", "(auth) Add auth", "(core) Add core"]);
  assert_eq!(stack_parents(&test_repo), "login\tcore\n");

  // one undo brings the stack back
  undo_regroup(&test_repo, &result.undo_token.unwrap()).unwrap();
  assert_eq!(test_repo.get_commit_messages(3), ["(core/auth/login) Add form", "(core/auth) Add auth", "(core) Add core"]);
  assert_eq!(stack_parents(&test_repo), "");
}

#[test]
fn take_out_of_a_root_makes_its_children_roots_and_splits_a_fork() {
  let test_repo = stacked_repo();
  test_repo.create_commit("(auth/oauth) Add oauth", "oauth.rs", "// oauth");
  restack_branch(&test_repo, "docs", Some("login")).unwrap();
  let result = take_out(&test_repo, "auth").unwrap();
  // login and oauth are roots now; docs stays on login: the rest of the stack is whole
  assert_eq!(
    test_repo.get_commit_messages(4),
    ["(oauth) Add oauth", "(docs) Document", "(login) Add form", "(auth) Add auth"]
  );
  assert_eq!(stack_parents(&test_repo), "docs\tlogin\n");
  assert!(result.undo_token.is_some());
}

#[test]
fn take_out_refuses_a_branch_nothing_is_stacked_on() {
  let test_repo = stacked_repo();
  for leaf in ["login", "docs"] {
    let error = take_out(&test_repo, leaf).unwrap_err();
    assert!(error.to_string().contains(&format!("No branch is stacked on {leaf}")), "{error:#}");
  }
}

/// A stacked repository with `subjects` committed on top of its first commit
fn repo_with(subjects: &[&str]) -> TestRepo {
  let test_repo = TestRepo::new();
  test_repo.create_commit("Initial commit", "README.md", "# Test");
  for (index, subject) in subjects.iter().enumerate() {
    test_repo.create_commit(subject, &format!("file{index}.txt"), subject);
  }
  test_repo
}

/// The problems of `branch` as the grouping places it
fn problems_of(test_repo: &TestRepo, branch: &str) -> Vec<StackProblemView> {
  let grouping = group_commits_ahead_of_baseline(test_repo.git_executor(), &path(test_repo), "test-prefix").unwrap();
  grouping.placements.unwrap().get(branch).map_or_default(|stack| stack.problems.clone())
}

#[test]
fn each_restack_a_stack_problem_offers_removes_it() {
  let cases: [(&[&str], &str); 3] = [
    (&["(x) X", "(y) Y", "(x/login) A", "(y/login) B"], "login"),
    (&["(b/a) A", "(a/b) B"], "a"),
    (&["(a/a) Loop"], "a"),
  ];
  for (subjects, branch) in cases {
    let fixes = problems_of(&repo_with(subjects), branch).remove(0).fixes;
    assert!(!fixes.is_empty(), "{subjects:?}");
    for fix in fixes {
      let test_repo = repo_with(subjects);
      let parent = match &fix {
        StackFix::StackOn(parent) => Some(parent.as_str()),
        StackFix::Unstack => None,
        StackFix::Rename | StackFix::Reword => unreachable!("{fix:?}"),
      };
      restack_branch(&test_repo, branch, parent).unwrap();
      assert_eq!(problems_of(&test_repo, branch), [], "{subjects:?} {fix:?}");
    }
  }
}

#[test]
fn renaming_a_branch_renames_it_in_the_stored_parents() {
  let test_repo = stacked_repo();
  test_repo.create_commit("(guide) Write the guide", "guide.md", "guide");
  restack_branch(&test_repo, "guide", Some("docs")).unwrap();
  restack_branch(&test_repo, "docs", Some("auth")).unwrap();

  // as a child and as a parent, in the transaction of the rename
  let result = rename_branch(&test_repo, "docs", "manual").unwrap();
  assert_eq!(stack_parents(&test_repo), "guide\tmanual\nmanual\tauth\n");
  assert!(result.undo_token.unwrap().contains("+stacks:"));
  rename_branch(&test_repo, "auth", "identity").unwrap();
  assert_eq!(stack_parents(&test_repo), "guide\tmanual\nmanual\tidentity\n");
}

/// The file of the stack parents, empty without the ref
fn stack_parents(test_repo: &TestRepo) -> String {
  test_repo
    .git_executor()
    .execute_command(&["cat-file", "-p", &format!("{STACK_PARENTS_REF}:{STACK_PARENTS_FILE}")], &path(test_repo))
    .map_or_default(|text| if text.is_empty() { text } else { format!("{text}\n") })
}

#[test]
fn stack_together_moves_a_branch_and_keeps_its_existing_parent_and_children() {
  let test_repo = repo_with(&["(alpha) A", "(beta) B", "(epsilon) E", "(gamma) G", "(delta) D"]);
  restack_branch(&test_repo, "beta", Some("alpha")).unwrap();
  restack_branch(&test_repo, "gamma", Some("epsilon")).unwrap();
  restack_branch(&test_repo, "delta", Some("gamma")).unwrap();
  let head = test_repo.head();
  let names = ["gamma", "beta", "alpha"].map(str::to_owned);

  let outcome = restack_core(
    test_repo.git_executor(),
    &path(&test_repo),
    &Restack::Together { names: &names },
    &RegroupOptions::default(),
  )
  .unwrap();

  assert_eq!(
    outcome.stack_parents.unwrap().entries,
    BTreeMap::from([
      ("beta".to_owned(), "alpha".to_owned()),
      ("delta".to_owned(), "gamma".to_owned()),
      ("gamma".to_owned(), "beta".to_owned()),
    ])
  );
  assert_eq!(test_repo.head(), head);
  assert_eq!(stack_parents(&test_repo), "beta\talpha\ndelta\tgamma\ngamma\tbeta\n");
}
