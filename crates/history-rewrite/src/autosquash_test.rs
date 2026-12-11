use crate::autosquash::{FoldRange, NothingToSquash, SquashFixupsParams, build_fixup_message, check_fold, plan_autosquash, squash_fixup_commits_core, squash_fixup_commits_on};
use crate::commit_grouper::GroupingInputs;
use crate::repository_lock::LockWait;
use crate::repository_lock::RewriteOptions;
use crate::squash::{RestoreBranchHeadParams, restore_branch_head_core};
use crate::test_commit::commit;
// only the lock-span test, which is unix only as `test_utils::lock_span`
#[cfg(unix)]
use crate::test_commit::write_mapping_notes;
use domain_types::commit::Commit;
use domain_types::rewrite::{AutosquashPlan, AutosquashScope, FixupKind, OrphanFixup, PlannedFixup, PlannedGroup, SquashFixupsResult};
use git_ops::rewrite_guard::HeadMoved;
use pretty_assertions::assert_eq;
use sync_utils::commit_subject::subject_parts;
use test_log::test;
use test_utils::git_test_utils::{TestRepo, append_config};

/// Commits with the ids `c0`, `c1`, … oldest first
fn commits(messages: &[&str]) -> Vec<Commit> {
  messages.iter().enumerate().map(|(index, message)| commit(&format!("c{index}"), message)).collect()
}

/// `target <- fixup, fixup` per group, by id, then the orphans
fn summary(plan: &AutosquashPlan) -> (Vec<String>, Vec<&str>) {
  let groups = plan
    .groups
    .iter()
    .map(|group| {
      let folded: Vec<&str> = group.folded.iter().map(|fixup| fixup.commit_id.as_str()).collect();
      format!("{} <- {}", group.target, folded.join(", "))
    })
    .collect();
  let orphans = plan.orphans.iter().map(|orphan| orphan.commit_id.as_str()).collect();
  (groups, orphans)
}

fn plan(messages: &[&str]) -> (Vec<String>, Vec<String>) {
  let plan = plan_autosquash(&commits(messages), &GroupingInputs::default());
  let (groups, orphans) = summary(&plan);
  (groups, orphans.into_iter().map(str::to_string).collect())
}

fn groups(list: &[&str]) -> Vec<String> {
  list.iter().map(|it| (*it).to_string()).collect()
}

#[test]
fn matches_the_exact_subject_and_keeps_the_details() {
  let plan = plan_autosquash(
    &commits(&[
      "(auth) Add login",
      "(docs) Document",
      "fixup! (auth) Add login",
      "squash! (docs) Document\n\nMore",
      "amend! (auth) Add login\n\n(auth) Log in",
    ]),
    &GroupingInputs::default(),
  );
  assert_eq!(
    plan,
    AutosquashPlan {
      groups: vec![
        PlannedGroup {
          target: "c0".to_string(),
          target_subject: "(auth) Add login".to_string(),
          target_parts: subject_parts("(auth) Add login"),
          branch: Some("auth".to_string()),
          folded: vec![
            PlannedFixup {
              commit_id: "c2".to_string(),
              subject: "fixup! (auth) Add login".to_string(),
              subject_parts: subject_parts("fixup! (auth) Add login"),
              kind: FixupKind::Fixup,
            },
            PlannedFixup {
              commit_id: "c4".to_string(),
              subject: "amend! (auth) Add login".to_string(),
              subject_parts: subject_parts("amend! (auth) Add login"),
              kind: FixupKind::Amend,
            },
          ],
        },
        PlannedGroup {
          target: "c1".to_string(),
          target_subject: "(docs) Document".to_string(),
          target_parts: subject_parts("(docs) Document"),
          branch: Some("docs".to_string()),
          folded: vec![PlannedFixup {
            commit_id: "c3".to_string(),
            subject: "squash! (docs) Document".to_string(),
            subject_parts: subject_parts("squash! (docs) Document"),
            kind: FixupKind::Squash,
          }],
        },
      ],
      orphans: vec![],
    }
  );
}

#[test]
fn matches_the_subject_without_the_prefix() {
  assert_eq!(plan(&["(auth) Add login", "fixup! Add login"]), (groups(&["c0 <- c1"]), vec![]));
  // the prefixes must agree when the fixup names one
  assert_eq!(plan(&["(auth) Add login", "fixup! (docs) Add login"]), (vec![], groups(&["c1"])));
  // an issue key is part of the subject, not a prefix
  assert_eq!(plan(&["ABC-1: Add login", "fixup! ABC-1: Add login"]), (groups(&["c0 <- c1"]), vec![]));
}

#[test]
fn a_fixup_marker_after_the_prefix_names_the_prefixed_subject() {
  assert_eq!(plan(&["(b) Add b", "(other) Other work", "(b) fixup! Add b"]), (groups(&["c0 <- c2"]), vec![]));
}

