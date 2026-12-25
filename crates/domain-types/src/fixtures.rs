//! Builders of the types for the tests of other crates, behind the feature `fixtures` that only their dev-dependencies
//! enable, and for the tests of this crate

use crate::patronus::{PatronusPushMode, PatronusRobot, PatronusRobotStatus};
use crate::pull_request::{PullRequest, PullRequestState};
use crate::range_reading::{FileRole, RoleReading};
use crate::review_request::ReviewRequest;

/// A Safe Push of the virtual branch `branch_name` (`None`: of a temporary ref, matched by its revision) at the revision
/// `tip`, started at `start_time` (Unix seconds)
pub fn robot(id: &str, branch_name: Option<&str>, status: PatronusRobotStatus, start_time: u32) -> PatronusRobot {
  PatronusRobot {
    id: id.to_string(),
    name: "IJPL-1 fix".to_string(),
    status,
    push_mode: PatronusPushMode::RebaseAutosquash,
    branch_name: branch_name.map(str::to_string),
    stack_root: None,
    source_revision: Some("tip".to_string()),
    target_branch: "master".to_string(),
    start_time,
    finish_time: None,
    cancellation_reason: None,
    url: format!("https://patronus/robot/{id}"),
    pull_request: None,
    profile: None,
    started_by: None,
  }
}

/// A Safe Push of the whole stack of `root`, started on its stack branch at `revision`
pub fn stack_robot(id: &str, root: &str, status: PatronusRobotStatus, revision: &str) -> PatronusRobot {
  PatronusRobot {
    stack_root: Some(root.to_string()),
    source_revision: Some(revision.to_string()),
    ..robot(id, None, status, 1)
  }
}

/// The open pull request `number` of the virtual branch `branch` under the prefix `user`, into `master`, on the commit
/// `<branch>-tip`, without reviewers
/// The reviewers of `pull_request` by login, each with whether it is asked now
pub fn asked(pull_request: &PullRequest) -> Vec<(&str, bool)> {
  pull_request.reviewers.iter().map(|reviewer| (reviewer.login.as_str(), reviewer.requested)).collect()
}

pub fn pull_request(branch: &str, number: u32) -> PullRequest {
  PullRequest {
    number,
    title: format!("Pull request of {branch}"),
    title_lead: None,
    url: format!("https://github.com/acme/monorepo/pull/{number}"),
    state: PullRequestState::Open,
    is_draft: false,
    review_decision: None,
    head_ref_name: format!("user/virtual/{branch}"),
    base_ref_name: "master".to_string(),
    head_ref_oid: format!("{branch}-tip"),
    checks: None,
    updated_at: 1_704_139_200,
    closed_at: None,
    reviewers: Vec::new(),
    author: Some("user".to_string()),
    merge_state: None,
    auto_merge: None,
    stack: None,
    armed: None,
    approved_at: None,
    bot_verdict: None,
  }
}

/// The request of `number` (alice's, asked by bob) to the user, made at `requested_at` and waiting since then (Unix
/// seconds)
pub fn review_request(number: u32, requested_at: u32) -> ReviewRequest {
  ReviewRequest {
    number,
    title: format!("Change {number}"),
    title_lead: None,
    url: format!("https://github.com/acme/monorepo/pull/{number}"),
    state: PullRequestState::Open,
    closed_at: None,
    body: String::new(),
    author: Some("alice".to_string()),
    requested_by: Some("bob".to_string()),
    created_at: requested_at,
    updated_at: requested_at,
    requested_at,
    waiting_since: requested_at,
    back_to_you: None,
    additions: 1,
    deletions: 0,
    changed_files: 1,
    checks_state: None,
    review_decision: None,
    re_requested: false,
    reviewed_commit: None,
    reviewed_state: None,
    reviewers: Vec::new(),
    head_ref_name: format!("alice/change-{number}"),
    head_ref_oid: String::new(),
    base_ref_name: "master".to_string(),
    base_ref_oid: String::new(),
    is_cross_repository: false,
    base_is_default: true,
    labels: Vec::new(),
    shown: false,
  }
}

