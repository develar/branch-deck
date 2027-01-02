use crate::lease_slot::{commits_beyond_branch, commits_since, unlanded_commits};
use crate::revs::{ref_exists, resolve_commit};
use crate::series::{
  MaterializeOutcome, MaterializeSeriesInput, QUEUE_CANDIDATE_REFS, SeriesError, SeriesLanded, archive_series, drop_materialized_ref, drop_series, import_series, list_series,
  materialize_series, park_series, read_series_entry, series_archive_ref, series_history_ref, series_of_ref, series_ref, validate_candidate_ref, validate_series_name,
};
use pretty_assertions::assert_eq;
use serde_json::json;
use test_utils::git_test_utils::TestRepo;

#[test_log::test]
fn validates_series_names() {
  for valid in ["issue-123", "fix_foo.bar", "area/task-1"] {
    validate_series_name(valid).unwrap_or_else(|e| panic!("{valid} should be valid: {e}"));
  }
  for invalid in ["", "/lead", "trail/", "a//b", "a..b", "with space", "bad~1", "bad^2", "bad:ref", "foo.lock", "a@{b}"] {
    let err = validate_series_name(invalid).unwrap_err();
    assert!(err.is::<SeriesError>(), "{invalid}: {err}");
  }
}

#[test_log::test]
fn park_updates_rev_preserves_history_and_is_invisible_to_branches_and_tags() {
  let repo = TestRepo::new();
  let path = repo.path_str();
  let git = repo.git_executor();

  let base = repo.create_commit("base", "base.txt", "base\n");
  let c1 = repo.create_commit("feat: first commit", "a.txt", "1\n");

  let p1 = park_series(git, path, "fix-alpha", &c1, &base, "2026-12-19T10:00:00Z").unwrap();
  assert_eq!(p1.rev, 1);
  assert_eq!(p1.git_ref, "refs/branch-deck/series/fix-alpha");
  assert_eq!(p1.commit_sha, c1);
  assert_eq!(p1.base_sha, base);
  assert_eq!(p1.previous_rev, None);
  assert_eq!(p1.history_ref, None);

  // Invisible to `git branch` and `git tag`
  let branches = repo.git(&["branch", "--list"]);
  assert!(!branches.contains("fix-alpha"), "{branches}");
  let tags = repo.git(&["tag", "--list"]);
  assert!(tags.trim().is_empty(), "{tags}");

  // Annotated tag peels cleanly in `git rev-parse` and `git merge-base`
  assert_eq!(resolve_commit(git, path, &series_ref("fix-alpha")).unwrap().as_deref(), Some(c1.as_str()));
  let mb = repo.git(&["merge-base", &base, &series_ref("fix-alpha")]);
  assert_eq!(mb.trim(), base);

  let c2 = repo.create_commit("feat: second revision", "a.txt", "2\n");
  let p2 = park_series(git, path, "fix-alpha", &c2, &base, "2026-12-19T11:00:00Z").unwrap();
  assert_eq!(p2.rev, 2);
  assert_eq!(p2.previous_rev, Some(1));
  assert_eq!(p2.previous_commit_sha.as_deref(), Some(c1.as_str()));
  assert_eq!(p2.history_ref.as_deref(), Some("refs/branch-deck/series-history/fix-alpha/1"));

  // Previous SHA saved directly in series-history/<name>/1
  assert_eq!(resolve_commit(git, path, &series_history_ref("fix-alpha", 1)).unwrap().as_deref(), Some(c1.as_str()));

  let entry = read_series_entry(git, path, "fix-alpha").unwrap().unwrap();
  assert_eq!(entry.rev, 2);
  assert_eq!(entry.commit_sha, c2);
  assert_eq!(entry.base_sha, base);
  assert_eq!(entry.updated_at, "2026-12-19T11:00:00Z");
  assert_eq!(entry.subject, "feat: second revision");
  assert_eq!(entry.history.iter().map(|h| h.rev).collect::<Vec<_>>(), vec![1]);
}