#[test]
fn a_prefixed_fixup_strips_every_marker_and_takes_the_first_kind() {
  let plan = plan_autosquash(&commits(&["(b) Add b", "(other) Other work", "(b) squash! amend! Add b"]), &GroupingInputs::default());
  assert_eq!(summary(&plan), (groups(&["c0 <- c2"]), vec![]));
  assert_eq!(plan.groups[0].folded[0].kind, FixupKind::Squash);
}

#[test]
fn a_prefixed_fixup_names_a_hash_prefix_by_id() {
  let commits = vec![commit("abcd1234", "(b) Add b"), commit("ffff0000", "(b) fixup! ABCD1")];
  let plan = plan_autosquash(&commits, &GroupingInputs::default());
  assert_eq!(summary(&plan), (groups(&["abcd1234 <- ffff0000"]), vec![]));
}

#[test]
fn a_prefixed_fixup_is_not_a_subject_match_target() {
  assert_eq!(plan(&["(b) Add b", "(b) fixup! Add b", "fixup! (b) fixup! Add b"]), (groups(&["c0 <- c1, c2"]), vec![]));
}

#[test]
fn matches_a_unique_hash_prefix() {
  let commits = vec![
    commit("abcd1234", "Add a"),
    commit("abcd5678", "Add b"),
    commit("ffff0000", "fixup! abcd5"),
    commit("ffff1111", "fixup! ABCD1"),
    // ambiguous among the commits of the range
    commit("ffff2222", "fixup! abcd"),
    // too short
    commit("ffff3333", "fixup! abc"),
  ];
  let plan = plan_autosquash(&commits, &GroupingInputs::default());
  assert_eq!(summary(&plan), (groups(&["abcd1234 <- ffff1111", "abcd5678 <- ffff0000"]), vec!["ffff2222", "ffff3333"]));
}

#[test]
fn falls_back_to_a_subject_starting_with_the_text() {
  assert_eq!(
    plan(&["Add login form", "(auth) Add logout", "fixup! Add login", "fixup! Add log"]),
    (groups(&["c0 <- c2, c3"]), vec![])
  );
  assert_eq!(plan(&["(auth) Add logout", "fixup! (auth) Add log"]), (groups(&["c0 <- c1"]), vec![]));
}

#[test]
fn strips_every_marker_and_takes_the_kind_from_the_first() {
  let plan = plan_autosquash(&commits(&["Add a", "fixup! fixup! Add a", "squash!  amend! Add a"]), &GroupingInputs::default());
  let kinds: Vec<FixupKind> = plan.groups[0].folded.iter().map(|fixup| fixup.kind).collect();
  assert_eq!(summary(&plan), (groups(&["c0 <- c1, c2"]), vec![]));
  assert_eq!(kinds, [FixupKind::Fixup, FixupKind::Squash]);
}

#[test]
fn resolves_a_fixup_of_a_fixup_to_the_final_target() {
  let commits = vec![commit("aaaa0000", "Add a"), commit("bbbb0000", "fixup! Add a"), commit("cccc0000", "fixup! bbbb0000")];
  assert_eq!(
    summary(&plan_autosquash(&commits, &GroupingInputs::default())),
    (groups(&["aaaa0000 <- bbbb0000, cccc0000"]), vec![])
  );

  // a fixup of an orphan has no target either
  let commits = vec![commit("aaaa0000", "fixup! Gone"), commit("bbbb0000", "fixup! aaaa0000")];
  assert_eq!(summary(&plan_autosquash(&commits, &GroupingInputs::default())), (vec![], vec!["aaaa0000", "bbbb0000"]));
}

#[test]
fn picks_the_oldest_of_duplicate_subjects() {
  assert_eq!(plan(&["Add a", "Add a", "fixup! Add a"]), (groups(&["c0 <- c2"]), vec![]));
}

#[test]
fn orphans_a_fixup_without_an_older_target() {
  // the target is newer than the fixup
  assert_eq!(plan(&["fixup! Add a", "Add a"]), (vec![], groups(&["c0"])));
  // the target is not in the range
  let outside = plan_autosquash(&commits(&["Add b", "fixup! (auth) Add a"]), &GroupingInputs::default());
  assert_eq!(
    outside.orphans,
    [OrphanFixup {
      commit_id: "c1".to_string(),
      subject: "fixup! (auth) Add a".to_string(),
      subject_parts: subject_parts("fixup! (auth) Add a"),
      branch: Some("auth".to_string()),
    }]
  );
  // an empty target text matches nothing
  assert_eq!(plan(&["Add a", "fixup! "]).1, groups(&["c1"]));
}

