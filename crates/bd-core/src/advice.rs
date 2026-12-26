//! What an agent does after a refusal, one or two plain sentences per error code: the `advice` of every error object
//! (openspec/specs/cli/agent-cli/spec.md, "The error says what to do"). The help names no refusal: the agent reads the
//! advice in the error itself, when it needs it. The match has no wildcard, so a new code does not compile without its
//! advice.
//!
//! How to write one: say the action, not the mechanism; one command, ready to run; a flag that goes on in spite of the
//! refusal stands in one sentence with the user, who alone allows it. `agent_help_test.rs` checks the length, the
//! commands and flags, and that sentence.

use domain_types::error::ErrorCode;

/// What the agent does after the refusal `code`
pub const fn advice(code: ErrorCode) -> &'static str {
  match code {
    // the command line and the repository
    ErrorCode::InvalidArguments => "Fix the arguments and run it again; `brd help <command>` lists them.",
    ErrorCode::NotARepository => "Run it inside a git repository, or pass -C <repo>.",
    ErrorCode::NoBranchPrefix => "Ask the user for their branch prefix, then pass --prefix <prefix>.",
    ErrorCode::UnknownBranch => "`brd status --brief` lists the branches.",
    ErrorCode::NoBaseline => "Run `git fetch`. If it still fails, ask the user which branch this work goes into.",
    ErrorCode::NoRemote => "This repository has no remote. Ask the user where to push.",
    ErrorCode::GitNotFound => "Ask the user to install or upgrade Git, as `message` says.",
    ErrorCode::NoIdentity => "Ask the user to set `user.name` and `user.email` of git.",
    ErrorCode::SigningFailed => "Ask the user to unlock their signing key. Never turn `commit.gpgsign` off.",
    ErrorCode::GitError | ErrorCode::Internal => "Read `message`. If you cannot fix the cause, show it to the user.",
    ErrorCode::NetworkError => "Run it once more. If it fails again, show the user `message`.",
    ErrorCode::PatronusError => "Show the user `message`. When `retryable` is true, run it once more first.",
    ErrorCode::InstallRefused => "Show the user `message`. Do not move or delete the file that is in the way.",
    ErrorCode::Canceled => "The user stopped it. Do not start it again on your own.",
    ErrorCode::CliToolBusy => "It runs already. Wait until it is done.",

    // something moved meanwhile
    ErrorCode::HeadMoved => "Someone committed or rewrote meanwhile. Run `brd status --brief`, check that your change still fits, then run it again with the new `head`.",
    ErrorCode::GroupsMoved | ErrorCode::StacksMoved | ErrorCode::ParkedMoved | ErrorCode::NeedsMoved => {
      "Another process changed this meanwhile. Run `brd status --brief`, then run it again."
    }
    ErrorCode::PrefixChanged | ErrorCode::LeaseReadAgain => "Run it again.",
    ErrorCode::PlanChanged => "Something changed meanwhile and nothing was done. Run it with --dry-run. If the result is still what the user approved, run it again; else ask.",
    ErrorCode::Locked => "Another git command is running. Wait and run it again. Never delete a lock file.",
    ErrorCode::Busy => {
      "Another brd or the app is doing this now (`holder`). Wait and run it again. When `holder.unknown` is true, `brd robot <branch>` shows whether the robot started."
    }
    ErrorCode::OperationInProgress => "A rebase, merge or cherry-pick is open in this checkout, and it may be the user's. Ask them. Do not abort it.",
    ErrorCode::DetachedHead => "No branch is checked out here. In a lease leave --sync out, or run it with -C <shared checkout>. Elsewhere ask the user which branch to check out.",
    ErrorCode::ManagedBranch => "Branch Deck builds this branch itself. Ask the user to check out their own branch.",
    ErrorCode::UnrelatedHistory => "Show the user `message`. Never reset, rebase or merge the branch onto the baseline.",
    ErrorCode::UndoStale => "The branch moved on, so this undo can never work. Ask the user how to take the change back.",

    // changing commits
    ErrorCode::InvalidPlan => "Fix the plan as `message` says, then run it again.",
    ErrorCode::NotAheadOfBaseline => "This commit has landed, or is not in this branch. `brd commits --brief` lists the ones you can change.",
    ErrorCode::HunkConflict => "brd cannot move this change. Leave it where it is and tell the user.",
    ErrorCode::BlockNotFound => "The file changed since you read it. Pass one of the ids in `blocks`; `brd commits <commit> --patch` shows them.",
    ErrorCode::DropConflict => {
      "A later commit needs this one. Tell the user: drop both or keep both. Before `brd unapply`, move the later commit into the branch with `brd group`."
    }
    ErrorCode::DropInHome => "This commit has landed on the shared branch. Run the commands of `next_steps` in order.",
    ErrorCode::SquashConflict => "These commits cannot be joined. Leave them as they are and tell the user. Do not squash another way.",
    ErrorCode::SquashEmpty => "The commits cancel each other. Tell the user; `brd drop` removes such commits.",

    // branches taken out or kept local
    ErrorCode::BranchNotBuilt | ErrorCode::StackNotBuilt => "Run `brd sync`: it says which commit conflicts and what it needs. Fix that, then run it again.",
    ErrorCode::BranchCheckedOut => "Another worktree has this branch checked out (`message` names it). Ask the user.",
    ErrorCode::ReapplyConflict => "The branch stays out. Tell the user which commit conflicts (`commits`, `paths`).",
    ErrorCode::NothingToReapply => "Nothing of this branch is left to put back. Tell the user.",
    ErrorCode::Unapplied => "The user took this branch out, so it lands nothing. Tell them. Only when the user asks: `brd reapply <name>`.",
    ErrorCode::NotParked => "The branch is not parked. Nothing to do.",
    ErrorCode::Parked => "The user keeps this branch local. Tell them. Never unpark or push it on your own.",

    // landing commits on the shared branch
    ErrorCode::RangeUnknown => "Name your commits yourself: `brd pick <first>^..<last>`.",
    ErrorCode::SourceOnNewerBaseline => "Name your commits yourself: `brd pick <first>^..<last>`. Or ask the user to update the shared branch first.",
    ErrorCode::NothingToPick => "The branch has every commit of the remote already. Nothing to do.",
    ErrorCode::PickConflict => "Nothing was picked. Tell the user which commit conflicts.",
    ErrorCode::HomeBranchSwitched => "The shared checkout has another branch checked out now. Ask the user, and pick again once your branch is back.",
    ErrorCode::NoHomeBranch => "Your lease does not know where its commits go. `message` names the command that lands them. Ask the user only when you do not know the branch.",
    ErrorCode::UncheckedTree => {
      "Run the build and the tests on this commit, then pick again. \
       `brd lease pick --allow-unchecked '<reason>'` is only for a change of docs, or when the user agrees."
    }
    ErrorCode::MessageFormat => {
      "Fix the message by `message_format.hint` with `brd reword <commit> --subject '(branch) <subject>'`, then pick again. \
       `brd lease pick --allow-message-format '<reason>'` only when the user agrees."
    }
    ErrorCode::BaselineParent => "A new branch is `(name)`, without a parent. Run the command of `next_steps`, then pick again.",
    ErrorCode::LeaseFollowsHome => "In a lease, `brd lease follow` takes the newest commits of the shared branch. `brd update` is for the shared checkout only.",
    ErrorCode::UncommittedOverlap => "Uncommitted files are in the way. Show the user `paths` and ask. Never stash, reset, check out or commit them.",

    // the conflicts of an update
    ErrorCode::NoSession => "No conflict is open here. `brd update --status` lists the open ones.",
    ErrorCode::RoundMoved => "Another conflict is open now. `brd update` shows it.",
    ErrorCode::SessionStale => "The branch was rewritten meanwhile. Keep a copy of the files you resolved, run `brd update --abort`, then start again.",
    ErrorCode::UnsupportedConflict => "brd cannot resolve this kind of conflict. Run `brd update --abort` and tell the user what `message` offers.",
    ErrorCode::UnresolvedMarkers => "Remove every conflict marker from the files that `message` names, then run it again.",
    ErrorCode::ResolutionOutsideConflict => "Change only the lines between the markers and restore the others. Put any other change into a `fixup!` commit after the update.",
    ErrorCode::MissingResolution => "Every file needs an answer. Edit its copy, or add --take onto:<path>, --take commit:<path> or --delete <path>.",
    ErrorCode::EmptyResolution => {
      "Nothing would be left of this commit. If the round has `landed_as`, use --landed <commit>. \
       Else ask the user: keep it empty (--allow-empty) or drop it (--drop-empty <commit>)."
    }
    ErrorCode::NotLandedRound => "This commit has not landed. Resolve its files instead.",
    ErrorCode::LandedDiffers => "A drop loses the lines of `landed_as.local_only`. Show them to the user: on a yes add --user, on a no resolve the files.",
    ErrorCode::LandedNotEmpty => "This commit still changes `paths`. Resolve those files instead.",
    ErrorCode::FinishPending => "The branch moved, but its files did not. Show the user `message`. Do not repair it by hand.",

    // the push
    ErrorCode::PushRefused => "Nothing was pushed; `message` says why. A branch that does not build: `brd sync`. A branch behind its remote: show the user `branches`.",
    ErrorCode::PushTooLarge => "Show the user `paths`: usually build output committed by mistake. Never raise `branchdeck.pushSizeLimit` yourself.",
    ErrorCode::LeaseRejected => {
      "The remote has commits this branch lacks. Show the user `branches[].remote.dropped_commits`. `brd pick --remote <branch>` takes them in. \
       `brd push <branch> --force --expect-remote <remote.head>` destroys them: only when the user says so."
    }
    ErrorCode::RobotRunning => {
      "A robot is working on this. Wait for it: `brd robot <branch> --wait`. \
       Only when the user says so: `brd push --restart-running` or `brd safe-push --cancel-running` replaces it, `brd safe-push --keep-running` starts beside it."
    }
    ErrorCode::Landed => "All of it is in the target already. Nothing to push; `brd update` clears the branch away.",
    ErrorCode::GeneratedMergedByWords => {
      "A generated file was merged without its generator and may be wrong. Tell the user what `message` offers. \
       --allow-generated-merged-by-words only when the user says so."
    }

    // the checks before a landing
    ErrorCode::DanglingReference => {
      "The build would fail: this branch removes something that is still used. `brd check --fix` finds the regroup. \
       --allow-dangling only when the user says it is a false alarm."
    }
    ErrorCode::MissingDeclaration => {
      "The build would fail: a name here comes from another branch. Show the user the restack of `message`. \
       --allow-missing only when the user says it is a false alarm."
    }
    ErrorCode::LostBinding => {
      "A commit removes an import or a declaration that its file still uses. Put it back in that commit (`fixup!`), or in the open round of the update. \
       --allow-dangling or --keep-name <name> only when the user says it is a false alarm."
    }
    ErrorCode::UnlandedNeed => {
      "The user said that another branch lands first (`message` names it). Land that one first. \
       --allow-unlanded only when the user says the order no longer holds."
    }
    ErrorCode::TargetConflict => "This conflicts with the newest target. Ask the user, then run `brd update`, resolve it and start again.",
    ErrorCode::StackConflict => "The whole stack does not fit into one robot. Offer the user to land it in pieces, the lowest branch first.",

    // Safe Push and its review
    ErrorCode::NotPatronus => "This repository does not land through Patronus. `brd land <branch> --dry-run` says how it lands.",
    ErrorCode::NotLoggedIn => "Ask the user to log in once with `./safePush.cmd`, then run it again.",
    ErrorCode::PatronusRefused => "Show the user `message`: Patronus did not start the robot.",
    ErrorCode::ApprovalsMissing => {
      "Show the user `review`: who must approve which files. Once the user agrees, `brd safe-push <branch> --create-pull-request` asks them. \
       --without-approvals only when the user says so: Patronus will fail it."
    }
    ErrorCode::ApprovalsRequired => "The code owners approve before it lands. Once the user agrees: `brd safe-push <branch> --create-pull-request`.",
    ErrorCode::PushDismissesApprovals => "Once the user agrees: `brd push <branch>`, then `brd request-review <branch>`, since the push removes the approvals.",
    ErrorCode::RulesUnknown => "GitHub did not say whether the push removes the approvals. Ask the user; `brd safe-push --allow-unknown-rules` only on their yes.",
    ErrorCode::ReviewUnknown => "Patronus did not say whether the code is approved. Ask the user; `brd safe-push --allow-unknown-review` only on their yes.",
    ErrorCode::PullRequestOtherBase => {
      "The pull request goes into another branch, so its approvals do not count. Show the user the `gh pr edit` of `message`. \
       `brd safe-push --without-approvals` only when the user says so."
    }
    ErrorCode::PullRequestOpen => "The review happens in the open pull request. Leave --request-review out.",
    ErrorCode::ShowNeedsPatronus => "A review after landing needs Patronus. Leave --request-review out.",
    ErrorCode::ShowLandsStack => "This lands more than one branch. Land the lower ones first, or leave --request-review out.",
    ErrorCode::ReviewNotApproved => "Not every reviewer has approved (`message` names them). Wait; `brd close-review --allow-unapproved` only when the user says so.",
    ErrorCode::NoShownReview => "This branch has no review after landing, or has not landed yet. Nothing to do.",
    ErrorCode::NoPullRequest => "The branch has no open pull request, or only a draft. Once the user agrees, `brd push <branch>` prints the `gh pr create` for it.",
    ErrorCode::NoReviewer => "Ask the user who reviews it, then pass --reviewer <login>.",
    ErrorCode::NeedsPush => "The reviewers would not see your newest commits. Once the user agrees, add --push.",
    ErrorCode::ReviewRefused => "GitHub asked nobody. Show the user `message` and ask for another reviewer.",

    // brd land
    ErrorCode::NoWriteAccess => "The user may not push here. Tell them: someone with write access lands it.",
    ErrorCode::BaselineRequiresPullRequest => "The target takes changes only through a pull request. `brd land --bypass-rules` only when the user says so.",
    ErrorCode::BaselineRefused => "The server refuses this push. Show the user `message`.",
    ErrorCode::BaselineMoved => "The target moved. Once the user agrees, run `brd update`, then land again.",
    ErrorCode::ChecksNotPassed => "CI has not passed on this commit. Tell the user; `brd land --allow-checks-not-passed` only when the user says so.",
    ErrorCode::LandingRouteUnsupported => "brd cannot land this pull request. Tell the user to merge it where it is hosted.",
    ErrorCode::NotMergeable => "GitHub cannot merge it. Show the user `message`; after a conflict, `brd update` and `brd push <branch>` bring it up to date once they agree.",
    ErrorCode::MergeBlocked => "It lands once the approvals and the checks are there. Tell the user what `message` names. Do not retry in a loop.",

    // leases
    ErrorCode::NoLease => "This directory is no lease. Run it inside yours, or take one: `brd lease get --holder <your name>`.",
    ErrorCode::ResolveInProgress => "A conflict is still open here. `brd update` shows it; `brd update --abort` gives it up.",
    ErrorCode::LeaseMismatch => "Another lease lives here. `brd lease status --brief` lists them. Return only your own.",
    ErrorCode::NotASlot => "Name the top directory of a linked worktree of this repository.",
    ErrorCode::SlotInPool => "The pool has this worktree already. Nothing to do.",
    ErrorCode::SlotBusy => {
      "A process still runs in this worktree (`processes`). Kind `holder` is your own: stop it, or run `brd lease return --stop-own`. \
       Any other is someone else's: wait, never kill it."
    }
    ErrorCode::HostSlot => "`brd-host` uses this worktree. It is not yours: leave it alone.",
    ErrorCode::UnlandedCommits => "Land these commits first with `brd lease pick --return`. `brd lease return --confirm-preserved` loses them: only when the user says so.",
    ErrorCode::DirtyWorktree => "Commit these files and land them. `brd lease return --confirm-preserved` deletes them: only when the user says so.",
    ErrorCode::BranchExists => "Choose another branch name, or leave -b out.",
    ErrorCode::OtherVolume => "The worktree is on another disk. Leave --move out.",
    ErrorCode::LowDiskSpace => "The disk is almost full. Tell the user. --min-free 0 only when the user says so.",
    ErrorCode::LeaseReclaimed => "Your work has landed and this worktree is another session's now. Stop here and take a new one: `brd lease get --holder <your name>`.",

    // brd agents
    ErrorCode::UnknownAgent => "`brd agents list` names the agents.",
    ErrorCode::AgentExists => "`brd agents resume <name>` gives this agent a new prompt. For another agent choose another name.",
    ErrorCode::HostRunsHeld => "The agent has runs on other machines. Wait for them, or lose them with `brd agents stop --force` when the user says so.",
    ErrorCode::NewerState => "A newer brd wrote this file. Run that one, or ask the user to update brd.",
  }
}

/// The advice of `invalid_arguments` once the command is known, `lease get` or `push`
pub fn arguments_advice(command: &str) -> String {
  format!("Fix the arguments and run it again; `brd {command} --help` lists them.")
}