#[test_log::test]
fn list_classifies_not_landed_ancestor_and_patch_equivalent() {
  let repo = TestRepo::new();
  let path = repo.path_str();
  let git = repo.git_executor();

  let base0 = repo.create_commit("base 0", "base.txt", "0\n");

  // Series 1: will become an ancestor of main
  let s1 = repo.create_commit("feat: ancestor series", "s1.txt", "one\n");
  park_series(git, path, "s-ancestor", &s1, &base0, "2026-12-19T10:00:00Z").unwrap();

  // Advance main past s1
  let main_mid = repo.create_commit("main advances", "main.txt", "m1\n");

  // Series 2: created on base0, will be cherry-picked onto main (patch_equivalent)
  repo.git(&["checkout", "--detach", &base0]);
  let s2 = repo.create_commit("feat: rebased work", "s2.txt", "two\n");
  park_series(git, path, "s-rebased", &s2, &base0, "2026-12-19T10:05:00Z").unwrap();

  // Series 3: active, not landed
  repo.git(&["checkout", "--detach", &base0]);
  let s3 = repo.create_commit("feat: still active", "s3.txt", "three\n");
  park_series(git, path, "s-active", &s3, &base0, "2026-12-19T10:10:00Z").unwrap();

  // Cherry-pick s2 onto main_mid to make new main tip
  repo.git(&["checkout", "-B", "master", &main_mid]);
  repo.git(&["cherry-pick", &s2]);
  let main_tip = repo.git(&["rev-parse", "HEAD"]).trim().to_string();

  let listed = list_series(git, path, &main_tip).unwrap();
  assert_eq!(listed.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["s-active", "s-ancestor", "s-rebased"]);

  let active = &listed[0];
  assert_eq!(active.landed, SeriesLanded::NotLanded);
  assert_eq!(serde_json::to_value(active.landed).unwrap(), json!(false));
  assert_eq!((active.ahead, active.behind), (1, 3));

  let ancestor = &listed[1];
  assert_eq!(ancestor.landed, SeriesLanded::Ancestor);
  assert_eq!(serde_json::to_value(ancestor.landed).unwrap(), json!("ancestor"));
  assert_eq!((ancestor.ahead, ancestor.behind), (0, 2));

  let rebased = &listed[2];
  assert_eq!(rebased.landed, SeriesLanded::PatchEquivalent);
  assert_eq!(serde_json::to_value(rebased.landed).unwrap(), json!("patch_equivalent"));
  assert_eq!((rebased.ahead, rebased.behind), (1, 3));
}

#[test_log::test]
fn drop_and_archive_clean_active_and_history_refs() {
  let repo = TestRepo::new();
  let path = repo.path_str();
  let git = repo.git_executor();

  let base = repo.create_commit("base", "base.txt", "0\n");
  let c1 = repo.create_commit("c1", "a.txt", "1\n");
  let c2 = repo.create_commit("c2", "a.txt", "2\n");

  park_series(git, path, "to-drop", &c1, &base, "2026-12-19T10:00:00Z").unwrap();
  park_series(git, path, "to-drop", &c2, &base, "2026-12-19T11:00:00Z").unwrap();

  let dropped = drop_series(git, path, "to-drop").unwrap();
  assert_eq!(dropped.rev, 2);
  assert_eq!(dropped.dropped_history_revs, vec![1]);
  assert!(!ref_exists(git, path, &series_ref("to-drop")));
  assert!(!ref_exists(git, path, &series_history_ref("to-drop", 1)));

  let missing = drop_series(git, path, "to-drop").unwrap_err();
  assert!(matches!(missing.downcast_ref::<SeriesError>(), Some(SeriesError::UnknownSeries(name)) if name == "to-drop"));

  // Archive
  import_series(git, path, "to-archive", &c1, &base, Some(3), "2026-12-19T10:00:00Z").unwrap();
  park_series(git, path, "to-archive", &c2, &base, "2026-12-19T11:00:00Z").unwrap();

  let archived = archive_series(git, path, "to-archive", "2026-12").unwrap();
  assert_eq!(archived.rev, 4);
  assert_eq!(archived.dropped_history_revs, vec![3]);
  assert_eq!(archived.archive_ref, series_archive_ref("2026-12", "to-archive"));
  assert!(!ref_exists(git, path, &series_ref("to-archive")));
  assert!(!ref_exists(git, path, &series_history_ref("to-archive", 3)));
  assert_eq!(resolve_commit(git, path, &archived.archive_ref).unwrap().as_deref(), Some(c2.as_str()));
}