/// The robot `robot_id` of the branch `branch`, as a fact of the view names it
pub fn robot_of(branch: &str, robot_id: &str) -> crate::repository_view::RobotOf {
  crate::repository_view::RobotOf {
    branch: branch.to_string(),
    robot_id: robot_id.to_string(),
    whole_stack: false,
  }
}

/// The robot `robot_id` of the whole stack of `root`, as a fact of the view names it
pub fn whole_stack_robot_of(root: &str, robot_id: &str) -> crate::repository_view::RobotOf {
  crate::repository_view::RobotOf {
    whole_stack: true,
    ..robot_of(root, robot_id)
  }
}

/// What holds the stack branch of `root` while its own robot `robot_id` runs on it as a Safe Push (`Reason::StackHeld`)
pub fn stack_held(root: &str, robot_id: &str) -> crate::reason::Reason {
  crate::reason::Reason::StackHeld {
    root: root.to_string(),
    robot_id: robot_id.to_string(),
    mode: PatronusPushMode::RebaseAutosquash,
  }
}

/// What holds the stack branch of `root` once its own robot `robot_id` landed every branch of it into master
/// (`Reason::StackLanded`)
pub fn stack_landed_by_own(root: &str, robot_id: &str) -> crate::reason::Reason {
  crate::reason::Reason::StackLanded {
    root: root.to_string(),
    by: vec![whole_stack_robot_of(root, robot_id)],
    own: true,
    target: "master".to_string(),
  }
}

/// A Patronus view of the whole stack of `root`: its robot `robot_id`, what it landed of each branch of `landed` (the
/// original ids it landed, none after them), and `hold`, what the view decided holds the stack branch
pub fn whole_stack_view(root: &str, robot_id: &str, landed: &[(&str, Vec<String>)], hold: Option<crate::reason::Reason>) -> crate::repository_view::PatronusView {
  use crate::repository_view::{BranchPatronus, LandedByView, PatronusView, StackLanding, StackPatronus};
  let landed_of = |(name, commits): &(&str, Vec<String>)| {
    let facts = BranchPatronus {
      landed_by: Some(LandedByView {
        by: whole_stack_robot_of(root, robot_id),
        own: false,
        landed: commits.clone(),
        after: Vec::new(),
      }),
      ..BranchPatronus::default()
    };
    ((*name).to_string(), facts)
  };
  let stack = StackPatronus {
    robot_id: Some(robot_id.to_string()),
    landing: StackLanding { hold, ..StackLanding::default() },
    ..StackPatronus::default()
  };
  PatronusView {
    branches: landed.iter().map(landed_of).collect(),
    stacks: std::iter::once((root.to_string(), stack)).collect(),
    ..PatronusView::default()
  }
}

/// A Patronus view with every field only Rust reads (`#[serde(skip)]`) beside fields the wire sends: auth landed whole
/// by its own merged robot `r1`, its push held as landed and `r0` the robot a start replaces; the whole stack of auth
/// held by its robot `whole`, ui left of it; what `r1` landed
pub fn view_of_every_field() -> crate::repository_view::PatronusView {
  use crate::repository_view::{BranchLanding, BranchPatronus, HoldKind, HoldView, LandedByView, PatronusView, RobotLandedBranch, StackLanding, StackPatronus, WholeStackRest};
  let branch = BranchPatronus {
    robot_id: Some("r1".to_string()),
    landed_by: Some(LandedByView {
      by: robot_of("auth", "r1"),
      own: true,
      landed: vec!["a1".to_string()],
      after: Vec::new(),
    }),
    landing: BranchLanding {
      hold: Some(HoldView {
        kind: HoldKind::Landed,
        by: robot_of("auth", "r1"),
        carried: None,
        started_by: None,
      }),
      replaces: Some("r0".to_string()),
      ..BranchLanding::default()
    },
    ..BranchPatronus::default()
  };
  let stack = StackPatronus {
    robot_id: Some("whole".to_string()),
    landing: StackLanding {
      hold: Some(stack_held("auth", "whole")),
      rest: WholeStackRest {
        members: vec!["ui".to_string()],
        commit_count: 1,
        landed: vec!["auth".to_string()],
        by: vec![whole_stack_robot_of("auth", "whole")],
        by_own_robot: false,
      },
      ..StackLanding::default()
    },
    ..StackPatronus::default()
  };
  let landed = RobotLandedBranch {
    branch: "auth".to_string(),
    own: true,
    after: Vec::new(),
  };
  PatronusView {
    branches: std::iter::once(("auth".to_string(), branch)).collect(),
    stacks: std::iter::once(("auth".to_string(), stack)).collect(),
    landed_by_robot: std::iter::once(("r1".to_string(), vec![landed])).collect(),
    ..PatronusView::default()
  }
}

