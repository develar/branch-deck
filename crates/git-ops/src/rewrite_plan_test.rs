use super::copy_commit::CopyCommitError;
use super::history::History;
use super::ref_transaction::RefTransaction;
use super::revs::resolve_tree_id;
use super::rewrite_plan::{IfEmpty, PlanStep, PreparedRewrite, RefusalKind, Replacement, RewritePlan, prepare_plan, refused_in};
use super::rewrite_test_utils::{assert_no_temp_refs, commit_count, log_format, repo_path, show, status, write_file};
use anyhow::Result;
use test_log::test;
use test_utils::git_test_utils::TestRepo;

/// A plan that replaces `target` with itself and the changes of `folded`
fn squash_plan(repo: &TestRepo, target: &str, folded: &[&str], message: &str) -> Result<(History, RewritePlan)> {
  let ids: Vec<&str> = std::iter::once(target).chain(folded.iter().copied()).collect();
  let history = History::read_to(repo.git_executor(), repo_path(repo), &ids)?;
  let mut plan = RewritePlan::default();
  let replacement = Replacement {
    folded: folded.iter().map(|id| history.position(id)).collect::<Result<_, _>>()?,
    message: Some(message.as_bytes().to_vec()),
    if_empty: IfEmpty::Refuse,
  };
  plan.steps.insert(history.position(target)?, PlanStep::Replace(replacement));
  Ok((history, plan))
}

fn prepare(repo: &TestRepo, history: &History, plan: &RewritePlan) -> Result<PreparedRewrite, CopyCommitError> {
  Ok(prepare_plan(repo.git_executor(), repo_path(repo), history, plan, crate::commit_signing::Signing::Off, false)?.ready(repo.git_executor(), repo_path(repo)))
}

fn squash(repo: &TestRepo, target: &str, folded: &[&str], message: &str) -> Result<()> {
  let (history, plan) = squash_plan(repo, target, folded, message)?;
  prepare(repo, &history, &plan)?.apply(repo.git_executor(), repo_path(repo), RefTransaction::new(), "squash")?;
  Ok(())
}

/// The squash is refused as `kind` naming `commits`, with an error containing `expected`, and nothing changed; the
/// refusal stays typed through the `?` into an `anyhow::Error`
fn assert_squash_refused(repo: &TestRepo, target: &str, folded: &[&str], expected: &str, kind: RefusalKind, commits: &[&str]) -> Result<()> {
  let head_before = repo.head();
  let (history, plan) = squash_plan(repo, target, folded, "Squashed\n")?;
  let error = prepare(repo, &history, &plan).expect_err("squash should be refused");
  assert!(error.to_string().contains(expected), "{error}");
  let wrapped = anyhow::Error::from(error);
  let refused = refused_in(&wrapped).expect("a typed refusal");
  let named: Vec<&str> = refused.commits.iter().map(String::as_str).collect();
  assert_eq!((refused.kind, named.as_slice()), (kind, commits));
  assert_eq!(repo.head(), head_before);
  assert_no_temp_refs(repo)
}

fn tree(repo: &TestRepo, rev: &str) -> Result<String> {
  resolve_tree_id(repo.git_executor(), repo_path(repo), rev)
}

#[test]
fn squash_adjacent_keeps_head_tree_and_target_author() -> Result<()> {
  let repo = TestRepo::new();
  repo.create_commit("Base", "base.txt", "base");
  let target = repo.create_commit_with_timestamp("Add a", "a.txt", "a", Some(1_700_000_000));
  let fixup = repo.create_commit("Add b", "b.txt", "b");
  repo.create_commit("Add c", "c.txt", "c");
  let head_tree = tree(&repo, "HEAD")?;
  let author = log_format(&repo, &target, "%an <%ae> %ad")?;
  write_file(&repo, "base.txt", "dirty")?;

  squash(&repo, &target, &[&fixup], "Add a and b\n")?;

  assert_eq!(commit_count(&repo)?, 3);
  assert_eq!(tree(&repo, "HEAD")?, head_tree);
  assert_eq!(log_format(&repo, "HEAD~1", "%B")?, "Add a and b");
  assert_eq!(log_format(&repo, "HEAD~1", "%an <%ae> %ad")?, author);
  assert_ne!(log_format(&repo, "HEAD~1", "%cd")?, log_format(&repo, "HEAD~1", "%ad")?);
  assert_eq!(show(&repo, "HEAD~1", "b.txt")?, "b");
  assert_eq!(log_format(&repo, "HEAD", "%s")?, "Add c");
  assert_eq!(status(&repo)?, " M base.txt");
  assert_no_temp_refs(&repo)
}