#[test_log::test]
fn parked_series_commits_count_as_preserved_for_lease_return_and_reclaim() {
  let repo = TestRepo::new();
  let path = repo.path_str();
  let git = repo.git_executor();

  let base = repo.create_commit("base", "base.txt", "0\n");
  repo.git(&["checkout", "--detach", &base]);
  let c1 = repo.create_commit("work commit", "w.txt", "1\n");

  // Before parking: unlanded in all three checks
  assert_eq!(unlanded_commits(git, path, Some(&base), 20).unwrap().len(), 1);
  assert_eq!(commits_beyond_branch(git, path, "master", Some(&base), 20).unwrap().len(), 1);
  assert_eq!(commits_since(git, path, Some(&base), 20).unwrap().len(), 1);

  // After parking: preserved in all three checks
  park_series(git, path, "preserved-work", &c1, &base, "2026-12-19T12:00:00Z").unwrap();
  assert_eq!(unlanded_commits(git, path, Some(&base), 20).unwrap().len(), 0);
  assert_eq!(commits_beyond_branch(git, path, "master", Some(&base), 20).unwrap().len(), 0);
  assert_eq!(commits_since(git, path, Some(&base), 20).unwrap().len(), 0);

  // A new unparked commit on top is still detected as unlanded
  let _c2 = repo.create_commit("unparked follow-up", "w.txt", "2\n");
  assert_eq!(unlanded_commits(git, path, Some(&base), 20).unwrap().len(), 1);
  assert_eq!(commits_beyond_branch(git, path, "master", Some(&base), 20).unwrap().len(), 1);
  assert_eq!(commits_since(git, path, Some(&base), 20).unwrap().len(), 1);
}

#[test_log::test]
fn list_requires_all_commits_of_multi_commit_series_for_patch_equivalent() {
  let repo = TestRepo::new();
  let path = repo.path_str();
  let git = repo.git_executor();

  let base0 = repo.create_commit("base 0", "base.txt", "0\n");

  // 2-commit series built on base0
  repo.git(&["checkout", "--detach", &base0]);
  let c1 = repo.create_commit("feat: part one", "part1.txt", "one\n");
  let c2 = repo.create_commit("feat: part two", "part2.txt", "two\n");
  park_series(git, path, "multi", &c2, &base0, "2026-12-19T10:00:00Z").unwrap();

  // Advance master with an unrelated commit so cherry-picks have distinct SHAs from c1/c2
  repo.git(&["checkout", "-B", "master", &base0]);
  let _main_adv = repo.create_commit("main advances", "main.txt", "m1\n");

  // Cherry-pick only the first commit onto master -> still NotLanded
  repo.git(&["cherry-pick", &c1]);
  let main_one = repo.git(&["rev-parse", "HEAD"]).trim().to_string();

  let listed_partial = list_series(git, path, &main_one).unwrap();
  assert_eq!(listed_partial.len(), 1);
  assert_eq!(listed_partial[0].landed, SeriesLanded::NotLanded);
  assert_eq!(serde_json::to_value(listed_partial[0].landed).unwrap(), json!(false));

  // Cherry-pick the second commit onto master -> now PatchEquivalent
  repo.git(&["cherry-pick", &c2]);
  let main_both = repo.git(&["rev-parse", "HEAD"]).trim().to_string();

  let listed_full = list_series(git, path, &main_both).unwrap();
  assert_eq!(listed_full.len(), 1);
  assert_eq!(listed_full[0].landed, SeriesLanded::PatchEquivalent);
  assert_eq!(serde_json::to_value(listed_full[0].landed).unwrap(), json!("patch_equivalent"));
}

