use crate::commit::IssueLead;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

/// A GitHub pull request of a virtual branch, as the search of the user's pull requests reports it
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
  pub number: u32,
  /// Of a shown review without `SHOWN_TITLE_PREFIX`, which its badge says (`domain_policy::shown::listed_title`, where
  /// it is read)
  pub title: String,
  /// `title` split at the issue key it starts with, which a row mutes (`sync_utils::issue_pattern::issue_lead`); set
  /// where the session takes the pull request in (`pull_request_facts`), absent for none
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub title_lead: Option<IssueLead>,
  pub url: String,
  /// Merged also for a pull request Patronus merged: it closes it with the label `merged`
  pub state: PullRequestState,
  pub is_draft: bool,
  /// null when the repository requires no review
  pub review_decision: Option<ReviewDecision>,
  /// The full branch name on the remote, e.g. `user/virtual/feature-auth`
  pub head_ref_name: String,
  /// The branch the pull request merges into, e.g. `master`; an old one may go into a virtual branch
  /// `user/virtual/auth` (a parent's), which a push retargets to the baseline; empty if unknown
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub base_ref_name: String,
  /// The commit the pull request shows; differs from the local branch tip until the branch is pushed
  pub head_ref_oid: String,
  /// null when the head commit has no checks
  pub checks: Option<ChecksSummary>,
  /// Unix seconds
  pub updated_at: u32,
  /// When it was merged or closed, Unix seconds (`closedAt`); `None` of an open one and where the listing didn't say
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub closed_at: Option<u32>,
  /// The latest submitted review of each reviewer, then the requested reviewers without one
  pub reviewers: Vec<Reviewer>,
  /// The login of the author; null for a deleted account
  pub author: Option<String>,
  /// Whether GitHub can merge it now (`mergeStateStatus`); absent when GitHub didn't say. GitHub computes it lazily:
  /// `Unknown` is a wait, never "no"
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub merge_state: Option<MergeStateStatus>,
  /// The method of the auto-merge someone enabled on it (`autoMergeRequest`): GitHub merges it once its checks pass;
  /// absent while none is enabled
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub auto_merge: Option<MergeMethod>,
  /// The stack of GitHub the pull request is a layer of (`stack` and `stackEntry` of GraphQL); absent outside a stack and
  /// where GitHub's schema has no stacks ([Stacks of GitHub](../../../docs/design/github-stacks.md))
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub stack: Option<PullRequestStackEntry>,
  /// Safe Push When Approved: its body holds the mark of an armed start (`domain_policy::armed::arm_mark`), so a new
  /// approval of its head starts the Safe Push (openspec/specs/branch/patronus/spec.md, "Safe Push When Approved");
  /// absent of one without it, and of a pull request of someone else
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub armed: Option<ArmScope>,
  /// When the newest approval of its head by someone other than its author was submitted, Unix seconds: GitHub
  /// dismisses an approval of an older head, a review of another commit counts for nothing; absent without one
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub approved_at: Option<u32>,
  /// A review bot of the repository (a bot that reviews the pull requests of the listing) commented on it after its head
  /// and its newest approval without approving: it asks for a person to read it; absent otherwise
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub bot_verdict: Option<BotVerdict>,
}

/// The comment of a review bot that asks for a person to read a pull request (`PullRequest::bot_verdict`)
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct BotVerdict {
  /// The login of the bot, as GitHub names it
  pub login: String,
  /// The comment on GitHub
  pub url: String,
  /// When it commented, Unix seconds
  pub at: u32,
}

/// Whose approvals start an armed Safe Push (`PullRequest::armed`, `Land::when_approved`)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum ArmScope {
  /// Only while every group whose approval is missing is one the user named (`branchdeck.autoSafePushGroups`): a change
  /// that grows into the files of another team holds it
  Own,
  /// Whoever the approvals are missing of: the user opted in for this pull request (⋯ › Safe Push When Approved)
  Any,
}