#[test]
fn squash_non_adjacent_moves_later_change_into_oldest() -> Result<()> {
  let repo = TestRepo::new();
  repo.create_commit("Base", "base.txt", "base");
  let target = repo.create_commit("Add a", "a.txt", "1\n");
  repo.create_commit("Add k", "k.txt", "k");
  let fixup = repo.create_commit("Change a", "a.txt", "2\n");
  let head_tree = tree(&repo, "HEAD")?;

  squash(&repo, &target, &[&fixup], "Add a\n")?;

  assert_eq!(commit_count(&repo)?, 3);
  assert_eq!(tree(&repo, "HEAD")?, head_tree);
  assert_eq!(show(&repo, "HEAD~1", "a.txt")?, "2");
  assert_eq!(log_format(&repo, "HEAD", "%s")?, "Add k");
  assert_eq!(status(&repo)?, "");
  assert_no_temp_refs(&repo)
}

#[test]
fn squash_conflicting_with_commit_in_between_changes_nothing() -> Result<()> {
  let repo = TestRepo::new();
  repo.create_commit("Base", "base.txt", "base");
  let target = repo.create_commit("Add x", "x.txt", "1\n");
  repo.create_commit("Change x", "x.txt", "2\n");
  let fixup = repo.create_commit("Change x again", "x.txt", "3\n");

  assert_squash_refused(&repo, &target, &[&fixup], "conflicts", RefusalKind::Conflict, &[&fixup, &target])
}

#[test]
fn refusal_after_writing_a_commit_leaves_no_temp_refs() -> Result<()> {
  let repo = TestRepo::new();
  repo.create_commit("Base", "base.txt", "base");
  let target = repo.create_commit("Add a", "a.txt", "a");
  let fixup = repo.create_commit("Add b", "b.txt", "b");
  let dropped = repo.create_commit("Add c", "c.txt", "1\n");
  repo.create_commit("Change c", "c.txt", "2\n");
  let head_before = repo.head();
  let (history, mut plan) = squash_plan(&repo, &target, &[&fixup], "Add a and b\n")?;
  plan.steps.insert(history.position(&dropped)?, PlanStep::Drop);

  // the squashed commit is written first, then replaying the commit after the dropped one conflicts
  let error = prepare(&repo, &history, &plan).expect_err("the rewrite should conflict");

  assert!(error.to_string().contains("Removing commit"), "{error}");
  assert_eq!(repo.head(), head_before);
  assert_no_temp_refs(&repo)
}