#[test_log::test]
fn import_is_idempotent_at_active_rev_and_rejects_non_monotonic_revs() {
  let repo = TestRepo::new();
  let path = repo.path_str();
  let git = repo.git_executor();

  let base = repo.create_commit("base", "base.txt", "0\n");
  let c1 = repo.create_commit("feat: first", "a.txt", "1\n");
  let c2 = repo.create_commit("feat: second", "a.txt", "2\n");

  let first = import_series(git, path, "imp", &c1, &base, Some(3), "2026-12-19T10:00:00Z").unwrap();
  assert_eq!(first.rev, 3);
  assert_eq!(first.previous_rev, None);
  assert_eq!(first.history_ref, None);

  // Idempotent re-import of the exact same commit and rev writes no series-history/imp/3
  let again = import_series(git, path, "imp", &c1, &base, Some(3), "2026-12-19T10:05:00Z").unwrap();
  assert_eq!(again.rev, 3);
  assert_eq!(again.commit_sha, c1);
  assert_eq!(again.previous_rev, None);
  assert_eq!(again.history_ref, None);
  assert!(!ref_exists(git, path, &series_history_ref("imp", 3)));

  let entry = read_series_entry(git, path, "imp").unwrap().unwrap();
  assert_eq!(entry.rev, 3);
  assert!(entry.history.is_empty(), "active rev must not appear in history: {:?}", entry.history);

  // Same rev with a different commit SHA is rejected instead of colliding in series-history
  let conflict_same = import_series(git, path, "imp", &c2, &base, Some(3), "2026-12-19T10:06:00Z").unwrap_err();
  assert!(matches!(
    conflict_same.downcast_ref::<SeriesError>(),
    Some(SeriesError::InvalidRevision { requested: 3, current: 3, .. })
  ));

  // Lower rev is also rejected
  let conflict_lower = import_series(git, path, "imp", &c1, &base, Some(2), "2026-12-19T10:07:00Z").unwrap_err();
  assert!(matches!(
    conflict_lower.downcast_ref::<SeriesError>(),
    Some(SeriesError::InvalidRevision { requested: 2, current: 3, .. })
  ));

  // Subsequent park advances to rev 4 and cleanly preserves rev 3 -> c1 in series-history
  let parked = park_series(git, path, "imp", &c2, &base, "2026-12-19T10:10:00Z").unwrap();
  assert_eq!(parked.rev, 4);
  assert_eq!(parked.previous_rev, Some(3));
  assert_eq!(parked.history_ref.as_deref(), Some("refs/branch-deck/series-history/imp/3"));
  assert_eq!(resolve_commit(git, path, &series_history_ref("imp", 3)).unwrap().as_deref(), Some(c1.as_str()));

  // Re-importing rev 4 with c2 keeps history == [3] (never adds 4)
  let again4 = import_series(git, path, "imp", &c2, &base, Some(4), "2026-12-19T10:11:00Z").unwrap();
  assert_eq!(again4.rev, 4);
  assert_eq!(again4.history_ref, None);
  let entry4 = read_series_entry(git, path, "imp").unwrap().unwrap();
  assert_eq!(entry4.history.iter().map(|h| h.rev).collect::<Vec<_>>(), vec![3]);
}