#[test]
fn needs_the_space_after_the_marker() {
  assert_eq!(plan(&["Add a", "fixup!Add a", "squash!Add a"]), (vec![], vec![]));
  // an ordinary subject that looks like a marker can be a target
  assert_eq!(plan(&["fixup!Add a", "fixup! fixup!Add a"]), (groups(&["c0 <- c1"]), vec![]));
}

#[test]
fn a_subject_without_a_marker_is_never_a_fixup() {
  // an issue key or a prefix is no marker, also when an older commit has the same subject or starts with it
  assert_eq!(
    plan(&["ABC-1 Fix x", "(auth) Add a", "ABC-1 Fix x", "(auth) Add a", "(auth) ABC-1 Fix x", "ABC-1 Fix x again"]),
    (vec![], vec![])
  );
  // a prefixed commit stays the target of a fixup that names it
  assert_eq!(plan(&["ABC-1 Fix x", "(auth) Add a", "fixup! (auth) Add a"]), (groups(&["c1 <- c2"]), vec![]));
}

#[test]
fn builds_the_message_like_git() {
  let target = "(auth) Add login\n\nThe form\n";
  assert_eq!(build_fixup_message(target, &[(FixupKind::Fixup, "fixup! (auth) Add login\n\nignored")]), None);
  // a squash appends its body, without the marker line
  assert_eq!(
    build_fixup_message(target, &[(FixupKind::Squash, "squash! (auth) Add login\n\n\nAlso validate\n")]),
    Some("(auth) Add login\n\nThe form\n\nAlso validate".to_string())
  );
  // an amend replaces the message with its body; a later squash appends to it
  assert_eq!(
    build_fixup_message(
      target,
      &[
        (FixupKind::Amend, "amend! (auth) Add login\n\n(auth) Log in\n\nWith a form"),
        (FixupKind::Fixup, "fixup! (auth) Add login"),
        (FixupKind::Squash, "squash! (auth) Add login\n\nValidate"),
      ]
    ),
    Some("(auth) Log in\n\nWith a form\n\nValidate".to_string())
  );
  // without a body, a squash or an amend keeps the message
  assert_eq!(build_fixup_message(target, &[(FixupKind::Squash, "squash! X"), (FixupKind::Amend, "amend! X\n\n")]), None);
}

// ---- on a repository ----

fn repo_path(test_repo: &TestRepo) -> String {
  test_repo.path().to_str().unwrap().to_string()
}

/// The squash of the fixups of `scope` on the HEAD the app's request names, `expected_head`
fn squash_fixups(test_repo: &TestRepo, expected_head: &str, scope: AutosquashScope) -> anyhow::Result<SquashFixupsResult> {
  let params = SquashFixupsParams {
    repository_path: repo_path(test_repo),
    scope,
  };
  let options = RewriteOptions {
    expect_head: Some(expected_head.to_string()),
    ..RewriteOptions::default()
  };
  squash_fixup_commits_core(test_repo.git_executor(), &params, &options)
}

fn messages(test_repo: &TestRepo) -> String {
  test_repo.log(&["--format=%B--"]).unwrap().trim_end().to_string()
}

/// `Initial`, then `(a) Add a`, `(b) Add b` and their fixups interleaved
fn interleaved_repo() -> (TestRepo, String) {
  let test_repo = TestRepo::new();
  test_repo.create_commit("Initial", "README.md", "readme");
  test_repo.create_commit("(a) Add a", "a.txt", "a");
  test_repo.create_commit("(b) Add b", "b.txt", "b");
  test_repo.create_commit("fixup! (a) Add a", "a.txt", "a fixed");
  test_repo.create_commit("squash! Add b\n\nAlso b2", "b2.txt", "b2");
  let head = test_repo.create_commit("fixup! (c) Gone", "c.txt", "c");
  (test_repo, head)
}

/// A fixup that cancels its target takes it out of the history with it, the other groups folded as always, HEAD's
/// tree kept; the result names it without a new id, and its check says so before the fold
#[test]
fn a_target_its_fixups_cancel_leaves_the_history_with_them() {
  let test_repo = TestRepo::new();
  test_repo.create_commit("Initial", "README.md", "readme");
  let cancelled = test_repo.create_commit("(a) Add a", "a.txt", "a");
  let kept = test_repo.create_commit("(b) Add b", "b.txt", "b");
  test_repo.git(&["rm", "-q", "a.txt"]);
  test_repo.git(&["commit", "-q", "-m", "fixup! (a) Add a"]);
  let head = test_repo.create_commit("fixup! (b) Add b", "b.txt", "b fixed");
  let tree = test_repo.git(&["rev-parse", "HEAD^{tree}"]);
  let params = SquashFixupsParams {
    repository_path: repo_path(&test_repo),
    scope: AutosquashScope::All,
  };
  let dropped = check_fold(test_repo.git_executor(), &params, &RewriteOptions::default(), None, None).unwrap();
  assert_eq!(dropped, std::slice::from_ref(&cancelled));
  // the check moves nothing and leaves no temporary ref
  assert_eq!(test_repo.head(), head);
  assert_eq!(test_repo.git(&["for-each-ref", "--format=%(refname)", "refs/branch-deck/"]), "");

  let result = squash_fixups(&test_repo, &head, AutosquashScope::All).unwrap();

  assert_eq!(messages(&test_repo), "(b) Add b\n--\nInitial\n--");
  assert_eq!(test_repo.git(&["rev-parse", "HEAD^{tree}"]), tree);
  assert_eq!(result.squashed_count, 2);
  let targets: Vec<_> = result.squashed.iter().map(|target| (target.target.clone(), target.new_id.clone())).collect();
  assert_eq!(targets, [(cancelled, None), (kept, Some(test_repo.head()))]);
}