impl ArmScope {
  /// The word of the mark in the body of the pull request
  #[must_use]
  pub const fn word(self) -> &'static str {
    match self {
      Self::Own => "own",
      Self::Any => "any",
    }
  }

  /// The scope a word of the mark names; `None` for another word
  #[must_use]
  pub fn of_word(word: &str) -> Option<Self> {
    match word {
      "own" => Some(Self::Own),
      "any" => Some(Self::Any),
      _ => None,
    }
  }

  /// The mark of the scope: the line the reviewers read, then the HTML comment Branch Deck reads
  #[must_use]
  pub fn mark(self) -> String {
    format!("{ARM_LINE}\n{ARM_MARK} scope={} -->", self.word())
  }

  /// The scope the mark of `body` names; `None` without a mark, or of a mark of another word
  #[must_use]
  pub fn of_body(body: &str) -> Option<Self> {
    let start = body.find(ARM_MARK)? + ARM_MARK.len();
    let rest = &body[start..];
    let end = rest.find("-->")?;
    rest[..end]
      .split(';')
      .find_map(|part| part.trim().strip_prefix("scope=").and_then(|word| Self::of_word(word.trim())))
  }
}

/// The start of the mark Safe Push When Approved in the body of a pull request, an HTML comment GitHub doesn't show
pub const ARM_MARK: &str = "<!-- branch-deck: safe-push when approved;";

/// The line of the mark Safe Push When Approved the reviewers read
pub const ARM_LINE: &str = "Branch Deck starts Safe Push once this is approved.";

/// A write that brings a stack of GitHub in line with the chain of its branches
/// (`domain_policy::github_stack::stack_writes`), in the order GitHub requires: the unstacks, the retargets (GitHub refuses
/// the retarget of a member), then the create or the add
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum StackWrite {
  /// Takes the unmerged layers out of the stack `stack`; the merged ones stay, and a stack left empty is dissolved
  Unstack { stack: u32 },
  /// The pull request `number` of `branch` goes into `to` (the head of the layer below, or the target for the bottom)
  Retarget { branch: String, number: u32, from: String, to: String },
  /// A new stack of these pull requests, bottom first
  Create { pull_requests: Vec<u32> },
  /// These pull requests go on top of the stack `stack`, the lowest first
  Add { stack: u32, pull_requests: Vec<u32> },
}

/// A pull request's place in a stack of GitHub: a linear chain of pull requests, each into the branch of the one below,
/// the bottom into `base_ref_name`, judged by the rules of that base and merged with every layer below it
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PullRequestStackEntry {
  /// The stack's number, of the same sequence as the numbers of the pull requests
  pub number: u32,
  /// The branch the bottom layer goes into: the target of a stack that lands into master
  pub base_ref_name: String,
  /// The layers of the stack, merged ones included
  pub size: u32,
  /// 1 for the bottom layer
  pub position: u32,
}

/// A stack of GitHub as its writes answer it (`POST stacks`, `stacks/<n>/add`, `stacks/<n>/unstack`,
/// [Stacks of GitHub](../../../docs/design/github-stacks.md#what-github-answers))
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PullRequestStack {
  /// Of the same sequence as the numbers of the pull requests
  pub number: u32,
  /// The branch the bottom layer goes into (`base.ref`): GitHub takes a bottom into any branch, not only the default
  /// one, so a caller checks it
  pub base_ref_name: String,
  /// False for the stack an unstack left of the merged layers: closed, nothing joins it again
  pub open: bool,
  /// The layers, bottom to top, merged ones included
  pub pull_requests: Vec<u32>,
}

/// An asynchronous merge of a pull request (`PUT pulls/<n>/merge-async`), the only merge GitHub has for a layer of a
/// stack: it merges the layer with every open layer below it, or puts it into the merge queue of the base
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct AsyncMerge {
  /// The id its result is asked by (`GET pulls/<n>/merge-async/<uuid>`), which GitHub keeps 24 hours after its last
  /// change; None of an answer that names none: a pull request merged or enqueued before
  pub uuid: Option<String>,
  pub status: AsyncMergeStatus,
}