#[test_log::test]
fn archive_updates_existing_archive_ref_in_same_month_via_raw_oid_cas() {
  let repo = TestRepo::new();
  let path = repo.path_str();
  let git = repo.git_executor();

  let base = repo.create_commit("base", "base.txt", "0\n");
  let c1 = repo.create_commit("feat: first attempt", "a.txt", "1\n");
  let c2 = repo.create_commit("feat: second attempt", "a.txt", "2\n");

  park_series(git, path, "repeat-arch", &c1, &base, "2026-12-19T10:00:00Z").unwrap();
  let arch1 = archive_series(git, path, "repeat-arch", "2026-12").unwrap();
  assert_eq!(arch1.archive_ref, series_archive_ref("2026-12", "repeat-arch"));
  assert_eq!(resolve_commit(git, path, &arch1.archive_ref).unwrap().as_deref(), Some(c1.as_str()));

  // Recreate and archive the same series name in the same YYYY-MM month
  park_series(git, path, "repeat-arch", &c2, &base, "2026-12-19T11:00:00Z").unwrap();
  let arch2 = archive_series(git, path, "repeat-arch", "2026-12").unwrap();
  assert_eq!(arch2.archive_ref, arch1.archive_ref);
  assert_eq!(resolve_commit(git, path, &arch2.archive_ref).unwrap().as_deref(), Some(c2.as_str()));
  assert!(!ref_exists(git, path, &series_ref("repeat-arch")));

  // Even if the existing archive ref points to an annotated tag object, CAS reads its raw OID and succeeds
  let c3 = repo.create_commit("feat: third attempt", "a.txt", "3\n");
  repo.git(&["tag", "-a", "tmp-arch-tag", "-m", "annotated tag target", &c2]);
  let annotated_tag_oid = repo.git(&["rev-parse", "refs/tags/tmp-arch-tag"]).trim().to_string();
  let mut tx = crate::ref_transaction::RefTransaction::new();
  tx.update(&arch2.archive_ref, &annotated_tag_oid, Some(&c2));
  tx.commit(git, path, "test-annotated-archive").unwrap();

  park_series(git, path, "repeat-arch", &c3, &base, "2026-12-19T12:00:00Z").unwrap();
  let arch3 = archive_series(git, path, "repeat-arch", "2026-12").unwrap();
  assert_eq!(resolve_commit(git, path, &arch3.archive_ref).unwrap().as_deref(), Some(c3.as_str()));
}

#[test_log::test]
fn validates_candidate_refs() {
  for valid in [format!("{QUEUE_CANDIDATE_REFS}cand-1"), format!("{QUEUE_CANDIDATE_REFS}batch/item_2.a")] {
    validate_candidate_ref(&valid).unwrap_or_else(|e| panic!("{valid} should be valid: {e}"));
  }
  for invalid in [
    "refs/heads/main",
    "refs/tags/v1",
    "refs/branch-deck/series/alpha",
    "refs/branch-deck/queue-candidates/",
    "refs/branch-deck/queue-candidates//a",
    "refs/branch-deck/queue-candidates/a/",
    "refs/branch-deck/queue-candidates/a..b",
    "refs/branch-deck/queue-candidates/foo.lock",
    "refs/branch-deck/queue-candidates/with space",
  ] {
    let err = validate_candidate_ref(invalid).unwrap_err();
    assert!(matches!(err.downcast_ref::<SeriesError>(), Some(SeriesError::InvalidCandidateRef(_))), "{invalid}: {err}");
  }
}