#[test]
fn squashes_interleaved_groups_in_one_rewrite() {
  let (test_repo, head) = interleaved_repo();
  let range = FoldRange::read(test_repo.git_executor(), &repo_path(&test_repo)).unwrap();
  assert_eq!(range.head(), head);
  let plan = range.plan();
  assert_eq!(plan.groups.len(), 2);

  let result = squash_fixups(&test_repo, &head, AutosquashScope::All).unwrap();

  assert_eq!(messages(&test_repo), "fixup! (c) Gone\n--\n(b) Add b\n\nAlso b2\n--\n(a) Add a\n--\nInitial\n--");
  assert_eq!(result.squashed_count, 2);
  assert_eq!(result.previous_head, head);
  assert_eq!(result.new_head, test_repo.head());
  assert_eq!(result.squashed.len(), 2);
  assert_eq!(result.squashed[0].new_id, Some(test_repo.rev_parse("HEAD~2").unwrap()));
  assert_eq!(result.squashed[1].new_id, Some(test_repo.rev_parse("HEAD~1").unwrap()));
  // what it squashed, as the plan names it
  let squashed: Vec<_> = result
    .squashed
    .iter()
    .map(|target| (target.target.clone(), target.subject.clone(), target.fixups.clone()))
    .collect();
  let planned: Vec<_> = plan
    .groups
    .iter()
    .map(|group| {
      (
        group.target.clone(),
        group.target_subject.clone(),
        group.folded.iter().map(|fixup| fixup.commit_id.clone()).collect(),
      )
    })
    .collect();
  assert_eq!(squashed, planned);
  assert_eq!(squashed.iter().map(|(_, subject, _)| subject.as_str()).collect::<Vec<_>>(), ["(a) Add a", "(b) Add b"]);
  assert_eq!(result.orphans.iter().map(|orphan| orphan.subject.as_str()).collect::<Vec<_>>(), ["fixup! (c) Gone"]);
  assert_eq!(test_repo.rev_parse("HEAD~2:a.txt").unwrap(), test_repo.rev_parse(&format!("{head}:a.txt")).unwrap());
  let reflog = test_repo.log(&["-g", "-1", "--format=%gs"]).unwrap();
  assert_eq!(reflog.trim(), "branch-deck: squash fixups");
}

#[cfg(any(unix, windows))]
#[test]
fn a_fold_signs_replacements_and_replayed_commits() {
  #[cfg(windows)]
  if sync_utils::child_process::windowless_command("ssh-keygen").arg("-?").output().is_err() {
    return;
  }

  let (test_repo, head) = interleaved_repo();
  let base = test_repo.git(&["rev-parse", "HEAD~5"]);
  test_repo.enable_ssh_signing();

  let result = squash_fixups(&test_repo, &head, AutosquashScope::All).unwrap();

  let rewritten = test_repo.git(&["rev-list", &format!("{base}..{}", result.new_head)]);
  for commit in rewritten.lines() {
    test_repo.git(&["verify-commit", commit]);
  }
  assert_eq!(test_repo.git(&["log", "--format=%G?", &format!("{base}..{}", result.new_head)]).trim(), "G\nG\nG");
}

