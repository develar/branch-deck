use crate::rebase::{scan_cherry_marks, scan_cherry_marks_in_full, symmetric_range};
use test_utils::git_test_utils::TestRepo;
use test_utils::history::HistoryCommit;

#[test]
fn path_lookup_matches_git_for_unusual_path_bytes() {
  for path in ["regular.txt", "with space.txt", "a\u{1}b.txt", r#""line\nbreak.txt""#, r#""trailing\r""#, "a[glob]*.txt"] {
    let (repo, [base]) = TestRepo::with_commits(&[HistoryCommit::new("Initial", &[("README", "base\n")])]);
    repo.git(&["branch", "feature", &base]);
    repo.git(&["branch", "upstream", &base]);
    let [tip] = repo.commits_on("refs/heads/feature", &[HistoryCommit::new("Feature", &[(path, "new\n")])]);
    let [baseline] = repo.commits_on("refs/heads/upstream", &[HistoryCommit::new("Copy", &[(path, "new\n")])]);
    let git = repo.git_executor();
    let range = symmetric_range(&baseline, &tip, None, None);
    let native = scan_cherry_marks_in_full(git, repo.path_str(), &tip, &range).unwrap();
    assert_eq!(native.right.integrated, 1);
    let actual = scan_cherry_marks(git, repo.path_str(), &baseline, &tip, None, None).unwrap();
    assert_eq!(actual, native, "path: {path:?}");
  }
}