/// A rewrite without files keeps HEAD's tree: a plan whose HEAD would get another one (a drop through
/// `prepare_plan`, which moves no file and no index entry) is refused as a typed `RewriteRefused`, with nothing changed;
/// a drop moves its branch with its files (`unapply`)
#[test]
fn a_plan_that_would_change_the_tree_of_head_is_refused_and_leaves_the_index() -> Result<()> {
  let repo = TestRepo::new();
  repo.create_commit("Base", "base.txt", "base");
  let dropped = repo.create_commit("Add a", "a.txt", "a");
  repo.create_commit("Add b", "b.txt", "b");
  write_file(&repo, "base.txt", "staged")?;
  repo.git(&["add", "base.txt"]);
  let head_before = repo.head();
  let index_before = repo.git(&["ls-files", "-s"]);
  let history = History::read_to(repo.git_executor(), repo_path(&repo), &[dropped.as_str()])?;
  let mut plan = RewritePlan::default();
  plan.steps.insert(history.position(&dropped)?, PlanStep::Drop);

  let error = prepare(&repo, &history, &plan).expect_err("a plan that changes HEAD's tree is refused");

  assert!(error.to_string().contains("would change the files"), "{error}");
  let wrapped = anyhow::Error::from(error);
  assert_eq!(refused_in(&wrapped).map(|refused| refused.kind), Some(RefusalKind::Conflict));
  assert_eq!(repo.head(), head_before);
  assert_eq!(repo.git(&["ls-files", "-s"]), index_before);
  assert_eq!(status(&repo)?, "M  base.txt");
  assert_no_temp_refs(&repo)
}

#[test]
fn squash_refuses_empty_result() -> Result<()> {
  let repo = TestRepo::new();
  repo.create_commit("Base", "x.txt", "0\n");
  let target = repo.create_commit("Change x", "x.txt", "1\n");
  let revert = repo.create_commit("Revert x", "x.txt", "0\n");

  assert_squash_refused(&repo, &target, &[&revert], "leaves no changes", RefusalKind::Empty, &[&target])
}

#[test]
fn squash_refuses_kept_commit_that_becomes_empty() -> Result<()> {
  let repo = TestRepo::new();
  repo.create_commit("Base", "x.txt", "0\n");
  let target = repo.create_commit("Add a", "a.txt", "a");
  // after squashing, x is already 1 when this commit is replayed, so `git replay` drops it; HEAD's tree stays the same
  repo.create_commit("Set x", "x.txt", "1\n");
  let revert = repo.create_commit("Reset x", "x.txt", "0\n");
  let again = repo.create_commit("Set x again", "x.txt", "1\n");

  assert_squash_refused(&repo, &target, &[&revert, &again], "empty", RefusalKind::Empty, &[])
}

#[test]
fn squash_into_root_commit() -> Result<()> {
  let repo = TestRepo::new();
  let root = repo.create_commit("Add a", "a.txt", "a");
  repo.create_commit("Add k", "k.txt", "k");
  let fixup = repo.create_commit("Add b", "b.txt", "b");
  let head_tree = tree(&repo, "HEAD")?;

  squash(&repo, &root, &[&fixup], "Add a and b\n")?;

  assert_eq!(commit_count(&repo)?, 2);
  assert_eq!(tree(&repo, "HEAD")?, head_tree);
  assert_eq!(log_format(&repo, "HEAD~1", "%P")?, "");
  assert_eq!(show(&repo, "HEAD~1", "b.txt")?, "b");
  assert_no_temp_refs(&repo)
}

/// The guards of a rewrite refuse an amend while a merge is in progress, before anything is written (the drop:
/// `unapply_test.rs`)
#[test]
fn rewrite_refused_during_merge() {
  let test_repo = TestRepo::new();
  test_repo.create_commit("Base", "base.rs", "// base");
  let commit = test_repo.create_commit("(feature) Add login", "login.rs", "// login");
  let path = test_repo.path().to_str().unwrap();
  std::fs::write(test_repo.path().join("login.rs"), "// changed").unwrap();
  std::fs::write(test_repo.path().join(".git/MERGE_HEAD"), format!("{commit}\n")).unwrap();

  let amend_error = super::amend_operations::amend_to_commit_in_main(
    test_repo.git_executor(),
    path,
    super::amend_operations::AmendToCommitParams {
      original_commit_id: commit.clone(),
      files: vec!["login.rs".to_string()],
    },
    crate::commit_signing::Signing::Off,
  )
  .unwrap_err()
  .to_string();
  assert!(amend_error.contains("a merge is in progress"), "{amend_error}");
  assert_eq!(test_repo.head(), commit);
  assert_eq!(std::fs::read_to_string(test_repo.path().join("login.rs")).unwrap(), "// changed");
}