#[test]
fn squashes_only_the_fixups_of_one_branch_or_one_fixup() {
  let (test_repo, head) = interleaved_repo();
  let result = squash_fixups(&test_repo, &head, AutosquashScope::Branch("b".to_string())).unwrap();
  assert_eq!(result.squashed_count, 1);
  assert_eq!(result.orphans, vec![]);
  assert_eq!(
    test_repo.log(&["--format=%s"]).unwrap().trim_end(),
    "fixup! (c) Gone\nfixup! (a) Add a\n(b) Add b\n(a) Add a\nInitial"
  );

  // only that fixup, though `(a) Add a` has none other
  let fixup = test_repo.rev_parse("HEAD~1").unwrap();
  squash_fixups(&test_repo, &test_repo.head(), AutosquashScope::Fixup(fixup)).unwrap();
  assert_eq!(test_repo.log(&["--format=%s"]).unwrap().trim_end(), "fixup! (c) Gone\n(b) Add b\n(a) Add a\nInitial");

  // nothing left but an orphan: refused with that orphan and the HEAD it was planned on, which `brd fold` answers
  let head = test_repo.head();
  let error = squash_fixups(&test_repo, &head, AutosquashScope::Branch("c".to_string())).expect_err("only an orphan");
  assert_eq!(format!("{error:#}"), "No fixup commits to squash: 1 without a target in this range");
  let nothing = error.downcast_ref::<NothingToSquash>().unwrap_or_else(|| panic!("not NothingToSquash: {error:#}"));
  let orphans: Vec<&str> = nothing.orphans.iter().map(|orphan| orphan.subject.as_str()).collect();
  assert_eq!((nothing.head.as_str(), orphans), (head.as_str(), vec!["fixup! (c) Gone"]));
  let error = squash_fixups(&test_repo, &head, AutosquashScope::Unassigned).expect_err("no unassigned fixups");
  assert_eq!(format!("{error:#}"), "No fixup commits to squash");
}

/// Whether HEAD names no branch
fn is_detached(test_repo: &TestRepo) -> bool {
  test_repo.git(&["rev-parse", "--abbrev-ref", "HEAD"]) == "HEAD"
}

/// In a lease (`lease_home`) the fold reads the fixups among the commits its home branch lacks and moves the detached
/// HEAD with compare-and-swap, HEAD's tree kept: the home branch and the branch HEAD was cut from stay, a fixup of a
/// commit the home branch has is an orphan, and the undo moves the detached HEAD back
#[test]
fn a_fold_in_a_lease_moves_its_detached_head() {
  let test_repo = TestRepo::new();
  test_repo.create_commit("Initial", "README.md", "readme");
  let landed = test_repo.create_commit("(a) Landed", "landed.txt", "landed");
  test_repo.git(&["branch", "home"]);
  test_repo.create_commit("(a) Add a", "a.txt", "a");
  let orphan = test_repo.create_commit("fixup! (a) Landed", "landed.txt", "landed fixed");
  test_repo.create_commit("fixup! (a) Add a", "a.txt", "a fixed");
  test_repo.git(&["checkout", "-q", "--detach"]);
  let (head, tree) = (test_repo.head(), test_repo.git(&["rev-parse", "HEAD^{tree}"]));
  let params = SquashFixupsParams {
    repository_path: repo_path(&test_repo),
    scope: AutosquashScope::All,
  };

  let result = squash_fixup_commits_on(test_repo.git_executor(), &params, &RewriteOptions::default(), None, Some("refs/heads/home")).unwrap();

  assert_eq!(test_repo.log(&["--format=%s"]).unwrap().trim_end(), "fixup! (a) Landed\n(a) Add a\n(a) Landed\nInitial");
  assert!(is_detached(&test_repo), "HEAD stays detached");
  assert_eq!((result.previous_head.as_str(), result.new_head.as_str()), (head.as_str(), test_repo.head().as_str()));
  assert_eq!(test_repo.git(&["rev-parse", "HEAD^{tree}"]), tree);
  assert_eq!(test_repo.git(&["rev-parse", "home"]), landed, "the home branch stays");
  assert_eq!(test_repo.git(&["rev-parse", "master"]), head, "the branch HEAD was cut from stays");
  let orphans: Vec<&str> = result.orphans.iter().map(|orphan| orphan.commit_id.as_str()).collect();
  assert_eq!(orphans, [orphan.as_str()], "its target is on the home branch");

  let undo = RestoreBranchHeadParams {
    repository_path: repo_path(&test_repo),
    expected_head: result.new_head,
    previous_head: head.clone(),
  };
  restore_branch_head_core(test_repo.git_executor(), &undo, LockWait::default()).unwrap();
  assert_eq!(test_repo.head(), head);
  assert!(is_detached(&test_repo), "HEAD stays detached");
}

/// The plan of a fold on HEAD, in a lease on `home` or outside one, by id: `target <- fixups` per group, then the orphans
fn fold_plan(test_repo: &TestRepo, home: Option<&str>) -> (Vec<String>, Vec<String>) {
  let plan = FoldRange::read_for(test_repo.git_executor(), &repo_path(test_repo), home).unwrap().plan();
  let (groups, orphans) = summary(&plan);
  (groups, orphans.into_iter().map(str::to_string).collect())
}

/// A remote `origin` that fetches every branch into `refs/remotes/origin/`, and the upstreams of `branches` on it
fn with_origin(test_repo: &TestRepo, branches: &[&str]) {
  with_remote(test_repo, "origin", branches);
}

