use crate::autosquash_targets::{FixupTarget, find_folded_target, fixup_targets_by_subject};
use pretty_assertions::assert_eq;

#[test]
fn fixup_targets_by_subject_resolves_markers_prefixes_hashes_and_chains() {
  let commits = [
    ("1111aaaa", "(auth/login) Add login"),
    ("2222bbbb", "(login) fixup! Add login"),
    ("3333cccc", "fixup! (login) Add login"),
    ("4444dddd", "(login) squash! amend! Add"),
    ("5555eeee", "fixup! Add login"),
    ("6666ffff", "(login) fixup! 1111"),
    ("77770000", "fixup! 6666"),
    ("88881111", "(other) fixup! Add login"),
    ("99992222", "(login) fixup! "),
    ("aaaa3333", "Plain commit"),
    ("bbbb4444", "(b) fixup! Plain commit"),
  ];

  assert_eq!(
    fixup_targets_by_subject(&commits),
    vec![
      FixupTarget::Commit,
      FixupTarget::Fixup(0),
      FixupTarget::Fixup(0),
      FixupTarget::Fixup(0),
      FixupTarget::Fixup(0),
      FixupTarget::Fixup(0),
      FixupTarget::Fixup(0),
      FixupTarget::Orphan,
      FixupTarget::Orphan,
      FixupTarget::Commit,
      FixupTarget::Orphan,
    ]
  );
}

#[test]
fn fixup_targets_by_subject_requires_unique_four_digit_hash_prefix() {
  let commits = [
    ("abcd1111", "(b) First"),
    ("abcd2222", "(b) Second"),
    ("12345678", "(b) Third"),
    ("eeee0001", "fixup! abcd"),
    ("eeee0002", "fixup! abcd2"),
    ("eeee0003", "fixup! 123"),
    ("eeee0004", "fixup! 1234"),
    ("eeee0005", "fixup! eeee0001"),
  ];

  assert_eq!(
    fixup_targets_by_subject(&commits),
    vec![
      FixupTarget::Commit,
      FixupTarget::Commit,
      FixupTarget::Commit,
      FixupTarget::Orphan,
      FixupTarget::Fixup(1),
      FixupTarget::Orphan,
      FixupTarget::Fixup(2),
      FixupTarget::Orphan,
    ]
  );
}

#[test]
fn find_folded_target_prefers_newest_matching_priority_and_skips_autosquash_commits() {
  // newest first, as `git log` returns `tip ^base`
  let candidates = [
    ("f1", "(b) fixup! Add login"),
    ("f2", "squash! (b) Add login"),
    ("f3", "(b) amend! Add login"),
    ("prefix_newer", "(b) Add login extended"),
    ("exact_newest", "(b) Add login"),
    ("exact_older", "(b) Add login"),
    ("stacked", "(auth/login) Sign in"),
  ];

  // newest exact match wins over older exact match and newer prefix match; autosquash commits are skipped
  assert_eq!(find_folded_target(&candidates, "(b) Add login"), Some("exact_newest"));
  // stacked prefix matches via `leaf_of`
  assert_eq!(find_folded_target(&candidates, "(login) Sign in"), Some("stacked"));
  // unprefixed wanted matches prefixed commit
  assert_eq!(find_folded_target(&candidates, "Sign in"), Some("stacked"));
  // subject prefix match when no exact/same-rest match exists
  assert_eq!(find_folded_target(&candidates, "(b) Add login ext"), Some("prefix_newer"));
  assert_eq!(find_folded_target(&candidates, "(login) Sign"), Some("stacked"));
  // disagreeing prefix does not match
  assert_eq!(find_folded_target(&candidates, "(other) Sign in"), None);
  // empty wanted or prefix-only wanted does not falsely prefix-match
  assert_eq!(find_folded_target(&candidates, ""), None);
  assert_eq!(find_folded_target(&candidates, "(b)"), None);

  // Tier 1 > Tier 2 > Tier 3
  let tier1_over_tier2 = [("tier3", "(b) Add login extended"), ("tier2", "(auth/b) Add login"), ("tier1", "(b) Add login")];
  assert_eq!(find_folded_target(&tier1_over_tier2, "(b) Add login"), Some("tier1"));
  let tier2_over_tier3 = [("tier3", "(b) Add login extended"), ("tier2", "(auth/b) Add login")];
  assert_eq!(find_folded_target(&tier2_over_tier3, "(b) Add login"), Some("tier2"));
}
