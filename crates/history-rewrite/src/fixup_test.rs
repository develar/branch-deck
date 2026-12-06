use crate::fixup::{FixupRefused, check_fixup_commit, fixup_commit_core, select_fixup};
use crate::repository_lock::RewriteOptions;
use anyhow::Result;
use git_ops::index_commit::NothingStaged;
use git_ops::revs::short_id;
use pretty_assertions::assert_eq;
use test_log::test;
use test_utils::git_test_utils::{TestRepo, baseline_repo};

fn subjects(repo: &TestRepo) -> String {
  repo.git(&["log", "--format=%s"])
}

/// The fixup of `target` with what the index stages, as `brd fixup` commits it outside a lease
fn fixup(repo: &TestRepo, target: &str) -> Result<String> {
  let selection = select_fixup(repo.git_executor(), repo.path_str(), target, None)?;
  Ok(fixup_commit_core(repo.git_executor(), repo.path_str(), &selection, &RewriteOptions::default(), None)?.commit)
}

/// What the index stages is committed on HEAD as `(prefix) fixup! <subject>` of its target, the index and the working
/// tree as they were: a change it does not stage stays in the working tree; its trial writes nothing
#[test]
fn a_fixup_commits_what_the_index_stages_as_the_fixup_of_its_target() -> Result<()> {
  let repo = baseline_repo();
  let target = repo.create_commit("(auth) Add a", "a.txt", "a\n");
  let head = repo.create_commit("(ui) Add b", "b.txt", "b\n");
  std::fs::write(repo.path().join("a.txt"), "a fixed\n")?;
  repo.git(&["add", "a.txt"]);
  std::fs::write(repo.path().join("b.txt"), "b in progress\n")?;
  let staged = repo.git(&["diff", "--cached", "--name-only"]);

  let selection = select_fixup(repo.git_executor(), repo.path_str(), &target[..8], None)?;
  assert_eq!((selection.subject.as_str(), selection.target.as_str()), ("(auth) fixup! Add a", target.as_str()));
  let checked = check_fixup_commit(repo.git_executor(), repo.path_str(), &selection, &RewriteOptions::default(), None)?;
  assert_eq!((checked, repo.head()), (head.clone(), head.clone()), "the trial moves nothing");
  assert_eq!(repo.git(&["for-each-ref", "--format=%(refname)", "refs/branch-deck/"]), "");

  let commit = fixup(&repo, &target)?;
  assert_eq!(repo.head(), commit);
  assert_eq!(subjects(&repo), "(auth) fixup! Add a\n(ui) Add b\n(auth) Add a\nInitial commit");
  assert_eq!(repo.git(&["rev-parse", "HEAD^"]), head);
  assert_eq!(repo.git(&["show", "HEAD:a.txt"]), "a fixed");
  assert_eq!(repo.git(&["show", "HEAD:b.txt"]), "b", "what the index does not stage stays out");
  assert_eq!(repo.git(&["status", "--porcelain"]), "M b.txt", "the index matches HEAD, the working tree stays");
  assert_ne!(staged, "", "the change was staged");
  Ok(())
}

/// A target whose subject an older commit has is named by its id, so the fold finds it; a fixup named as the target is
/// its final target
#[test]
fn a_fixup_names_its_target_by_id_when_an_older_commit_has_its_subject_and_a_fixup_its_final_target() -> Result<()> {
  let repo = baseline_repo();
  repo.create_commit("Add a", "a.txt", "a\n");
  let newer = repo.create_commit("Add a", "a2.txt", "a2\n");
  let fixup_of_newer = repo.create_commit(&format!("fixup! {}", short_id(&newer)), "a2.txt", "a2 fixed\n");

  let selection = select_fixup(repo.git_executor(), repo.path_str(), &newer, None)?;
  assert_eq!(selection.subject, format!("fixup! {}", short_id(&newer)));
  let selection = select_fixup(repo.git_executor(), repo.path_str(), &fixup_of_newer, None)?;
  assert_eq!(selection.target, newer, "the final target of a fixup");
  Ok(())
}