/// Where an asynchronous merge is (`status` of GitHub's answer)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "status", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum AsyncMergeStatus {
  /// GitHub merges it in the background; a push of the head before it runs cancels it
  Pending,
  /// Merged into the base: `sha` is the commit GitHub made
  Merged { sha: String },
  /// In the merge queue of the base. Final: the result stays `Enqueued` after the queue merges it, so the merge itself
  /// shows on the pull request
  Enqueued,
  /// GitHub's words of why it did not merge
  Failed { message: String },
}

/// Whether GitHub can merge a pull request now (GitHub's `MergeStateStatus`)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum MergeStateStatus {
  /// Mergeable, its checks pass
  Clean,
  /// Mergeable, checks that are not required fail or run
  Unstable,
  /// Something the rules of the base require is missing: approvals, required checks that fail or run
  Blocked,
  /// The base requires the head to be up to date with it, and it is not
  Behind,
  /// A merge would conflict
  Dirty,
  /// A draft
  Draft,
  /// Mergeable, its checks pass, and the server runs pre-receive hooks
  HasHooks,
  /// GitHub has not computed it yet: asked again, it answers
  Unknown,
}

impl MergeStateStatus {
  /// The value GitHub's GraphQL names (`CLEAN`, `UNSTABLE`, …); `None` for another
  #[must_use]
  pub fn parse(value: &str) -> Option<Self> {
    match value {
      "CLEAN" => Some(Self::Clean),
      "UNSTABLE" => Some(Self::Unstable),
      "BLOCKED" => Some(Self::Blocked),
      "BEHIND" => Some(Self::Behind),
      "DIRTY" => Some(Self::Dirty),
      "DRAFT" => Some(Self::Draft),
      "HAS_HOOKS" => Some(Self::HasHooks),
      "UNKNOWN" => Some(Self::Unknown),
      _ => None,
    }
  }
}

/// How GitHub merges a pull request (GitHub's `PullRequestMergeMethod`)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum MergeMethod {
  /// Its commits rebased onto the base: author, time and message stay, so the update pairs them with the originals
  Rebase,
  /// A merge commit: its commits stay as they are
  Merge,
  /// One commit of all of them: nothing pairs it with the originals
  Squash,
}

impl MergeMethod {
  /// The value GitHub's GraphQL names (`REBASE`, `MERGE`, `SQUASH`); `None` for another
  #[must_use]
  pub fn parse(value: &str) -> Option<Self> {
    match value {
      "REBASE" => Some(Self::Rebase),
      "MERGE" => Some(Self::Merge),
      "SQUASH" => Some(Self::Squash),
      _ => None,
    }
  }

  /// The value of GitHub's GraphQL
  #[must_use]
  pub const fn graphql(self) -> &'static str {
    match self {
      Self::Rebase => "REBASE",
      Self::Merge => "MERGE",
      Self::Squash => "SQUASH",
    }
  }

  /// The value of GitHub's REST API (`merge_method`)
  #[must_use]
  pub const fn rest(self) -> &'static str {
    match self {
      Self::Rebase => "rebase",
      Self::Merge => "merge",
      Self::Squash => "squash",
    }
  }
}

/// The merge methods a GitHub repository allows, and whether it allows auto-merge (`mergeCommitAllowed`,
/// `squashMergeAllowed`, `rebaseMergeAllowed`, `autoMergeAllowed` of the listing)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
#[expect(clippy::struct_excessive_bools, reason = "independent settings of a repository, each one GitHub tells")]
pub struct MergeMethods {
  pub rebase: bool,
  pub merge: bool,
  pub squash: bool,
  pub auto_merge: bool,
}