#[test_log::test]
fn materialize_series_replays_linearly_strips_prefix_handles_conflict_and_drops_ref() {
  let repo = TestRepo::new();
  let path = repo.path_str();
  let git = repo.git_executor();

  let base = repo.create_commit("base", "base.txt", "base\n");

  // Series A
  repo.git(&["checkout", "--detach", &base]);
  let a1 = repo.create_commit("(alpha) add a", "a.txt", "from alpha\n");

  // Series B
  repo.git(&["checkout", "--detach", &base]);
  let b1 = repo.create_commit("(beta) add b", "b.txt", "from beta\n");

  // Series C (conflicts with A on a.txt)
  repo.git(&["checkout", "--detach", &base]);
  let c1 = repo.create_commit("(gamma) overwrite a", "a.txt", "from gamma\n");

  // Return to master and make working tree dirty to prove materialization never touches it
  repo.git(&["checkout", "-B", "master", &base]);
  std::fs::write(repo.path().join("base.txt"), "dirty unstaged edit\n").unwrap();
  std::fs::write(repo.path().join("untracked.txt"), "dirty untracked\n").unwrap();

  let cand_ref = "refs/branch-deck/queue-candidates/batch-1";
  let outcome = materialize_series(
    git,
    path,
    &base,
    cand_ref,
    &[
      MaterializeSeriesInput {
        label: "alpha".to_string(),
        commits: vec![a1.clone()],
      },
      MaterializeSeriesInput {
        label: "beta".to_string(),
        commits: vec![b1],
      },
    ],
    true,
  )
  .unwrap();

  let candidate_sha = match outcome {
    MaterializeOutcome::Ok {
      base_sha,
      candidate_sha,
      candidate_ref,
      applied_series,
    } => {
      assert_eq!(base_sha, base);
      assert_eq!(candidate_ref, cand_ref);
      assert_eq!(applied_series, vec!["alpha", "beta"]);
      candidate_sha
    }
    MaterializeOutcome::Conflict { .. } => panic!("expected clean materialization"),
  };

  assert_eq!(resolve_commit(git, path, cand_ref).unwrap().as_deref(), Some(candidate_sha.as_str()));
  let subjects: Vec<String> = repo
    .git(&["log", "--reverse", "--format=%s", &format!("{base}..{candidate_sha}")])
    .lines()
    .map(str::to_string)
    .collect();
  assert_eq!(subjects, vec!["add a", "add b"]);
  assert_eq!(repo.git(&["show", &format!("{candidate_sha}:a.txt")]), "from alpha");
  assert_eq!(repo.git(&["show", &format!("{candidate_sha}:b.txt")]), "from beta");

  // Working tree dirty state is completely untouched
  assert_eq!(std::fs::read_to_string(repo.path().join("base.txt")).unwrap(), "dirty unstaged edit\n");
  assert_eq!(std::fs::read_to_string(repo.path().join("untracked.txt")).unwrap(), "dirty untracked\n");

  // Conflict: returns applied_series, failed_series, conflicts, and does NOT write the target ref
  let conflict_ref = "refs/branch-deck/queue-candidates/batch-conflict";
  let conflict = materialize_series(
    git,
    path,
    &base,
    conflict_ref,
    &[
      MaterializeSeriesInput {
        label: "alpha".to_string(),
        commits: vec![a1.clone()],
      },
      MaterializeSeriesInput {
        label: "gamma".to_string(),
        commits: vec![c1.clone()],
      },
    ],
    false,
  )
  .unwrap();
  assert_eq!(
    conflict,
    MaterializeOutcome::Conflict {
      base_sha: base.clone(),
      candidate_ref: conflict_ref.to_string(),
      applied_series: vec!["alpha".to_string()],
      failed_series: "gamma".to_string(),
      conflicts: vec!["a.txt".to_string()],
    }
  );
  assert!(!ref_exists(git, path, conflict_ref));

  // Conflict targeting an existing candidate ref leaves it at its previous SHA
  let conflict_existing = materialize_series(
    git,
    path,
    &base,
    cand_ref,
    &[
      MaterializeSeriesInput {
        label: "alpha".to_string(),
        commits: vec![a1],
      },
      MaterializeSeriesInput {
        label: "gamma".to_string(),
        commits: vec![c1],
      },
    ],
    false,
  )
  .unwrap();
  assert!(matches!(conflict_existing, MaterializeOutcome::Conflict { .. }));
  assert_eq!(resolve_commit(git, path, cand_ref).unwrap().as_deref(), Some(candidate_sha.as_str()));

  // Drop ref is idempotent and refuses refs outside QUEUE_CANDIDATE_REFS
  let dropped1 = drop_materialized_ref(git, path, cand_ref).unwrap();
  assert!(dropped1.deleted);
  assert_eq!(dropped1.previous_sha.as_deref(), Some(candidate_sha.as_str()));
  assert!(!ref_exists(git, path, cand_ref));

  let dropped2 = drop_materialized_ref(git, path, cand_ref).unwrap();
  assert!(!dropped2.deleted);
  assert_eq!(dropped2.previous_sha, None);

  let bad_drop = drop_materialized_ref(git, path, "refs/heads/master").unwrap_err();
  assert!(matches!(bad_drop.downcast_ref::<SeriesError>(), Some(SeriesError::InvalidCandidateRef(_))));
  assert!(ref_exists(git, path, "refs/heads/master"));
}