/// A remote `remote` that fetches every branch into `refs/remotes/<remote>/`, and the upstreams of `branches` on it
fn with_remote(test_repo: &TestRepo, remote: &str, branches: &[&str]) {
  let mut config = vec![
    (format!("remote.{remote}.url"), ".".to_string()),
    (format!("remote.{remote}.fetch"), format!("+refs/heads/*:refs/remotes/{remote}/*")),
  ];
  for branch in branches {
    config.push((format!("branch.{branch}.remote"), remote.to_string()));
    config.push((format!("branch.{branch}.merge"), format!("refs/heads/{branch}")));
  }
  let config: Vec<(&str, &str)> = config.iter().map(|(key, value)| (key.as_str(), value.as_str())).collect();
  append_config(test_repo.path(), &config);
}

/// A commit and its fixup on HEAD, as another session pushed them (`feat(x): a`)
fn publish_a_fixup(test_repo: &TestRepo) {
  test_repo.create_commit("feat(x): a", "a.txt", "a");
  test_repo.create_commit("fixup! feat(x): a", "a.txt", "a2");
}

/// HEAD detached, as a lease has it, then the lease's own commit and its fixup: the group a fold plans of them
fn own_fixup_on_a_detached_head(test_repo: &TestRepo) -> String {
  test_repo.git(&["checkout", "-q", "--detach"]);
  let own = test_repo.create_commit("(y) feat(y): b", "b.txt", "b");
  let own_fixup = test_repo.create_commit("(y) fixup! feat(y): b", "b.txt", "b2");
  format!("{own} <- {own_fixup}")
}

/// The repro of #328: the home branch of a lease is behind its upstream, which holds a published fixup with its target,
/// and the lease works on the upstream. The fold reads only the lease's own commits: what the upstream has is published,
/// whatever the home branch lacks (an upstream named as no baseline, so only the upstream excludes them)
#[test]
fn a_fold_in_a_lease_leaves_the_fixups_the_upstream_of_its_home_has() {
  let test_repo = TestRepo::new();
  test_repo.create_commit("chore: base", "z.txt", "0");
  test_repo.git(&["branch", "release"]);
  with_origin(&test_repo, &["release"]);
  publish_a_fixup(&test_repo);
  // the fetch: the home branch stays behind
  test_repo.git(&["update-ref", "refs/remotes/origin/release", "HEAD"]);
  let own = own_fixup_on_a_detached_head(&test_repo);

  assert_eq!(fold_plan(&test_repo, Some("refs/heads/release")), (vec![own], vec![]));
}

/// A lease cut from a home branch without an upstream and switched onto `origin/main`: what `main` of a remote has is
/// published too. A virtual branch pushed under it (`origin/user/virtual/main`) is no baseline: the lease's commits on it
/// stay its own
#[test]
fn a_fold_in_a_lease_on_the_main_of_a_remote_leaves_its_fixups() {
  let test_repo = TestRepo::new();
  test_repo.create_commit("chore: base", "z.txt", "0");
  test_repo.git(&["branch", "home"]);
  with_origin(&test_repo, &[]);
  publish_a_fixup(&test_repo);
  test_repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
  let own = own_fixup_on_a_detached_head(&test_repo);
  test_repo.git(&["update-ref", "refs/remotes/origin/user/virtual/main", "HEAD"]);

  assert_eq!(fold_plan(&test_repo, Some("refs/heads/home")), (vec![own], vec![]));
}

/// A home branch whose upstream is gone (its remote branch deleted, then `git fetch --prune`): the upstream publishes
/// nothing and the range reads no missing ref, while `main` of the remote still publishes its commits
#[test]
fn a_fold_in_a_lease_of_a_home_whose_upstream_is_gone_reads_no_missing_ref() {
  let test_repo = TestRepo::new();
  test_repo.create_commit("chore: base", "z.txt", "0");
  test_repo.git(&["branch", "feature"]);
  with_origin(&test_repo, &["feature"]);
  test_repo.git(&["update-ref", "refs/remotes/origin/feature", "HEAD"]);
  publish_a_fixup(&test_repo);
  test_repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
  // the prune
  test_repo.git(&["update-ref", "-d", "refs/remotes/origin/feature"]);
  let own = own_fixup_on_a_detached_head(&test_repo);

  assert_eq!(fold_plan(&test_repo, Some("refs/heads/feature")), (vec![own], vec![]));
}

/// A clone of an empty repository, committed to before its first push: the home branch has an upstream in the config
/// and no remote-tracking ref yet, so nothing is published and the range is what the home branch lacks
#[test]
fn a_fold_in_a_lease_of_a_clone_of_an_empty_repository_reads_what_the_home_lacks() {
  let test_repo = TestRepo::new();
  with_origin(&test_repo, &["master"]);
  test_repo.create_commit("chore: base", "z.txt", "0");
  let own = own_fixup_on_a_detached_head(&test_repo);

  assert_eq!(fold_plan(&test_repo, Some("refs/heads/master")), (vec![own], vec![]));
}