impl MergeMethods {
  /// The method a merge of Branch Deck asks for: rebase, else a merge commit, else squash, among the allowed ones;
  /// `None` when GitHub allows none
  #[must_use]
  pub const fn preferred(self) -> Option<MergeMethod> {
    if self.rebase {
      Some(MergeMethod::Rebase)
    } else if self.merge {
      Some(MergeMethod::Merge)
    } else if self.squash {
      Some(MergeMethod::Squash)
    } else {
      None
    }
  }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum PullRequestState {
  #[default]
  Open,
  Closed,
  Merged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum ReviewDecision {
  Approved,
  ChangesRequested,
  ReviewRequired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum ChecksState {
  Passing,
  Failing,
  Pending,
}

/// The checks of the head commit, summarized
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ChecksSummary {
  /// Failing if any check failed, else pending if any is still running, else passing
  pub state: ChecksState,
  pub passed: u32,
  pub failed: u32,
  pub pending: u32,
  /// The names of the failed checks, at most a few
  pub failed_names: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Reviewer {
  /// The user login, or the team slug
  pub login: String,
  /// The latest submitted review; `Requested` for a requested reviewer without one
  pub state: ReviewerState,
  /// An open review request: never reviewed, or asked again after the review of `state`
  pub requested: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum ReviewerState {
  Approved,
  ChangesRequested,
  Commented,
  /// Asked to review, no review submitted yet
  Requested,
}

/// Where the GitHub token came from, in the order they are tried (`github::token`)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum TokenSource {
  /// `GH_TOKEN`, else `GITHUB_TOKEN`
  Environment,
  /// `gh auth token`
  Gh,
  /// The app's own sign-in (OAuth device flow)
  BranchDeck,
  /// The credential git stores for github.com (`git credential fill`)
  GitCredential,
}

impl TokenSource {
  /// For a message: "GitHub rejected the token from gh"
  pub const fn label(self) -> &'static str {
    match self {
      Self::Environment => "GH_TOKEN",
      Self::Gh => "gh",
      Self::BranchDeck => "the Branch Deck sign-in",
      Self::GitCredential => "the git credentials",
    }
  }
}

/// The GitHub sign-in as Settings shows it
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct GitHubAuthStatus {
  /// The build has the client id of the Branch Deck OAuth app: the app can sign in itself
  pub sign_in_available: bool,
  /// The login of the app's own sign-in, if any
  pub signed_in_as: Option<String>,
  /// The source of the token the app takes first (`GH_TOKEN`, `gh`, its own sign-in); None when only git's
  /// credentials (per repository) or nothing is left
  pub token_source: Option<TokenSource>,
  /// The GitHub page of the Branch Deck OAuth app: the organizations it may see, and revoking it
  pub manage_url: Option<String>,
}

/// A code to enter on GitHub, for the app's own sign-in
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct GitHubDeviceCode {
  /// e.g. `WDJB-MJHT`
  pub user_code: String,
  /// `https://github.com/login/device`
  pub verification_uri: String,
  /// Seconds the code is valid
  pub expires_in: u32,
}

/// Whether pull requests can be listed for the repository
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "status", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PullRequestAvailability {
  /// The GitHub repository of the branches: `branchdeck.githubRepository`, else the one `origin` pushes to, else the
  /// mirror of the committed Space settings (`.space/repository-settings.json`)
  Available { owner: String, name: String },
  /// No GitHub token: not signed in, `gh` not logged in, no `GH_TOKEN`, no git credentials for github.com
  SignedOut,
  /// GitHub rejected every token found (401); `source` gave the last one
  NotAuthenticated { source: TokenSource },
  /// The branches are not on GitHub: `origin` is not on github.com, the Space settings name no GitHub mirror, and
  /// `branchdeck.githubRepository` is not set
  NotGitHub,
  /// GitHub refused the request for its rate limit: ask again after `retry_at` (Unix seconds)
  RateLimited { retry_at: u32 },
  /// The organization enforces SAML SSO and no token is authorized for it; `url` authorizes the token
  SsoRequired { url: Option<String> },
  /// No token can see the repository (a fine-grained token of other repositories, the OAuth app access restrictions of
  /// the organization); `source` gave the last one, `message` is GitHub's
  NoAccess { source: TokenSource, message: String },
  /// The request failed, e.g. offline or timed out
  Error { message: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PullRequestsResult {
  pub availability: PullRequestAvailability,
  /// What the token may do in the repository (`viewerPermission` of the same query); `None` unless available, and when
  /// GitHub named none or one this version doesn't know
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub viewer_permission: Option<ViewerPermission>,
  /// The merge methods the repository allows (the same query); `None` unless available
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub merge_methods: Option<MergeMethods>,
  /// By virtual branch name (without the `{prefix}/virtual/` namespace); empty unless available
  pub pull_requests: BTreeMap<String, PullRequest>,
  /// The pull requests of the stack branches (`{prefix}/stack/<root>`, the whole stack), by the root of the stack; the
  /// same preference of one per branch. Never in `pull_requests`: a stack branch is no row
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub stack_pull_requests: BTreeMap<String, PullRequest>,
  /// Whether GitHub's schema answered the stack of each pull request: the repository can have stacks of GitHub; false
  /// unless available, and where GitHub refused the fields
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub github_stacks: bool,
  /// The open shown reviews of the user (`{prefix}/review/<branch>/head` into `{prefix}/review/<branch>/base`), by the
  /// virtual branch they review; empty unless available
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub shown_reviews: BTreeMap<String, ShownReview>,
  /// The shown reviews of the user closed in the last days (`is:closed`, by GitHub or anyone), each with what the remote
  /// still has of its branches, of a listing that asked them (the session asks them at its open and about once an hour,
  /// `domain_policy::refresh::closed_shown_due`); `None` of one that didn't
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub closed_shown_reviews: Option<Vec<ClosedShownReview>>,
  /// Every merged pull request of the listing with the commit GitHub merged it as (`mergeCommit`), beside the one pull
  /// request of each branch: what an update pairs the squash of a pull request by (`MergedPullRequests`); empty unless
  /// available. A name of its own, as a fixture of the E2E server flattens the result
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub merged_pull_requests: Vec<MergedPullRequest>,
}

/// A pull request GitHub merged, with the commit it merged it as (`mergeCommit`): the squash of a squash merge, the merge
/// commit of a merge, the last rebased commit of a rebase merge. Patronus closes its pull requests without one
/// (openspec/specs/repository/landed-commits/spec.md, "A merged pull request is a candidate of the commits it pushed")
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct MergedPullRequest {
  pub number: u32,
  /// The full name of its head branch on the remote, e.g. `user/virtual/feature-auth`
  pub head_ref_name: String,
  /// The commit its head was at when it merged: the commits it pushed are those of this commit that the baseline lacks
  pub head_ref_oid: String,
  /// The commit GitHub merged it as
  pub merge_commit: String,
  /// The author email of `merge_commit`; `None` when GitHub named none
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub merge_author_email: Option<String>,
  /// Unix seconds
  pub merged_at: u32,
}

/// The merged pull requests a caller knows, as one answer: the list and a hash of its content, which tells two answers
/// apart without comparing them (a check that paired with one is checked again with another, `git_ops::update_branch`)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownMergedPullRequests {
  pub merged: Arc<[MergedPullRequest]>,
  pub revision: u64,
}

impl KnownMergedPullRequests {
  /// `merged` with the hash of its content as its revision
  #[must_use]
  pub fn new(merged: impl Into<Arc<[MergedPullRequest]>>) -> Self {
    let merged = merged.into();
    let mut hasher = DefaultHasher::new();
    merged.hash(&mut hasher);
    Self {
      merged,
      revision: hasher.finish(),
    }
  }
}

/// Where an update asks for the merged pull requests (`MergedPullRequest`) of the commits it pairs, only after its
/// replay conflicted with local commits that nothing else paired: the app the listing of its session, `brd update` one
/// search of GitHub. No IO of its own in the check: the answer comes from the caller
pub trait MergedPullRequests: Send + Sync {
  /// The merged pull requests that may hold a commit authored at or after `since` (Unix seconds); `None` when none can be
  /// told (signed out, offline, a failure): the update pairs as it does without them
  fn merged_since(&self, since: u32) -> Option<KnownMergedPullRequests>;
}

/// By its name only: a log of the options of an update never lists every pull request
impl std::fmt::Debug for dyn MergedPullRequests + '_ {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.write_str("MergedPullRequests")
  }
}

impl MergedPullRequests for KnownMergedPullRequests {
  fn merged_since(&self, _since: u32) -> Option<KnownMergedPullRequests> {
    Some(self.clone())
  }
}

/// A shown review of the user closed (on GitHub, by anyone), as the listing names it: whose branches the remote still
/// has at the tips of its pull request are deleted (`domain_policy::shown::closed_elsewhere`,
/// `Intent::DeleteClosedShownReview`)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ClosedShownReview {
  /// The virtual branch it reviewed
  pub branch: String,
  pub number: u32,
  pub url: String,
  /// The tips of its head and its base as the pull request ended (`headRefOid`, `baseRefOid`)
  pub head_ref_oid: String,
  pub base_ref_oid: String,
  /// Unix seconds
  pub closed_at: u32,
  /// The tips the remote has of its head and its base branch now (`headRef`, `baseRef`); `None` for a branch it lacks
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub head_tip: Option<String>,
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub base_tip: Option<String>,
}

impl PullRequestsResult {
  pub const fn unavailable(availability: PullRequestAvailability) -> Self {
    Self {
      availability,
      viewer_permission: None,
      merge_methods: None,
      pull_requests: BTreeMap::new(),
      stack_pull_requests: BTreeMap::new(),
      github_stacks: false,
      shown_reviews: BTreeMap::new(),
      closed_shown_reviews: None,
      merged_pull_requests: Vec::new(),
    }
  }
}

/// A shown review (ship/show/ask, docs/design/landing.md, "Show: a review after landing"): a pull request of the user
/// whose head is `{prefix}/review/<branch>/head` and whose base is `{prefix}/review/<branch>/base`, the fork point of what
/// a Safe Push landed, never master, so it can never land. A draft while the robot runs, ready for review with its
/// reviewers asked once the robot merged, closed once every reviewer it asked approved
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ShownReview {
  pub pull_request: PullRequest,
  /// The reviewers Branch Deck asks once the branch landed, as the record in the body of the pull request names them
  /// (`SHOWN_REVIEWERS_MARKER`): only they decide when it closes, never a bot or someone not asked
  pub reviewers: Vec<String>,
  /// The source revisions of the Safe Pushes of the branch after its first whose commits the review took (a fix added on
  /// its head) or told it could not take (a comment), as the record in its body names them (`SHOWN_LANDED_MARKER`):
  /// the extend of a later one is due (`domain_policy::shown::pending_fixes`)
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub landed: Vec<String>,
  /// What it waits for (`domain_policy::shown::review_state`, then `state_now` with the robots of the branch)
  pub state: ShownState,
  /// When its pull request was opened, Unix seconds (`createdAt`; 0 where the listing didn't say): only what landed the
  /// branch since opens it (`domain_policy::shown::landed_head`), never an older robot or pull request of the same name
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub created_at: u32,
  /// The remote lacks its base branch (`baseRef` null): a review reopened after a close deleted its branches, of which
  /// GitHub restores only the head; its open pushes the base again (`operations::shown::open_plan`)
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub base_missing: bool,
  /// Its title on GitHub lacks `SHOWN_TITLE_PREFIX` (one opened before Branch Deck titled them so): the next record of
  /// its body (its open, its extend) writes the prefix too (`operations::shown::open_plan`)
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub prefix_missing: bool,
}

/// What starts the title of every shown review on GitHub, so that a reviewer tells it from a pull request into master
/// in any list of GitHub (`domain_policy::shown::shown_title`); a label would need write access to create it. The page
/// shows the title without it, beside the badge (`domain_policy::shown::listed_title`)
pub const SHOWN_TITLE_PREFIX: &str = "[post-merge review]";

/// The line of the body of a shown review that records whom it asks, an HTML comment GitHub doesn't show and that
/// mentions nobody: `<!-- branch-deck show reviewers: alice bob -->`
pub const SHOWN_REVIEWERS_MARKER: &str = "<!-- branch-deck show reviewers:";

/// The line of the body of a shown review that records the fixes it took, by the source revisions of their Safe Pushes:
/// `<!-- branch-deck show landed: 1a2b… 3c4d… -->`
pub const SHOWN_LANDED_MARKER: &str = "<!-- branch-deck show landed:";

/// What a shown review waits for (`domain_policy::shown::review_state`)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ShownState {
  /// A draft: nothing landed the branch since it opened, nobody is asked; `landing` while a Safe Push of the branch runs
  /// (else it marks the branch for a review after landing ahead of time, `Intent::MarkShownReview`)
  Draft { landing: bool },
  /// Ready for review: `waiting` the reviewers it asked who have not approved yet (none: nobody asked yet)
  InReview { waiting: Vec<String> },
  /// `by`, reviewers it asked, requested changes: a fix lands as a new Safe Push of the branch
  ChangesRequested { by: Vec<String> },
  /// Every reviewer it asked approved (`by`): it closes
  Approved { by: Vec<String> },
  /// A fix of the branch lands: the Safe Push `robot` runs, or merged and the review has not taken its commits yet. It
  /// waits for no one's move: the review takes the fix on its head and asks its reviewers again
  /// (`Intent::ExtendShownReview`)
  Extending { robot: String },
}