#[test]
fn drop_materialized_ref_matches_exact_refname_when_nested_refs_exist() {
  let repo = TestRepo::new();
  let git = repo.git_executor();
  let path = repo.path_str();
  let base = repo.create_commit("base", "base.txt", "base\n");
  let a1 = repo.create_commit("add a", "a.txt", "a\n");
  repo.git(&["checkout", "--detach", &base]);
  let b1 = repo.create_commit("add b", "b.txt", "b\n");

  let ref_a = "refs/branch-deck/queue-candidates/batch/a";
  let ref_b = "refs/branch-deck/queue-candidates/batch/b";
  let parent_prefix = "refs/branch-deck/queue-candidates/batch";

  let sha_a = match materialize_series(
    git,
    path,
    &base,
    ref_a,
    &[MaterializeSeriesInput {
      label: "a".to_string(),
      commits: vec![a1],
    }],
    false,
  )
  .unwrap()
  {
    MaterializeOutcome::Ok { candidate_sha, .. } => candidate_sha,
    MaterializeOutcome::Conflict { .. } => panic!("expected clean materialization for ref_a"),
  };
  let sha_b = match materialize_series(
    git,
    path,
    &base,
    ref_b,
    &[MaterializeSeriesInput {
      label: "b".to_string(),
      commits: vec![b1],
    }],
    false,
  )
  .unwrap()
  {
    MaterializeOutcome::Ok { candidate_sha, .. } => candidate_sha,
    MaterializeOutcome::Conflict { .. } => panic!("expected clean materialization for ref_b"),
  };

  // Dropping the parent prefix must not match nested refs or fail RefTransaction
  let dropped_prefix = drop_materialized_ref(git, path, parent_prefix).unwrap();
  assert!(!dropped_prefix.deleted);
  assert_eq!(dropped_prefix.previous_sha, None);
  assert_eq!(resolve_commit(git, path, ref_a).unwrap().as_deref(), Some(sha_a.as_str()));
  assert_eq!(resolve_commit(git, path, ref_b).unwrap().as_deref(), Some(sha_b.as_str()));
}

#[test]
fn materialize_series_pins_base_directly_when_no_commits_to_replay() {
  let repo = TestRepo::new();
  let git = repo.git_executor();
  let path = repo.path_str();
  let base = repo.create_commit("base", "base.txt", "base\n");

  let cand_ref = "refs/branch-deck/queue-candidates/empty-plan";
  let outcome = materialize_series(
    git,
    path,
    &base,
    cand_ref,
    &[MaterializeSeriesInput {
      label: "already-landed".to_string(),
      commits: Vec::new(),
    }],
    false,
  )
  .unwrap();

  assert_eq!(
    outcome,
    MaterializeOutcome::Ok {
      base_sha: base.clone(),
      candidate_sha: base.clone(),
      candidate_ref: cand_ref.to_string(),
      applied_series: vec!["already-landed".to_string()],
    }
  );
  assert_eq!(resolve_commit(git, path, cand_ref).unwrap().as_deref(), Some(base.as_str()));
}

/// Only the active ref of a series names it, in full or as git completes it: no branch of the same name, no history or
/// archive ref, no revision that starts at the ref
#[test]
fn only_the_active_ref_of_a_series_names_it() {
  for rev in ["refs/branch-deck/series/fix-1", "branch-deck/series/fix-1"] {
    assert_eq!(series_of_ref(rev), Some("fix-1"), "{rev}");
  }
  assert_eq!(series_of_ref("refs/branch-deck/series/team/fix-1"), Some("team/fix-1"));
  for rev in [
    "fix-1",
    "origin/main",
    "refs/heads/branch-deck/series/fix-1",
    "refs/branch-deck/series/",
    "refs/branch-deck/series/fix-1~1",
    "refs/branch-deck/series/fix-1^{commit}",
    "refs/branch-deck/series-history/fix-1/1",
    "refs/branch-deck/archive/2027-01/fix-1",
  ] {
    assert_eq!(series_of_ref(rev), None, "{rev}");
  }
}