/// A remote whose name has a slash (`my/fork`), the home branch without an upstream: `main` of that remote publishes its
/// commits as of any other
#[test]
fn a_fold_in_a_lease_on_the_main_of_a_remote_named_with_a_slash_leaves_its_fixups() {
  let test_repo = TestRepo::new();
  test_repo.create_commit("chore: base", "z.txt", "0");
  test_repo.git(&["branch", "home"]);
  with_remote(&test_repo, "my/fork", &[]);
  publish_a_fixup(&test_repo);
  test_repo.git(&["update-ref", "refs/remotes/my/fork/main", "HEAD"]);
  let own = own_fixup_on_a_detached_head(&test_repo);

  assert_eq!(fold_plan(&test_repo, Some("refs/heads/home")), (vec![own], vec![]));
}

/// A home branch ahead of its upstream, with a commit not pushed yet: the range of the lease is what the home branch
/// lacks, as without an upstream, so the home's own commit is no target and its fixup in the lease is an orphan
#[test]
fn a_fold_in_a_lease_of_a_home_ahead_of_its_upstream_reads_what_the_home_lacks() {
  let test_repo = TestRepo::new();
  test_repo.create_commit("chore: base", "z.txt", "0");
  test_repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
  with_origin(&test_repo, &["main"]);
  test_repo.create_commit("feat(m): not pushed", "m.txt", "m");
  test_repo.git(&["branch", "main"]);
  test_repo.git(&["checkout", "-q", "--detach"]);
  let own = test_repo.create_commit("(y) feat(y): b", "b.txt", "b");
  let orphan = test_repo.create_commit("fixup! feat(m): not pushed", "m.txt", "m2");
  let own_fixup = test_repo.create_commit("(y) fixup! feat(y): b", "b.txt", "b2");

  assert_eq!(fold_plan(&test_repo, Some("refs/heads/main")), (vec![format!("{own} <- {own_fixup}")], vec![orphan]));
}

/// Outside a lease the range is the commits ahead of the upstream of the checked out branch: a published fixup and its
/// target are no part of it
#[test]
fn a_fold_outside_a_lease_reads_the_commits_ahead_of_the_upstream() {
  let test_repo = TestRepo::new();
  test_repo.create_commit("chore: base", "z.txt", "0");
  with_origin(&test_repo, &["master"]);
  publish_a_fixup(&test_repo);
  test_repo.git(&["update-ref", "refs/remotes/origin/master", "HEAD"]);
  let own = test_repo.create_commit("(y) feat(y): b", "b.txt", "b");
  let own_fixup = test_repo.create_commit("(y) fixup! feat(y): b", "b.txt", "b2");

  assert_eq!(fold_plan(&test_repo, None), (vec![format!("{own} <- {own_fixup}")], vec![]));
}

#[test]
fn refuses_when_the_branch_moved_since_the_plan() {
  let (test_repo, head) = interleaved_repo();
  let later = test_repo.create_commit("Later", "later.txt", "later");
  let error = squash_fixups(&test_repo, &head, AutosquashScope::All).expect_err("the branch moved");
  let moved = error.downcast_ref::<HeadMoved>().unwrap_or_else(|| panic!("not HeadMoved: {error:#}"));
  assert_eq!((moved.expected.as_str(), moved.actual.as_str()), (head.as_str(), later.as_str()));
  assert_eq!(test_repo.head(), later);
}

#[test]
fn keeps_a_dirty_tree_untouched() {
  let (test_repo, head) = interleaved_repo();
  let path = test_repo.path();
  std::fs::write(path.join("a.txt"), "dirty a\n").unwrap();
  std::fs::write(path.join("new.txt"), "untracked\n").unwrap();
  std::fs::write(path.join("b.txt"), "staged b\n").unwrap();
  test_repo.git_executor().execute_command(&["add", "b.txt"], &repo_path(&test_repo)).unwrap();
  let status_before = test_repo.git_executor().execute_command(&["status", "--porcelain"], &repo_path(&test_repo)).unwrap();

  squash_fixups(&test_repo, &head, AutosquashScope::All).unwrap();

  let status_after = test_repo.git_executor().execute_command(&["status", "--porcelain"], &repo_path(&test_repo)).unwrap();
  assert_eq!(status_after, status_before);
  assert_eq!(std::fs::read_to_string(path.join("a.txt")).unwrap(), "dirty a\n");
  assert_eq!(std::fs::read_to_string(path.join("new.txt")).unwrap(), "untracked\n");
  let staged = test_repo.git_executor().execute_command(&["show", ":b.txt"], &repo_path(&test_repo)).unwrap();
  assert_eq!(staged.trim_end(), "staged b");
}