/// What the user of the token may do in a GitHub repository (GitHub's `RepositoryPermission`, `viewerPermission`),
/// weakest first: a push into a branch needs `Write`, and only `Maintain` and `Admin` may bypass the rules of a branch
/// where a ruleset lets them (the API of the rules doesn't tell whether it does)
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum ViewerPermission {
  Read,
  Triage,
  Write,
  Maintain,
  Admin,
}

impl ViewerPermission {
  /// The value GitHub's GraphQL names (`ADMIN`, `MAINTAIN`, `WRITE`, `TRIAGE`, `READ`); `None` for another
  #[must_use]
  pub fn parse(value: &str) -> Option<Self> {
    match value {
      "ADMIN" => Some(Self::Admin),
      "MAINTAIN" => Some(Self::Maintain),
      "WRITE" => Some(Self::Write),
      "TRIAGE" => Some(Self::Triage),
      "READ" => Some(Self::Read),
      _ => None,
    }
  }

  /// It may push into a branch of the repository and merge a pull request
  #[must_use]
  pub fn can_write(self) -> bool {
    self >= Self::Write
  }

  /// It may bypass the rules of a branch, where a ruleset lets it
  #[must_use]
  pub fn may_bypass(self) -> bool {
    self >= Self::Maintain
  }
}