/// A target not ahead, an orphan fixup, an index that stages nothing: refused, nothing written
#[test]
fn a_fixup_refuses_what_no_fixup_can_be_made_of() {
  let repo = baseline_repo();
  let initial = repo.head();
  let target = repo.create_commit("(auth) Add a", "a.txt", "a\n");
  let orphan = repo.create_commit("fixup! Nothing like it", "c.txt", "c\n");
  let head = repo.head();

  let error = fixup(&repo, &initial).unwrap_err();
  assert_eq!(error.downcast_ref::<FixupRefused>(), Some(&FixupRefused::NotAhead(initial)));
  let error = fixup(&repo, &orphan).unwrap_err();
  assert_eq!(error.downcast_ref::<FixupRefused>(), Some(&FixupRefused::OrphanTarget(orphan)));
  let error = fixup(&repo, &target).unwrap_err();
  assert_eq!(error.downcast_ref::<NothingStaged>(), Some(&NothingStaged));
  assert_eq!(repo.head(), head);
  assert_eq!(repo.git(&["for-each-ref", "--format=%(refname)", "refs/branch-deck/"]), "", "no temporary ref left");
}

/// In a lease (`lease_home`) the target is among the commits its home branch lacks, and the fixup moves the detached
/// HEAD itself, which stays detached; a commit of the home branch is not ahead
#[test]
fn a_fixup_in_a_lease_moves_its_detached_head() -> Result<()> {
  let repo = baseline_repo();
  let landed = repo.create_commit("(auth) Landed", "landed.txt", "landed\n");
  repo.git(&["branch", "home"]);
  let target = repo.create_commit("(auth) Add a", "a.txt", "a\n");
  repo.git(&["checkout", "-q", "--detach"]);
  std::fs::write(repo.path().join("a.txt"), "a fixed\n")?;
  repo.git(&["add", "a.txt"]);
  let home = Some("refs/heads/home");

  let error = select_fixup(repo.git_executor(), repo.path_str(), &landed, home).unwrap_err();
  assert_eq!(error.downcast_ref::<FixupRefused>(), Some(&FixupRefused::NotAhead(landed)));
  let selection = select_fixup(repo.git_executor(), repo.path_str(), &target, home)?;
  let committed = fixup_commit_core(repo.git_executor(), repo.path_str(), &selection, &RewriteOptions::default(), home)?;
  assert_eq!((repo.head(), committed.previous_head), (committed.commit, target.clone()));
  assert_eq!(repo.git(&["rev-parse", "--abbrev-ref", "HEAD"]), "HEAD", "HEAD stays detached");
  assert_eq!(repo.git(&["rev-parse", "master"]), target, "the branch HEAD was cut from stays");
  Ok(())
}

/// The fixup computes before the repository lock (the commits ahead, the tree of the index, the commit); under it only
/// the witness of HEAD and the move
#[cfg(unix)]
#[test]
fn a_fixup_locks_only_the_witness_and_the_write() -> Result<()> {
  let repo = baseline_repo();
  let target = repo.create_commit("(auth) Add a", "a.txt", "a\n");
  repo.create_commit("(ui) Add b", "b.txt", "b\n");
  std::fs::write(repo.path().join("a.txt"), "a fixed\n")?;
  repo.git(&["add", "a.txt"]);
  let selection = select_fixup(repo.git_executor(), repo.path_str(), &target, None)?;
  let span = test_utils::lock_span::LockSpan::new(&repo.path().join(".git"));
  fixup_commit_core(span.executor(), repo.path_str(), &selection, &RewriteOptions::default(), None)?;
  assert_eq!(span.commands_under_the_lock(), ["for-each-ref", "update-ref"], "{:#?}", span.commands());
  span.assert_before_the_lock(&["write-tree", "fast-import"]);
  Ok(())
}