/// The commits `commits` of a branch a running robot's commit has, none of them amended since
pub fn carried(commits: &[&str]) -> crate::repository_view::Carried {
  crate::repository_view::Carried {
    commits: commits.iter().map(|id| (*id).to_string()).collect(),
    amended: Vec::new(),
  }
}

/// The commit `id` of `branch` with `subject`, as a refusal of the landing gate names it
pub fn stack_commit(id: &str, subject: &str, branch: &str) -> crate::landing::StackCommit {
  crate::landing::StackCommit {
    id: id.to_string(),
    subject: subject.to_string(),
    branch: branch.to_string(),
  }
}

/// The readiness of a change whose group `group` hasn't approved, `needed` more approvals counting
pub fn missing_approvals(group: &str, needed: Option<u32>) -> crate::patronus::ReviewReadiness {
  crate::patronus::ReviewReadiness::Missing {
    groups: vec![crate::patronus::MissingReviewGroup {
      name: group.to_owned(),
      needed,
      approved_by: Vec::new(),
      requested: Vec::new(),
      suggested: Vec::new(),
      changes_requested_by: Vec::new(),
    }],
    not_counted: Vec::new(),
    reason: crate::patronus::MissingApprovalsReason::ApprovalsMissing,
  }
}

/// An available member of a reviewer group, not suggested, `login` its Space and GitHub login (none: nobody's)
pub fn patronus_member(full_name: &str, login: Option<&str>, state: Option<crate::patronus::ReviewerApprovalState>) -> crate::patronus::PatronusReviewer {
  crate::patronus::PatronusReviewer {
    full_name: full_name.to_string(),
    username: login.map(str::to_string),
    github_login: login.map(str::to_string),
    available: true,
    suggested: false,
    approval_state: state,
  }
}

/// A reviewer group of one path as Patronus sends it; `approved` its evaluation of the pull request, one approval
/// required (none: not evaluated)
pub fn reviewer_group(name: &str, path: &str, approved: Option<bool>, reviewers: Vec<crate::patronus::PatronusReviewer>) -> crate::patronus::PatronusReviewerGroup {
  crate::patronus::PatronusReviewerGroup {
    name: name.to_string(),
    reviewers,
    paths: vec![path.to_string()],
    branch_wide: false,
    required_approvals: approved.map(|_| 1),
    collected_approvals: approved.map(u32::from),
    approved,
    self_approval_allowed: approved.map(|_| false),
  }
}

/// The remote status of `branch` pushed as it is: on the remote at "remote", nothing to push
pub fn remote_status(branch: &str) -> crate::RemoteStatusUpdate {
  crate::RemoteStatusUpdate {
    branch_name: branch.to_string(),
    remote_exists: true,
    remote_tip: Some("remote".to_string()),
    unpushed_commits: Vec::new(),
    commits_behind: 0,
    others_behind: 0,
    dropped_commits: Vec::new(),
    commits_amended: 0,
    commits_restacked: 0,
    commits_landed: 0,
    landed_commits: Vec::new(),
    moved_commits: Vec::new(),
    commits_reworded: 0,
    ancestor_commits_ahead: 0,
    my_unpushed_count: 0,
    fast_forward: true,
    older_base: false,
    last_push_time: 0,
    action: crate::PushAction::UpToDate,
  }
}