/// The text a new pull request of a virtual branch starts with, and what the form says about it
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct NewPullRequest {
  /// The `brd describe` title, else the title of the commits the pull request will show (`pull_request_text`)
  pub title: String,
  pub body: String,
  /// The user of the token the pull request is created with; null when GitHub didn't answer
  pub viewer_login: Option<String>,
}

/// A pull request the app or `bd` opened, or found open
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct CreatedPullRequest {
  /// Its reviewers are the ones requested
  pub pull_request: PullRequest,
  /// When GitHub opened it, Unix seconds (`created_at`; 0 where it didn't say): of a shown review, from when what lands the
  /// branch opens it (`ShownReview::created_at`)
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub created_at: u32,
  /// False for a pull request that already existed: nothing of the request was applied to it
  pub created: bool,
  /// The logins GitHub assigned
  pub assignees: Vec<String>,
  /// What failed after the pull request was created, e.g. "cannot request review from bob: …"
  pub warnings: Vec<String>,
}

/// What GitHub did with a request for reviews of a pull request
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct RequestedReviewers {
  /// The logins GitHub asked to review, as they were given
  pub requested: Vec<String>,
  /// The logins it refused, each with its reason
  pub refused: Vec<RefusedReviewer>,
}

/// A login GitHub didn't ask to review: the author, a user without access to the repository
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct RefusedReviewer {
  pub login: String,
  /// What GitHub said, e.g. "Review cannot be requested from pull request author."
  pub reason: String,
}