#[test]
fn refuses_to_combine_messages_in_another_encoding() {
  let test_repo = TestRepo::new();
  test_repo.create_commit("Initial", "README.md", "readme");
  test_repo.set_config("i18n.commitEncoding", "ISO-8859-1").unwrap();
  test_repo.create_commit("Add a", "a.txt", "a");
  test_repo.set_config("i18n.commitEncoding", "UTF-8").unwrap();
  let head = test_repo.create_commit("squash! Add a\n\nMore", "a.txt", "more");

  let error = squash_fixups(&test_repo, &head, AutosquashScope::All).expect_err("a Latin-1 message");
  assert!(format!("{error:#}").contains("encoding ISO-8859-1"), "{error:#}");
  assert_eq!(test_repo.head(), head);
}

fn stacked_plan(messages: &[&str]) -> AutosquashPlan {
  plan_autosquash(&commits(messages), &GroupingInputs::default())
}

#[test]
fn with_stacks_a_fixup_names_the_leaf_of_its_target() {
  let plan = stacked_plan(&[
    "(auth/login) Add form",
    "(docs) Add form",
    "fixup! (login) Add form",
    "fixup! (login) Add f",
    "(login) fixup! Add form",
  ]);
  assert_eq!(summary(&plan), (groups(&["c0 <- c2, c3, c4"]), vec![]));
  assert_eq!(plan.groups[0].branch.as_deref(), Some("login"));

  // the full stack prefix and a deeper declaration of the same leaf agree too
  assert_eq!(
    summary(&stacked_plan(&["(login) Add form", "fixup! (auth/login) Add form"])),
    (groups(&["c0 <- c1"]), vec![])
  );
  assert_eq!(
    summary(&stacked_plan(&["(auth/login/oauth) Add OAuth", "fixup! (oauth) Add OAuth"])),
    (groups(&["c0 <- c1"]), vec![])
  );
}

#[test]
fn with_stacks_another_leaf_does_not_agree() {
  let plan = stacked_plan(&["(auth/login) Add form", "fixup! (auth) Add form"]);
  assert_eq!(summary(&plan), (vec![], vec!["c1"]));
  assert_eq!(plan.orphans[0].branch.as_deref(), Some("auth"));
}

#[test]
fn the_plan_matches_a_fixup_by_the_leaf_of_its_prefix() {
  let test_repo = TestRepo::new();
  test_repo.create_commit("Initial", "README.md", "# Test");
  test_repo.create_commit("(auth/login) Add form", "form.txt", "form");
  test_repo.create_commit("fixup! (login) Add form", "form.txt", "fixed form");

  let plan = FoldRange::read(test_repo.git_executor(), &repo_path(&test_repo)).unwrap().plan();
  assert_eq!(plan.groups.len(), 1);
  assert_eq!(plan.groups[0].branch.as_deref(), Some("login"));
  assert_eq!(plan.orphans, []);
}

/// A fold computes its plan, the squashed commits and the mapping note the replayed commit after the fixup carries
/// before the repository lock; under it only the witness of HEAD and the compare-and-swap move of the branch (C11 of
/// docs/design/rust-domain-authority.md)
#[cfg(unix)]
#[test]
fn a_fold_locks_only_the_witness_and_the_write() {
  let test_repo = TestRepo::new();
  test_repo.create_commit("Initial", "README.md", "readme");
  let login = test_repo.create_commit("(auth) Add login", "login.txt", "login");
  let button = test_repo.create_commit("(ui) Add button", "button.txt", "button");
  let fixup = test_repo.create_commit("fixup! (auth) Add login", "login.txt", "fixed");
  let head = test_repo.create_commit("(ui) Add icon", "icon.txt", "icon");
  // the notes of a synced branch: the one of `Add icon` stays with its replayed copy
  write_mapping_notes(test_repo.git_executor(), test_repo.path_str(), &[&login, &button, &fixup, &head]);
  let span = test_utils::lock_span::LockSpan::new(&test_repo.path().join(".git"));
  let params = SquashFixupsParams {
    repository_path: test_repo.path_str().to_owned(),
    scope: AutosquashScope::All,
  };
  let options = RewriteOptions {
    expect_head: Some(head),
    ..RewriteOptions::default()
  };
  let result = squash_fixup_commits_core(span.executor(), &params, &options).unwrap();
  assert_eq!(result.squashed_count, 1);
  assert_eq!(span.commands_under_the_lock(), ["for-each-ref", "update-ref"], "{:#?}", span.commands());
  span.assert_before_the_lock(&["fast-import", "notes"]);
  assert_ne!(test_repo.git(&["notes", "show", "HEAD"]), "", "the replayed commit carries its note");
}