/// The counts of a remote status a case sets (`remote_status_with`); the rest is a pushed branch the remote has as it is
#[derive(Clone, Copy, Debug, Default)]
pub struct RemoteCounts {
  /// No remote branch
  pub absent: bool,
  /// Commits of the branch the remote lacks
  pub ahead: usize,
  /// Remote commits the branch lacks, someone's (Ann's)
  pub behind: u32,
  pub amended: u32,
  pub restacked: u32,
  pub landed: u32,
  /// Commits of the user that `signing` has now
  pub moved: u32,
  pub reworded: u32,
  pub ancestors_ahead: u32,
  /// The branch was rebased: no fast-forward of its remote
  pub rebased: bool,
  /// The oldest commits of the remote branch and of the branch have different parents, the branch's the baseline tip:
  /// the walk's answer `RemoteStatusUpdate::older_base_of` takes
  pub other_base: bool,
}

/// The remote status of `auth` with `counts`, its action the one they give (`RemoteStatusUpdate::push_action`)
pub fn remote_status_with(counts: RemoteCounts) -> crate::RemoteStatusUpdate {
  let mut status = crate::RemoteStatusUpdate {
    branch_name: "auth".to_string(),
    remote_exists: !counts.absent,
    remote_tip: (!counts.absent).then(|| "remote-tip".to_string()),
    unpushed_commits: (0..counts.ahead).map(|index| format!("commit-{index}")).collect(),
    commits_behind: counts.behind,
    others_behind: 0,
    dropped_commits: (0..counts.behind)
      .map(|index| crate::DroppedCommit {
        id: format!("dropped-{index}"),
        subject: "Fix".to_string(),
        author: "Ann".to_string(),
        author_email: "ann@example.com".to_string(),
        author_time: 0,
      })
      .collect(),
    commits_amended: counts.amended,
    commits_restacked: counts.restacked,
    commits_landed: counts.landed,
    landed_commits: Vec::new(),
    moved_commits: (0..counts.moved)
      .map(|index| crate::MovedRemoteCommit {
        commit: crate::DroppedCommit {
          id: format!("moved-{index}"),
          subject: "Sign".to_string(),
          author: "Jane".to_string(),
          author_email: "jane@example.com".to_string(),
          author_time: 0,
        },
        home: crate::CommitHome {
          branch: "signing".to_string(),
          unapplied: false,
        },
      })
      .collect(),
    commits_reworded: counts.reworded,
    ancestor_commits_ahead: counts.ancestors_ahead,
    my_unpushed_count: 0,
    fast_forward: !counts.rebased && counts.behind == 0,
    older_base: false,
    last_push_time: 0,
    action: crate::PushAction::UpToDate,
  };
  status.action = status.push_action();
  status.older_base = status.older_base_of(counts.other_base);
  status
}

/// The push of the branch `branch` alone, as the remote status showed no remote branch
pub fn push_intent(branch: &str) -> crate::operation::Intent {
  crate::operation::Intent::Push(crate::operation::Push {
    subject: crate::landing::Subject::branch(branch),
    scope: crate::operation::PushScope::Alone,
    expect_remote: None,
    force: false,
    restart_running: false,
    rebased: false,
  })
}

/// A start of a robot of `mode` on the branch `branch`, with the default profile and nothing allowed
pub fn land(branch: &str, mode: PatronusPushMode) -> crate::landing::Land {
  crate::landing::Land {
    over_remotes: None,
    subject: crate::landing::Subject::branch(branch),
    mode,
    profile: crate::landing::ProfileChoice::Default,
    without_approvals: false,
    create_pull_request: false,
    allow: crate::patronus::LandingAllowances::default(),
    anyway: None,
    request_review: None,
    when_approved: None,
    by_approval: false,
  }
}