/// A user who can be asked to review a pull request of the repository
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct GitHubUser {
  pub login: String,
  /// The profile name; null when the user set none
  pub name: Option<String>,
}

/// What the rules of a branch do to the pull requests into it and to a push into it (`remote_facts::branch_rules`): a
/// fact of the session for the bases of the open pull requests someone approved, which the Safe Push popover and the
/// Request Review form read before a push takes the approvals away, and for the target of the baseline while the
/// repository lands by a push (`domain_policy::landing_route`)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
#[expect(clippy::struct_excessive_bools, reason = "independent rules of a branch, each one GitHub tells")]
pub struct BranchRules {
  /// A push of new commits dismisses the approvals of a pull request into the branch
  pub dismiss_stale_reviews_on_push: bool,
  /// A change reaches the branch only through a pull request (the rule `pull_request`)
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub requires_pull_request: bool,
  /// Every commit pushed into the branch is signed (`required_signatures`)
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub requires_signatures: bool,
  /// Status checks pass before a change reaches the branch (`required_status_checks`)
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub required_status_checks: bool,
  /// A change reaches the branch only through the merge queue (`merge_queue`)
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub merge_queue: bool,
  /// Only the users the ruleset lets bypass it update the branch (`update`)
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub restricts_updates: bool,
}