/// `land` as the intent of its operation
pub fn land_intent(branch: &str, mode: PatronusPushMode) -> crate::operation::Intent {
  crate::operation::Intent::Land(land(branch, mode))
}

/// The listing of a session of `acme/monorepo` with the pull request #7 of auth changed by `change`
pub fn listed_auth(change: impl FnOnce(&mut PullRequest)) -> crate::session::PullRequestsView {
  let mut auth = pull_request("auth", 7);
  change(&mut auth);
  listed_pull_requests([("auth".to_string(), auth)])
}

/// The listing of a session of `acme/monorepo` with these pull requests of the branches, answered
pub fn listed_pull_requests(pull_requests: impl IntoIterator<Item = (String, PullRequest)>) -> crate::session::PullRequestsView {
  crate::session::PullRequestsView {
    head: crate::session::Fact {
      value: Some(crate::pull_request::PullRequestAvailability::Available {
        owner: "acme".to_string(),
        name: "monorepo".to_string(),
      }),
      state: crate::session::FactState::Fresh,
      seq: 1,
      observed_at: 1,
    },
    pull_requests: pull_requests.into_iter().collect(),
    ..crate::session::PullRequestsView::default()
  }
}

/// The grouping of a sync of `branches` on `origin/master` (`SyncEvent::BranchesGrouped`): no
/// issue group, stack parent, parked branch, stack branch or target; a test sets what it needs of it
pub fn branches_grouped(branches: Vec<crate::GroupedBranchInfo>) -> crate::SyncEvent {
  crate::SyncEvent::BranchesGrouped {
    branches,
    baseline_branch: "origin/master".to_string(),
    issue_groups: std::collections::BTreeMap::new(),
    stack_parents: std::collections::BTreeMap::new(),
    parked: std::collections::BTreeMap::new(),
    needs: std::collections::BTreeMap::new(),
    companions: Vec::new(),
    stack_branches: Vec::new(),
    target_branch: None,
    head: String::new(),
    branch: String::new(),
    store_tips: crate::session::StoreTips::default(),
    landing: Box::default(),
    review_experimental: false,
  }
}

/// The commit `id` of the test user, its subject "Subject of <id>"
pub fn commit(id: &str) -> crate::commit::Commit {
  crate::commit::Commit {
    id: id.to_string(),
    stripped_subject: format!("Subject of {id}"),
    message: format!("Subject of {id}"),
    has_body: false,
    author_name: "Test User".to_string(),
    author_email: "test@example.com".to_string(),
    author_timestamp: 1_704_067_200,
    committer_timestamp: 1_704_067_200,
    author_timezone: String::new(),
    committer_timezone: String::new(),
    subject: format!("Subject of {id}"),
    parent_id: None,
    tree_id: String::new(),
    note: None,
    mapped_commit_id: None,
    mapped_source: None,
    mapped_resolution: None,
    mapped_signed: false,
    changed_time: None,
    subject_parts: crate::commit::SubjectParts::default(),
  }
}

/// The branch `name` grouped by its prefix with `commits` (ids, newest first), placed in no stack
pub fn grouped_branch(name: &str, commits: &[&str]) -> crate::GroupedBranchInfo {
  crate::GroupedBranchInfo {
    name: name.to_string(),
    commits: commits.iter().map(|id| commit(id)).collect(),
    latest_commit_time: 1_704_067_200,
    summary: format!("Summary of {name}"),
    description_title: None,
    all_commits_have_issue_references: false,
    my_email: None,
    origin: crate::BranchOrigin::Prefix,
    issue_key: None,
    stack: None,
  }
}

/// `files` files of `role`, `files_to_read` of them with `to_read` of their `changes` to read, every file proven
pub const fn role_reading(role: FileRole, files: u32, files_to_read: u32, changes: u32, to_read: u32) -> RoleReading {
  RoleReading {
    role,
    files,
    files_to_read,
    changes,
    to_read,
    files_to_read_proven: files_to_read,
    to_read_proven: to_read,
  }
}