/// Where an open pull request goes, as a Safe Push of its branch reads it (`domain_policy::pull_request::base_of`):
/// Patronus merges a pull request into its base, so only one into the target counts
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PullRequestBase {
  /// Into the target, or GitHub didn't say its base: a robot starts from it, its approvals count
  Target,
  /// Into a virtual branch of the user (a parent's, another branch of the table, one that landed and is gone): every
  /// pull request of a virtual branch goes into the target, so it is retargeted to `retarget`, never a choice; `from`
  /// the short name of the branch it goes into (`auth` of `user/virtual/auth`)
  Virtual { from: String, retarget: String },
  /// Into another base (a release branch), which may be meant: its approvals count only for a Safe Push into `base`
  Other { base: String },
  /// A layer of a stack of GitHub into the target: into the virtual branch of `parent`, the layer below it, judged by the
  /// rules of the target and merged with every layer below it (docs/design/github-stacks.md); never retargeted, GitHub
  /// refuses the retarget of a member
  Layer { parent: String },
}

/// A code owner Request Review… offers (`domain_policy::review::candidates`): suggested by Patronus for a group whose
/// approval is missing, with a GitHub login
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ReviewCandidate {
  pub login: String,
  /// The full name Patronus knows; null when it names none
  pub full_name: Option<String>,
  /// The missing groups that suggest them, in the order of the readiness
  pub groups: Vec<String>,
  /// Chosen when the popover opens, and whom `brd request-review` asks: one suggested code owner of each missing group
  /// nobody is asked for yet, each once
  pub preselected: bool,
}

/// The open pull request of a subject (a branch, or `stack:<root>` the whole stack) as the rules read it, a part of the
/// view of the session (`RepositoryView.open_pull_requests`)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PullRequestView {
  pub number: u32,
  pub base: PullRequestBase,
  /// A draft: Patronus merges it once it is ready for review, nobody is asked to review it
  pub draft: bool,
  /// The code owners Request Review… offers, of the review readiness of the subject; empty without missing approvals
  pub candidates: Vec<ReviewCandidate>,
}

/// What a review of the user says
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum PullRequestReviewEvent {
  Approve,
  /// Needs a body: GitHub refuses a request for changes without one
  RequestChanges,
}
