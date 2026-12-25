import { CopyIcon, FoldVerticalIcon, LayersIcon, LinkIcon, ShieldEllipsisIcon, UnfoldVerticalIcon, WandSparklesIcon } from "lucide-react"
import { useStore } from "zustand"
import { getBranchCopyMenuItems } from "@/hooks/useBranchCopyActions"
import { getBranchNextStep, linkGitHubStackOf } from "@/hooks/useBranchNextStep"
import { pushRunsOf } from "@/hooks/useBranchPushes"
import { removeNeed } from "@/hooks/useDeclareNeed"
import { ungroupBranch } from "@/hooks/useMoveCommits"
import { unparkBranch } from "@/hooks/useParkBranch"
import { requestSafePush } from "@/hooks/useSafePush"
import { useSourceMemo } from "@/hooks/useSourceMemo"
import { restackBranch, takeOutOfStack } from "@/hooks/useStackActions"
import { getStackNextStep, hostsWholeStackNow } from "@/hooks/useStackNextStep"
import { getWholeStackMenuItems, getWholeStackStartItems } from "@/hooks/useWholeStackActions"
import { cancelAutoMerge } from "@/lib/auto-merge-news"
import { formatSquashFixupsLabel, getListFixups } from "@/lib/autosquash"
import type { ActionId, ActionState, PullRequest } from "@/lib/bindings"
import { copyText } from "@/lib/clipboard"
import { getMarkFixedItem } from "@/lib/issue-actions"
import type { MenuItem, MenuItemGroups, SelectContext } from "@/lib/menu"
import { stackItemId } from "@/lib/menu"
import { describeStart, formatStartLabel } from "@/lib/patronus"
import { openPullRequest } from "@/lib/pull-request"
import { getPushRetargets, getRetargetCommand } from "@/lib/pull-request-now"
import { pushFromButton, pushWithChildren } from "@/lib/push-run"
import { describePushToBaseline, formatPushToBaselineLabel } from "@/lib/push-to-baseline"
import { openBranchReviewWindow } from "@/lib/review-window"
import { getRobotActionItemsNow } from "@/lib/robot-items"
import { cancelSafePushWhenApproved } from "@/lib/safe-push-when-approved"
import { formatPushWithChildrenLabel, formatTakeOutChildren, stackOnFixes, stackProblemOf } from "@/lib/stack"
import { joinNames } from "@/lib/text"
import { describeRootOnly, describeStackBranchAlong, formatRootOnlyLabel } from "@/lib/whole-stack"
import { getRowPart } from "@/model/store"
import type { ActionItem, BlockerWords } from "@/presenters/actions"
import { ACTION_LOOKS, findAction, presentAction } from "@/presenters/actions"
import { formatUngroupLabel } from "@/presenters/move-back"
import type { BranchNextStep } from "@/presenters/next-step"
import { NO_NEXT_STEP } from "@/presenters/next-step"
import type { PushButtonState } from "@/presenters/push-button"
import { formatFirstPush, getPushButtonState, PUSH_REBASED_BRANCH, pushBlockerOf, rebasedPushIn, retargetCandidates, unpushedParentIn } from "@/presenters/push-button"
import { getRequestReviewItem } from "@/presenters/review"
import { authStore } from "@/stores/auth"
import type { Branch } from "@/stores/branch-sync"
import {
  branchSyncStore,
  declaredChildrenIn,
  getAutosquashPlan,
  getBranch,
  getBranchTableOrder,
  getDeclaredNeeds,
  getParkedState,
  getOpenPullRequest,
  getPushOrders,
  getPushSlot,
  getStackAncestors,
  getStackBranch,
  getStackChildren,
  getStackDescendants,
  isBranchPushing,
  isStackPushing,
} from "@/stores/branch-sync"
import { commitMoveStore, getSelectedBranches, requestReveal, selectBranches, setBranchTargetOpen } from "@/stores/commit-move"
import { closeCreatePullRequestDialog, openCreatePullRequestDialog } from "@/stores/create-pull-request-dialog"
import { getOperationWords, indicatorsStore } from "@/stores/indicators"
import { openInline } from "@/stores/inline-row-action"
import { getBranchRobot, patronusStore } from "@/stores/patronus"
import { getPullRequest, getShownReview, getStackPullRequest, pullRequestsStore } from "@/stores/pull-requests"
import { requestPushConfirm } from "@/stores/push-confirm"
import { getSelectedRepositoryPath } from "@/stores/repository"
import { openRequestReview } from "@/stores/request-review-popover"
import { getReadinessTarget, recheckReviewReadiness, reviewReadinessStore } from "@/stores/review-readiness"
import { safePushStore } from "@/stores/safe-push"
import { repositorySettingsStore } from "@/stores/settings/repositorySettings"
import { getStackCollapse, toggleStackCollapsed } from "@/stores/stack-collapse"
import { getYouTrackKeyOfIssue } from "@/stores/youtrack-issues"

/** The actions Rust offers of the subject `key` now (`RepositoryView.actions`: a branch, `stack:<root>`, `robot:<id>`) */
export function actionsOf(key: string): readonly ActionState[] | undefined {
  return getRowPart(key, "actions")
}

/**
 * "Request Review…" of the open pull request of the subject `key` (a branch, `stack:<root>`) as the stores are now
 * (`getRequestReviewItem`), for a menu built on open
 */
export function getRequestReviewItemNow(key: string): MenuItem | null {
  return getRequestReviewItem({ pullRequest: getOpenPullRequest(key), actions: actionsOf(key), open: () => openRequestReview(key) }, { ...getOperationWords(), subject: key })
}

/**
 * The push button of the branch as the stores are now (`getPushButtonState`), for the surfaces that list it as a menu
 * item (the branch menu, the branch preview, the review): its label ("Push Branch (2)", "Force Push Branch (1)", "Push
 * Stack (3 branches)") and what a click pushes, as the button renders it
 */
function getPushButtonNow(branch: Branch, isPushing: boolean): PushButtonState {
  const state = branchSyncStore.getState()
  const orders = getPushOrders(branch.name)
  const unpushedParent = unpushedParentIn(state, orders)
  const retargets = getPushRetargets(retargetCandidates(branch.name, unpushedParent))
  const blocker = pushBlockerOf(actionsOf(branch.name))
  const rebased = rebasedPushIn(state, orders)
  return getPushButtonState(branch, { isPushing, blocker, unpushedParent, rebased, retargets, runs: pushRunsOf(branch.name), ...getOperationWords() })
}

/** What the words of a blocker of the branch read of its row, and the operations of the session now */
function wordsOf(branch: Branch, step?: string | null): BlockerWords {
  return { ...getOperationWords(), subject: branch.name, statusText: branch.statusText, ...(step !== undefined && { step }) }
}

/** The item of the action `id` of the branch as Rust offers it (`presentAction`); null while it doesn't */
function branchItem(branch: Branch, id: ActionId, item: ActionItem, step?: string | null, actions: readonly ActionState[] | undefined = actionsOf(branch.name)): MenuItem | null {
  return presentAction(actions, id, item, wordsOf(branch, step))
}

/**
 * A start of the next step of a subject (Safe Push, Dry Run, its rarer forms): Rust's availability, and what runs on the
 * row over it, which the presented step's reason says already (`step`, `presentNextStep`)
 */
export function withStepReason(item: MenuItem | null, step: string | null): MenuItem | null {
  return item === null || step === null || item.disabled === true ? item : { ...item, disabled: true, description: step }
}

/** The items that are there, in order */
function present(...items: (MenuItem | null)[]): MenuItem[] {
  return items.filter(item => item !== null)
}

/**
 * Context menu of an active branch row, its actions by how often they are wanted (`openspec/specs/branch/branch-row/spec.md`, "Branch
 * menu"), each offered and disabled as Rust decides it (`domain_policy::actions`, `presentAction`): the fix of a
 * conflict, then the landing (Safe Push first, the actions of the branch's robot, the rarer starts in "Patronus ›", the
 * push), the review (review the changes, open or create the pull request), the shape (rename, move, stack, ungroup), the
 * stack view, the commits (amend, issue reference, squash fixups), what sets the branch aside (park, unapply), and the
 * copies in "Copy ›". An item with a key never goes into a submenu. An item that opens a form ends with "…"; an item shows
 * its key only where the focused row has it (`useBranchRowKeys`, `BranchTableCard`). The right-click on the row and the
 * "⋯" of its Actions cell show it.
 */
export function getBranchContextMenuItems(branch: Branch, setExpanded: (name: string, expanded: boolean) => void): MenuItemGroups {
  const groups: MenuItemGroups = []
  const pullRequest = getPullRequest(branch.name)
  // a conflict shows its fix in the expanded row, at the commit that does not apply
  const conflictCommit = branch.commits.find(commit => commit.error?.MergeConflict != null)
  if (conflictCommit !== undefined) {
    groups.push([
      {
        id: "fix-conflict",
        label: "Fix Conflict…",
        icon: WandSparklesIcon,
        onSelect: () => requestReveal({ branchName: branch.name, commitIds: [conflictCommit.originalHash] }),
      },
    ])
  }

  const nextStep = getBranchNextStep(branch.name) ?? NO_NEXT_STEP
  // the root of a stack that forks hosts its whole stack: the slot, S and the first start here are the whole stack's,
  // its own start "Safe Push Root Only" after it
  const hosts = hostsWholeStackNow(branch.name)
  const slotStep = hosts ? (getStackNextStep(branch.name)?.step ?? NO_NEXT_STEP) : nextStep
  const robot = getBranchRobot(branch.name)
  // its pull request is the branch's one, which "Open Pull Request" already opens
  const robotActions = robot === undefined ? [] : getRobotActionItemsNow(robot).filter(item => item.id !== "open-robot-pull-request" || pullRequest?.url !== robot.pullRequest?.url)
  const landingActions = present(
    // the build of what its Safe Push lands needs a branch outside it: the actions of that edge first ("Land Together",
    // "Show stills-codec"), of the whole stack a root hosts the edges of its unit
    ...slotStep.landingFixes,
    hosts ? getHostedStackStartItem(branch.name) : null,
    getSafePushMenuItem(branch, nextStep, hosts),
    // GitHub merges its pull request once the checks pass: Cancel Auto-Merge, while Rust offers it
    pullRequest === undefined
      ? null
      : branchItem(branch, "cancel-auto-merge", { onSelect: () => void cancelAutoMerge(getSelectedRepositoryPath(), pullRequest.number, branch.name) }),
    // its pull request is marked Safe Push When Approved: its cancel, while Rust offers it
    pullRequest === undefined
      ? null
      : branchItem(branch, "cancel-safe-push-when-approved", {
          description: `An approval of #${pullRequest.number} starts no Safe Push by itself any more`,
          onSelect: () => void cancelSafePushWhenApproved(getSelectedRepositoryPath(), pullRequest.number, branch.name),
        }),
  )
  // a listed robot keeps its actions while Patronus doesn't answer for a new start
  landingActions.push(...robotActions, ...present(getPatronusMenuItem(branch, nextStep, hosts)), ...getPushMenuItems(branch))
  // the commits someone else pushed to its remote branch: the question of the push button lists them with the pick
  landingActions.push(
    ...present(
      branchItem(branch, "pick-remote-commits", {
        description: "The remote has commits your branch doesn't: take them into the branch instead of dropping them",
        onSelect: () => requestPushConfirm(branch.name, "row"),
      }),
    ),
  )
  // the issue of the branch, once its work landed: the backend refuses an issue resolved already
  const youTrackKey = getYouTrackKeyOfIssue(branch.issueKey)
  if (youTrackKey !== null) {
    landingActions.push({ ...getMarkFixedItem(youTrackKey, branchSyncStore.getState().operations), label: `Mark ${youTrackKey} Fixed` })
  }
  groups.push(landingActions)

  groups.push(
    present(
      branchItem(branch, "review-changes", {
        description: "The diff of the branch, the parts of its stack, the files of each code owner, in a window",
        onSelect: () => void openBranchReviewWindow(branch.name),
      }),
      ...pullRequestItems(branch, pullRequest),
      // the row's step when it is the one (a group nobody of it can approve says so), else the action's item
      nextStep.kind === "requestReview" ? nextStep.item : getRequestReviewItemNow(branch.name),
      // its review after landing: open it once its own pull request is none, ask more reviewers of it, close it; its
      // mark ahead of the landing, beside the review of its own pull request: request it, pick its reviewers again,
      // cancel it
      ...getShownReviewItems(branch, pullRequest),
      // a pull request into another base: the step retargets one into a virtual branch, the menu always offers it
      findAction(actionsOf(branch.name), "retarget-pull-request") === undefined ? null : nextStep.retarget,
      getLinkGitHubStackItem(branch),
    ),
  )

  // the shape, "Stack ›" last: what changes the stack of a branch of a stack and what it does with the stack
  groups.push(present(getRenameItem(branch), getMoveMenuItem(branch), getStackOnItem(branch), getUngroupItem(branch), getStackMenuItem(branch)))

  groups.push(
    present(
      branchItem(branch, "amend-changes", {
        onSelect: () => {
          // show the commits; the form loads the uncommitted changes when it opens
          setExpanded(branch.name, true)
          openInline("amend-changes", branch.name)
        },
      }),
      branchItem(branch, "add-issue-reference", { onSelect: () => openInline("issue-reference", branch.name) }),
      // offered by Rust where a fixup of the plan of the table folds into the branch
      getSquashFixupsItem(branch),
    ),
  )

  // what takes the branch out of the landing: kept local, or its commits archived
  const unapply = branchItem(branch, "unapply", {
    onSelect: () => {
      // show the commits that will be unapplied
      setExpanded(branch.name, true)
      openInline("unapply", branch.name)
    },
  })
  groups.push([...getNeedMenuItems(branch), ...getParkMenuItems(branch), ...present(unapply)])

  groups.push([getCopyMenuItem(branch, pullRequest)])
  return groups.filter(group => group.length > 0)
}

/**
 * "Copy ›": the names of the branch (⌘C on the focused row copies the full one), the link of its pull request, and the
 * retarget command of an open pull request into a virtual branch
 */
function getCopyMenuItem(branch: Branch, pullRequest: PullRequest | undefined): MenuItem {
  const children = getBranchCopyMenuItems(branch.name)
  if (pullRequest !== undefined) {
    children.push({ id: "copy-pull-request-link", label: "Copy Pull Request Link", icon: LinkIcon, menuIcon: false, onSelect: () => void copyText(pullRequest.url) })
  }
  // an open pull request into a virtual branch: the push retargets it to the baseline, the command does it by hand
  const retargetCommand = getRetargetCommand(branch)
  if (retargetCommand !== null) {
    children.push({ id: "copy-retarget-command", label: "Copy Retarget Command", icon: CopyIcon, menuIcon: false, onSelect: () => void copyText(retargetCommand) })
  }
  return { id: "copy", label: "Copy", icon: CopyIcon, onSelect: () => {}, children }
}

/**
 * "Add Need…" (the form of what lands before the branch) and of a branch that declared needs "Remove Need: docs", a
 * submenu of them for two or more (openspec/specs/branch/declared-needs/spec.md): no rewrite, the lines of `refs/branch-deck/needs`
 */
function getNeedMenuItems(branch: Branch): MenuItem[] {
  const name = branch.name
  const add = branchItem(branch, "add-need", { onSelect: () => openInline("need", name) })
  const needs = getDeclaredNeeds(name)
  const removeOf = (need: string, label: string): MenuItem | null =>
    branchItem(branch, "remove-need", { label, description: `No more waits for ${need}`, onSelect: () => void removeNeed(name, [need]) })
  const remove =
    needs.length === 1
      ? removeOf(needs[0]!, `Remove Need: ${needs[0]}`)
      : needs.length > 1
        ? branchItem(branch, "remove-need", { onSelect: () => {}, children: present(...needs.map(need => removeOf(need, need))) })
        : null
  return present(add, remove)
}

/**
 * "Park Branch…" (the note form) of a branch to land, "Edit Park Note…" and "Unpark Branch" of a parked one, "Unpark
 * ‹parent›" of a branch parked with its parent: no rewrite, the parked branches of `refs/branch-deck/parked`. A park
 * waits for a robot that lands the branch: it lands whatever the park says; an open pull request stays open, a merge on
 * GitHub lands it, which the item says.
 */
function getParkMenuItems(branch: Branch): MenuItem[] {
  const name = branch.name
  const parked = getParkedState(name)
  if (parked?.with != null) {
    const parent = parked.with
    return present(branchItem(branch, "unpark", { label: `Unpark ${parent}`, description: `${name} carries the commits of ${parent}`, onSelect: () => void unparkBranch(parent) }))
  }
  if (parked !== null) {
    return present(
      branchItem(branch, "park", { label: "Edit Park Note…", onSelect: () => openInline("park", name) }),
      branchItem(branch, "unpark", { description: "It lands as any other branch again", onSelect: () => void unparkBranch(name) }),
    )
  }
  const pullRequest = getPullRequest(name)
  const description =
    pullRequest?.state === "open"
      ? `Keeps it local; #${pullRequest.number} stays open, a merge on GitHub still lands it`
      : "Keeps it local: no push or Safe Push sends it, and it is no move of yours"
  return present(branchItem(branch, "park", { description, onSelect: () => openInline("park", name) }))
}

/**
 * The push of the push button of the row, named as the button ("Push (2)", "Force Push (1)", "Push Stack (3
 * branches)", `getPushButtonNow`) and pushing as a click on it (`pushFromButton`: the stack while a parent has work for
 * the remote, a push that drops remote commits asks in the button's description); as Rust decides the push
 * (`domain_policy::actions`): running while its push runs in the session, disabled with the reason, a push of a stack
 * that sends the branch among them ("Pushing login…"). One item for the push of the branch and of its stack: the menu
 * never pushes past the confirmation the button asks for. After it, while the button pushes the stack, the second way
 * its description offers: "Push oauth Only". A branch only rebuilt on a newer baseline: "Push Rebased Branch", with what
 * it moves onto the current baseline.
 */
function getPushMenuItems(branch: Branch): MenuItem[] {
  const isPushing = isBranchPushing(branch.name) || isStackPushing(branch.name)
  const button = getPushButtonNow(branch, isPushing)
  const push = branchItem(branch, "push", { label: button.text, onSelect: () => pushFromButton(branch.name, "row") })
  if (push === null) {
    return []
  }
  const enabled = push.disabled !== true
  let item = push
  if (enabled && button.pushesStack) {
    item = { ...push, description: `Pushes ${joinNames(getPushOrders(branch.name).button)}, parents first` }
  } else if (enabled && button.text === PUSH_REBASED_BRANCH) {
    // what moves onto the current baseline, as the description of the button says it
    item = { ...push, description: button.tooltip }
  }
  // the second way the description of the button offers while it pushes the stack: the branch alone. Its Push Stack
  // while the button pushes the branch alone stays in the description, beside the confirmation an ancestor asks for
  const other = button.action
  if (other?.id !== "push-branch-only") {
    return [item]
  }
  return [
    item,
    {
      id: other.id,
      label: other.label,
      disabled: !enabled,
      description: enabled ? other.description : push.description,
      onSelect: other.run,
    },
  ]
}

/** "Rename…", "Name This Branch…" of an issue branch: the inline form of the row */
function getRenameItem(branch: Branch, actions?: readonly ActionState[]): MenuItem | null {
  return branchItem(branch, "rename", { label: branch.origin === "Issue" ? "Name This Branch…" : "Rename…", onSelect: () => openInline("rename", branch.name) }, undefined, actions)
}

/**
 * The fixes of the stack problem of the branch as Rust offers them (`StackProblemView.fixes`), each the item of the
 * branch menu that runs it, for the alert of the problem: "Stack On ‹parent›", "Unstack", "Rename…"; a reword is the
 * commit's ("Reword…"), so none here. Rust runs them while the problem blocks the rest, running while the session runs
 * one. Empty for a branch without a problem. A component passes the actions it subscribed to (`actions`,
 * `useRowPart`), so its items follow them.
 */
export function getBranchStackFixItems(branch: Branch, actions: readonly ActionState[] | undefined = actionsOf(branch.name)): MenuItem[] {
  const problem = stackProblemOf(branch)
  if (problem === null) {
    return []
  }
  const stackOn = (parent: string): MenuItem | null =>
    branchItem(branch, "stack-on", { label: `Stack On ${parent}`, onSelect: context => void restackBranch(branch.name, parent, { surface: context.surface }) }, undefined, actions)
  return present(
    ...stackOnFixes(problem).map(stackOn),
    problem.fixes.includes("Unstack") ? getUnstackItem(branch, actions) : null,
    problem.fixes.includes("Rename") ? getRenameItem(branch, actions) : null,
  )
}

/**
 * "Patronus ›", the rarer starts beside "Safe Push" (S), each as Rust offers it (`domain_policy::actions`, the reasons of
 * the next step of the branch): "Safe Push With Profile…" always opens the popover at the row's slot, its profile to
 * choose (beside an open pull request a profile starts through the API, the default checks from its comment; while
 * the Safe Push runs on the commit another profile replaces it, cancels it first); below
 * it, while the approvals are missing, "Safe Push Without Review…" (`getSafePushWithoutReviewItem`), the way out of
 * the disabled one, with a profile that skips the code-owner review or an emergency one; "Dry Run" starts at once when it has
 * nothing to say, else opens it (`requestSafePush`), "Dry Run Root Only" on a root whose row hosts its whole stack
 * (`rootOnly`, "Dry Run Whole Stack" is in "Whole Stack ›"); "Check Approvals Again" asks for the approvals that count
 * anew. The approvals go into the GitHub pull request: "Create Pull Request…" is the review group's; no Space merge
 * request (deprecated). None off Space.
 */
function getPatronusMenuItem(branch: Branch, nextStep: BranchNextStep, rootOnly: boolean): MenuItem | null {
  // the Safe Push running on the commit holds no profile back: one the user chooses replaces it, as Rust offers it
  const profileBlocker = nextStep.runsOnCommit === null ? nextStep.safePushBlocker : null
  const children = present(
    withStepReason(
      branchItem(
        branch,
        "safe-push-with-profile",
        {
          description:
            nextStep.runsOnCommit === null
              ? "Chooses the merge profile of the Safe Push, which decides its checks"
              : "Restarts the running Safe Push with another merge profile: cancels it first",
          onSelect: () => void requestSafePush(branch.name, { mode: "rebaseAutosquash", via: "key", choosesProfile: true }),
        },
        profileBlocker,
      ),
      profileBlocker,
    ),
    getSafePushWithoutReviewItem(branch, nextStep),
    // the opt-in of another team's approval: the app starts the Safe Push once a new approval arrives, whoever gives it
    branchItem(branch, "safe-push-when-approved", {
      description: "Opens the pull request (or marks the open one): the Safe Push starts by itself once its approvals arrive",
      onSelect: () => void requestSafePush(branch.name, { mode: "rebaseAutosquash", via: "click", whenApproved: true }),
    }),
    getSafePushRequestReviewItem(branch, nextStep),
    getMarkShownReviewItem(branch),
    withStepReason(
      branchItem(
        branch,
        "dry-run",
        {
          ...(rootOnly && { label: formatRootOnlyLabel(ACTION_LOOKS["dry-run"].label) }),
          description: rootOnly
            ? describeRootOnly(branch.name, getReadinessTarget(), "dryRun")
            : describeStart("dryRun", branch.name, landingBranchCountOf(branch.name), getReadinessTarget()),
          onSelect: () => void requestSafePush(branch.name, { mode: "dryRun", via: "click" }),
        },
        nextStep.dryRunBlocker,
      ),
      nextStep.dryRunBlocker,
    ),
    branchItem(branch, "check-approvals", {
      description: "Reads the reviews of the pull request from GitHub and asks Patronus whose approvals count",
      onSelect: () => void recheckReviewReadiness(branch.name),
    }),
  )
  return children.length === 0 ? null : { id: "patronus", label: "Patronus", icon: ShieldEllipsisIcon, onSelect: () => {}, children }
}

/** The branches a Safe Push of `name` lands now, as its next step counts them of the table as it is (`NextStep.lands`) */
function landingBranchCountOf(name: string): number {
  return getRowPart(name, "landing")?.step.lands ?? 1
}

/**
 * The first start of the menu of the root of a stack that forks whose row hosts its whole stack, as its slot shows it:
 * "Safe Push Whole Stack" (S; "Push to master · 4", the merge of its pull request on those routes), the item of the
 * actions of the whole stack (`getWholeStackStartItems`) with the key of the slot; null while Rust offers none
 */
function getHostedStackStartItem(root: string): MenuItem | null {
  const item = getWholeStackStartItems(root).find(it => it.id !== stackItemId("dry-run"))
  return item === undefined ? null : { ...item, kbds: [...ACTION_LOOKS["safe-push"].kbds] }
}

/**
 * "Safe Push" (S; "Safe Push · 3" for a stacked branch): the start of the row (`requestSafePush`), as Rust offers it,
 * disabled with the reason of the next step of the branch (the slot, the menu, S on the row, the branch preview, the
 * review and the stack header say the same); "Push to master" (S; "Push to master · 3") in its place where the
 * repository lands by a push of the copy into the target. On a root whose row hosts its whole stack (`rootOnly`), the
 * start of the root alone, without the key, whose slot is the whole stack's: "Safe Push Root Only", "Push to master Root
 * Only"
 */
function getSafePushMenuItem(branch: Branch, nextStep: BranchNextStep = getBranchNextStep(branch.name) ?? NO_NEXT_STEP, rootOnly = false): MenuItem | null {
  const item = startItemOf(branch, nextStep)
  if (item === null || !rootOnly) {
    return item
  }
  const target = getReadinessTarget()
  return {
    ...item,
    kbds: undefined,
    ...(item.id !== "merge-pull-request" && { label: formatRootOnlyLabel(item.id === "safe-push" ? ACTION_LOOKS["safe-push"].label : formatPushToBaselineLabel(target, 1)) }),
    ...(item.id === "safe-push" && item.disabled !== true && { description: describeRootOnly(branch.name, target, "rebaseAutosquash") }),
  }
}

/** The start of the row (`getSafePushMenuItem`): its Safe Push, its push into the target or the merge of its pull request */
function startItemOf(branch: Branch, nextStep: BranchNextStep): MenuItem | null {
  const branchCount = landingBranchCountOf(branch.name)
  // a repository that lands by a push of the copy into the target: Rust offers its push in place of the robot's start
  const target = getReadinessTarget()
  const push = branchItem(
    branch,
    "push-to-baseline",
    {
      label: formatPushToBaselineLabel(target, branchCount),
      description: describePushToBaseline(branch.name, branchCount, target),
      onSelect: () => void requestSafePush(branch.name, { mode: "rebaseAutosquash", via: "click" }),
    },
    nextStep.safePushBlocker,
  )
  if (push !== null) {
    return withStepReason(push, nextStep.safePushBlocker)
  }
  // a repository that lands by a merge of the pull request on GitHub: Rust offers its merge, named as the step names it
  const shown = nextStep.item?.id === "merge-pull-request" ? nextStep.item : null
  const merge = branchItem(
    branch,
    "merge-pull-request",
    {
      label: shown?.label ?? "Merge",
      ...(shown?.description !== undefined && { description: shown.description }),
      onSelect: () => void requestSafePush(branch.name, { mode: "rebaseAutosquash", via: "click" }),
    },
    nextStep.safePushBlocker,
  )
  if (merge !== null) {
    return withStepReason(merge, nextStep.safePushBlocker)
  }
  const item = branchItem(
    branch,
    "safe-push",
    {
      label: formatStartLabel("rebaseAutosquash", branchCount),
      description: describeStart("rebaseAutosquash", branch.name, branchCount, getReadinessTarget()),
      onSelect: () => void requestSafePush(branch.name, { mode: "rebaseAutosquash", via: "click" }),
    },
    nextStep.safePushBlocker,
  )
  return withStepReason(item, nextStep.safePushBlocker)
}

/** An action of a branch in a review: a menu item, with the URL a window opens itself (the pull request) */
export interface BranchActionItem extends MenuItem {
  readonly url?: string
}

/**
 * The actions on a branch in its review window: its pull request (Open; Create without a live one, also beside a
 * closed one, as the menu offers both), "Safe Push" where Patronus is and the branch has work, "Push" for a branch
 * with work, disabled with why while its first push is a step of its landing or the answers that tell it are to come
 * (`PushSlot.first`: "⋯" pushes it alone). The same items as the menu; Push has no key, P is the previous change there.
 */
export function getBranchReviewItems(branch: Branch): BranchActionItem[] {
  const pullRequest = getPullRequest(branch.name)
  // the review window opens the dialog itself, with what the main window sends for it; Open opens the pull request
  const items: BranchActionItem[] = pullRequestItems(branch, pullRequest).map(item =>
    item.id === "open-pull-request" && pullRequest !== undefined ? { ...item, url: pullRequest.url } : item,
  )
  // the push keeps its place where the branch has one, as Rust decides it (`PushSlot`)
  const slot = getPushSlot(branch.name)
  if (slot !== null && slot.none !== true) {
    // offered until Patronus says the repository is off Patronus: disabled with what it waits for before its answer
    items.push(...present(getSafePushMenuItem(branch, undefined, hostsWholeStackNow(branch.name))))
    // the push of the button alone: its second way is in "⋯"; a first push that Safe Push and Create Pull Request make
    // is disabled with why, so the title bar keeps its buttons where they are when the answers that decide it come
    const push = getPushMenuItems(branch)[0]
    if (push !== undefined) {
      const waits = isBranchPushing(branch.name) ? null : formatFirstPush(slot.first, branch.name)
      items.push({ ...push, kbds: undefined, ...(waits !== null && { disabled: true, description: waits }) })
    }
  }
  return items
}

/**
 * The slot of the pull request of a branch on every surface (the menu of the row, the title bar of the review, the
 * footer of the preview): "Create Pull Request…" where Rust offers it (disabled "Waits for GitHub to list the pull
 * requests" from the first view of a branch on GitHub, before the listing), then "Open Pull Request #7" of the one it
 * has. A live pull request takes the place of Create (`MenuItem.slot`), so the items below keep theirs as the listing
 * comes, also in an open menu; a closed one keeps Create, Open after it
 */
export function pullRequestItems(branch: Branch, pullRequest: PullRequest | undefined, actions?: readonly ActionState[]): MenuItem[] {
  const create = getCreatePullRequestItem(branch, actions)
  const open = pullRequest === undefined ? null : openPullRequestItemOf(pullRequest)
  // one place for both: an open menu shows Open in the place of Create as GitHub lists the live one
  return present(create === null ? null : { ...create, slot: PULL_REQUEST_SLOT }, open === null ? null : { ...open, ...(create === null && { slot: PULL_REQUEST_SLOT }) })
}

/** The place "Create Pull Request…" and "Open Pull Request #7" of a live one share in a menu (`MenuItem.slot`) */
const PULL_REQUEST_SLOT = "pull-request"

/**
 * "Open Pull Request #1593" with the key of the focused row and of the branch preview, one item for every surface (the
 * menu of the row, the footer of the preview, the title bar of the review): the number says which one it opens; a
 * closed one says so, beside the Create Pull Request… a branch with only a closed one gets
 */
export function openPullRequestItemOf(pullRequest: PullRequest): MenuItem {
  const look = ACTION_LOOKS["open-pull-request"]
  return {
    id: "open-pull-request",
    label: `${look.label} #${pullRequest.number}`,
    icon: look.icon,
    kbds: [...look.kbds],
    ...(pullRequest.state === "closed" && { description: `#${pullRequest.number} is closed` }),
    onSelect: () => openPullRequest(pullRequest),
  }
}

/**
 * "Open Pull Request" of a branch with one, else "Create Pull Request…" of a branch on GitHub; null for neither:
 * the step of a branch row after a robot that needs the code-owner review, whose approvals count in the pull request
 */
export function getPullRequestItem(branch: Branch): MenuItem | null {
  const pullRequest = getPullRequest(branch.name)
  return pullRequest === undefined ? getCreatePullRequestItem(branch) : openPullRequestItemOf(pullRequest)
}

/**
 * "Safe Push Without Review…" of a branch whose approvals are missing (rows 7 to 10, beside an open pull request
 * through the API, and 11 while GitHub doesn't list the pull requests): the popover of its Safe Push with a merge profile that skips the
 * code-owner review, as Rust offers it, from the footer of the pull request dialog (which it closes) and from "Patronus
 * ›" of the menu; null on any other step
 */
export function getSafePushWithoutReviewItem(branch: Branch, nextStep: BranchNextStep = getBranchNextStep(branch.name) ?? NO_NEXT_STEP): MenuItem | null {
  const blocker = nextStep.withoutReview?.blocker ?? null
  const item = branchItem(
    branch,
    "safe-push-without-review",
    {
      description: "Starts the Safe Push with a merge profile that skips the code-owner review, such as Broad Change",
      onSelect: () => {
        closeCreatePullRequestDialog()
        void requestSafePush(branch.name, { mode: "rebaseAutosquash", via: "click", bypassReview: true })
      },
    },
    blocker,
  )
  return withStepReason(item, blocker)
}

/**
 * "Safe Push and Request Review…": the popover of the Safe Push of the branch with a review after landing, its reviewers
 * picked there (the code owners of what it changes first), as Rust offers it (`domain_policy::actions`: refused as its
 * start would refuse it), with the reasons of the next step of the branch over it. A component passes the actions it
 * subscribed to (`actions`, `useRowPart`)
 */
export function getSafePushRequestReviewItem(
  branch: Branch,
  nextStep: BranchNextStep = getBranchNextStep(branch.name) ?? NO_NEXT_STEP,
  actions: readonly ActionState[] | undefined = actionsOf(branch.name),
): MenuItem | null {
  const item = branchItem(
    branch,
    "safe-push-request-review",
    {
      description: `Lands ${branch.name} now and asks for its review after landing, in a pull request that can never land`,
      onSelect: () => void requestSafePush(branch.name, { mode: "rebaseAutosquash", via: "click", requestReview: [] }),
    },
    nextStep.safePushBlocker,
    actions,
  )
  return withStepReason(item, nextStep.safePushBlocker)
}

/**
 * The review after landing of the branch (`ShownReview` of the listing) on every surface of its menu: "Open Pull Request
 * #12" of it while the branch has no pull request of its own, "Request Review…" (more reviewers asked and recorded, the
 * picker under the row) and "Close Review…" (its confirmation under the row) of an open one; "Request Review After
 * Landing…" (the mark ahead of the landing, of a draft its reviewers picked again) and "Cancel Review After Landing…"
 * (its confirmation under the row) of a marked one, as Rust offers them
 */
function getShownReviewItems(branch: Branch, pullRequest: PullRequest | undefined): MenuItem[] {
  const shown = getShownReview(branch.name)
  const number = shown?.pullRequest.number
  return present(
    shown !== undefined && pullRequest === undefined ? openPullRequestItemOf(shown.pullRequest) : null,
    branchItem(branch, "request-shown-review", {
      description: `Asks more reviewers of the review after landing #${number}`,
      onSelect: () => openInline("shown-reviewers", branch.name),
    }),
    branchItem(branch, "close-shown-review", {
      description: `Closes the review after landing #${number} and deletes its branches`,
      onSelect: () => openInline("close-shown-review", branch.name),
    }),
    getMarkShownReviewItem(branch),
    branchItem(branch, "cancel-shown-review", {
      description: `Closes the draft #${number}: nothing opens once ${branch.name} lands`,
      onSelect: () => openInline("cancel-shown-review", branch.name),
    }),
  )
}

/**
 * "Request Review After Landing…": the review after landing of the branch marked ahead of the landing, its reviewers
 * picked under its row (the code owners of what it changes first), of its draft picked again; as Rust offers it
 * (`domain_policy::actions`, refused as the Safe Push with the review is without what refuses its robot)
 */
function getMarkShownReviewItem(branch: Branch): MenuItem | null {
  const shown = getShownReview(branch.name)
  return branchItem(branch, "mark-shown-review", {
    description:
      shown === undefined
        ? `Once ${branch.name} lands, a review after landing opens and asks the reviewers you pick; it can never land itself`
        : `Picks again whom #${shown.pullRequest.number} asks once ${branch.name} lands`,
    onSelect: () => openInline("mark-shown-review", branch.name),
  })
}

/**
 * "Link GitHub Stack" of a layer of a stack of GitHub whose stack is out of line with its chain, as Rust offers it
 * (`link-github-stack`): an old pull request into the target joins the stack, one outside it is linked; null otherwise
 */
export function getLinkGitHubStackItem(branch: Branch, actions: readonly ActionState[] | undefined = actionsOf(branch.name)): MenuItem | null {
  return presentAction(actions, "link-github-stack", { onSelect: () => void linkGitHubStackOf(branch.name) }, wordsOf(branch))
}

/**
 * "Create Pull Request…" of a branch without a live pull request, on GitHub, pushed or not (the dialog pushes it), as
 * Rust offers it: disabled while GitHub hasn't listed the pull requests (the branch may have one) and once all of it
 * landed (a pull request of commits that are in the target has nothing to review); null otherwise. A component passes the
 * actions it subscribed to (`useRowPart`)
 */
export function getCreatePullRequestItem(branch: Branch, actions: readonly ActionState[] | undefined = actionsOf(branch.name)): MenuItem | null {
  return presentAction(actions, "create-pull-request", { onSelect: () => openCreatePullRequestDialog(branch.name) }, wordsOf(branch))
}

/**
 * "Move to…" of a branch row: all its commits, or those of every selected branch if the row is selected, go to one
 * branch, a new one or an existing one of the form's chips; a whole issue by the issue groups, without a rewrite
 */
function getMoveMenuItem(branch: Branch): MenuItem | null {
  const name = branch.name
  return branchItem(branch, "move-to", {
    onSelect: () => {
      if (!getSelectedBranches().includes(name)) {
        selectBranches(name, "only", getBranchTableOrder())
      }
      setBranchTargetOpen(true)
    },
  })
}

/** The most branches "Stack On…" lists; the newest come first */
const STACK_TARGET_LIMIT = 20

/**
 * "Stack On…" (any other branch that isn't stacked on this one; of a branch with a stack problem, the parents its fixes
 * name), as Rust offers it (the fix of a problem running while it blocks the rest); disabled with no branch to list
 */
function getStackOnItem(branch: Branch): MenuItem | null {
  const parent = branch.stack?.declaredParent ?? null
  const problem = stackProblemOf(branch)
  const fixTargets = problem === null ? [] : stackOnFixes(problem)
  const excluded = new Set([branch.name, ...getStackDescendants(branch.name)])
  const targets =
    fixTargets.length > 0
      ? fixTargets
      : branchSyncStore
          .getState()
          .branchOrder.filter(name => !excluded.has(name) && name !== parent)
          .slice(0, STACK_TARGET_LIMIT)
  const stackOn = branchItem(branch, "stack-on", { onSelect: () => {}, children: targets.map(target => getStackOnTargetItem(branch.name, target)) })
  return stackOn !== null && targets.length === 0 && stackOn.disabled !== true ? { ...stackOn, disabled: true, description: "No other branch to stack on" } : stackOn
}

/** The item of "Stack On…" that stacks the branch on `target`, named by the target */
function getStackOnTargetItem(name: string, target: string): MenuItem {
  return { label: target, onSelect: (context: SelectContext) => void restackBranch(name, target, { surface: context.surface }) }
}

/**
 * "Ungroup" ("Ungroup: ‹what›") where Rust offers it (a move back of its commits moves something,
 * `domain_policy::move_back`), named by where its commits go back (`formatUngroupLabel`): an issue group goes back to the
 * issue branches of its keys, without a rewrite; a branch whose children keep naming it as their parent confirms with
 * them listed
 */
function getUngroupItem(branch: Branch): MenuItem | null {
  return branchItem(branch, "ungroup", {
    label: formatUngroupLabel(branch.commits, branch.structure.waysBack),
    onSelect: context => (getStackChildren(branch.name).length > 0 ? openInline("ungroup", branch.name) : void ungroupBranch(branch.name, { surface: context.surface })),
  })
}

/**
 * "Stack ›" of a branch of a stack, its one place in the menu: what takes the branch out ("Take Out of Stack" of a
 * branch others are stacked on, "Unstack from ‹parent›" of a stacked one, or "Unstack" where a stack problem offers it),
 * "Push with Children", the collapse of the stack, and the section "Whole Stack": the actions of the whole stack of its
 * root (`getWholeStackMenuItems`; the start the menu of a root whose row hosts its whole stack leads with stays there),
 * so a small stack without an island has them in the menu and the preview of each of its branches. None for a branch of
 * no stack that no stack problem offers an unstack
 */
function getStackMenuItem(branch: Branch): MenuItem | null {
  const items: MenuItem[] = present(getTakeOutItem(branch), getUnstackItem(branch), getPushWithChildrenItem(branch.name))
  // the stack folds into its root, from any of its rows, as ⌥← and ⌥→ do
  const collapse = getStackCollapse(branch.name)
  if (collapse !== null) {
    items.push(
      collapse.collapsed
        ? {
            id: "expand-stack",
            label: "Expand Stack",
            icon: UnfoldVerticalIcon,
            menuIcon: false,
            kbds: ["alt", "arrowright"],
            onSelect: () => void toggleStackCollapsed(branch.name, false),
          }
        : {
            id: "collapse-stack",
            label: "Collapse Stack",
            icon: FoldVerticalIcon,
            menuIcon: false,
            kbds: ["alt", "arrowleft"],
            onSelect: () => void toggleStackCollapsed(branch.name, true),
          },
    )
  }
  // every branch of a stack is a piece of the whole stack: one submenu, its root's, on each of them; on the root whose row
  // hosts it, without the start the menu leads with
  const root = getStackAncestors(branch.name)[0] ?? (getStackDescendants(branch.name).length > 0 ? branch.name : null)
  const onTop = root === branch.name && hostsWholeStackNow(branch.name) ? getHostedStackStartItem(branch.name)?.id : undefined
  const wholeStack = root === null ? [] : getWholeStackMenuItems(root, { withPush: false }).filter(item => item.id !== onTop)
  items.push(...wholeStack.map(item => ({ ...item, section: WHOLE_STACK_SECTION })))
  return items.length === 0 ? null : { id: "stack", label: "Stack", icon: LayersIcon, onSelect: () => {}, children: items, gathering: true }
}

/** The title of the section of "Stack ›" with the actions of the whole stack */
export const WHOLE_STACK_SECTION = "Whole Stack"

/**
 * "Take Out of Stack" of a branch others are stacked on, as Rust offers it: the branch becomes a root, the branches
 * stacked on it go onto its parent (roots of a root); its hover says where they go, and of a root whose whole stack
 * has a pull request, that the pull request no longer matches the stack
 */
function getTakeOutItem(branch: Branch): MenuItem | null {
  const parent = branch.stack?.declaredParent ?? null
  const where = formatTakeOutChildren(parent, declaredChildrenIn(branchSyncStore.getState(), branch.name))
  const stackPullRequest = parent === null ? getStackPullRequest(branch.name) : undefined
  const orphans = stackPullRequest?.state === "open" ? `; #${stackPullRequest.number} of the whole stack no longer matches it` : ""
  return branchItem(branch, "take-out", {
    description: `${branch.name} becomes a root of its own, ${where}${orphans}`,
    onSelect: context => void takeOutOfStack(branch.name, { surface: context.surface }),
  })
}

/**
 * "Push with Children (3 branches)" of a branch, for its menu and the "⋯" of its stack island: the branch and the
 * branches built on it that have work for the remote, parents first, in one push, as Rust orders them
 * (`ChildrenPush`); of the root of a stack that forks, the stack branch of its whole stack too, while it goes along,
 * counted and named in the hover. Rust offers it on every branch with children to land, also during a sync (the push
 * waits for it and pushes what it leaves), and disables it with the reason (`domain_policy::actions`): parked, a running
 * Safe Push holds the branch, the statuses of a running sync are to come, nothing beyond the branch is left to push, a
 * push that holds the branch; running while it runs. Null for a branch without children to land.
 */
export function getPushWithChildrenItem(name: string): MenuItem | null {
  const branch = getBranch(name)
  const children = getPushOrders(name).children
  if (branch === undefined || children === null) {
    return null
  }
  // the pull request of the whole stack follows its branches: its stack branch goes along
  const stack = getStackBranch(name)
  const withStackBranch = children.stackBranch?.kind === "along"
  const along = withStackBranch && stack !== undefined ? describeStackBranchAlong(stack, getStackPullRequest(name)) : undefined
  return branchItem(branch, "push-with-children", {
    label: children.offers ? formatPushWithChildrenLabel(children.order, withStackBranch) : undefined,
    ...(along !== undefined && { description: along }),
    onSelect: () => void pushWithChildren(name),
  })
}

/**
 * The states of every store a menu of a branch or a whole stack reads: the view (its actions, its steps and the
 * operations of the session), the robots, the pull requests and the readiness its words still read, the busy states
 * this window gave its operations, the starts that run, the settings, a move of commits, the sign-ins; a change
 * of any is a new menu
 */
export function menuSources(): readonly unknown[] {
  return [
    branchSyncStore.getState(),
    patronusStore.getState(),
    pullRequestsStore.getState(),
    reviewReadinessStore.getState(),
    indicatorsStore.getState(),
    safePushStore.getState(),
    repositorySettingsStore.getState(),
    commitMoveStore.getState(),
    authStore.getState(),
  ]
}

/** Renders again with `select` when a store a menu reads changes (`menuSources`) */
export function useMenuStores<T>(select: () => T): T {
  useStore(branchSyncStore, select)
  useStore(patronusStore, select)
  useStore(pullRequestsStore, select)
  useStore(reviewReadinessStore, select)
  useStore(safePushStore, select)
  useStore(repositorySettingsStore, select)
  useStore(commitMoveStore, select)
  useStore(authStore, select)
  return useStore(indicatorsStore, select)
}

/** The menu of the branch as the stores are now (`getBranchContextMenuItems`); null without the branch */
function getBranchMenuNow(name: string, setExpanded: (name: string, expanded: boolean) => void): MenuItemGroups | null {
  const branch = getBranch(name)
  return branch === undefined ? null : getBranchContextMenuItems(branch, setExpanded)
}

/**
 * The menu of the branch, rendered again when a store it reads changes (the view's operations among them); null without
 * the branch. Its selector answers one object while the stores and its arguments stay (`useSourceMemo`, its own): a
 * builder called in a component would be memoized by the compiler on its arguments, so a menu that stays mounted
 * (reopened while it fades out) would show its first state
 */
export function useBranchMenu(name: string, setExpanded: (name: string, expanded: boolean) => void): MenuItemGroups | null {
  const memo = useSourceMemo<MenuItemGroups | null>()
  return useMenuStores(() => memo([name, setExpanded, ...menuSources()], () => getBranchMenuNow(name, setExpanded)))
}

/**
 * "Squash 1 Fixup…" where Rust offers it (a fixup of the plan of the table folds into the branch), counted by that plan:
 * the confirmation opens at the fixups badge of its row
 */
function getSquashFixupsItem(branch: Branch): MenuItem | null {
  return branchItem(branch, "squash-fixups", {
    label: formatSquashFixupsLabel(getListFixups(getAutosquashPlan(), branch.name).count),
    // the confirmation opens from the fixups badge of the row, the commits collapsed or not
    onSelect: () => openInline("squash-fixups", branch.name),
  })
}

/**
 * "Unstack from ‹parent›" of a stacked branch, as Rust offers it, for its menu, the notice of a parent it was built past
 * and the alert of a stack problem; "Unstack" of a branch whose stack problem leaves it without a parent (conflicting
 * parents); null for a branch that is not stacked
 */
function getUnstackItem(branch: Branch, actions?: readonly ActionState[]): MenuItem | null {
  const parent = branch.stack?.declaredParent ?? null
  return branchItem(
    branch,
    "unstack",
    { label: parent === null ? "Unstack" : `Unstack from ${parent}`, onSelect: context => void restackBranch(branch.name, null, { surface: context.surface }) },
    undefined,
    actions,
  )
}

/**
 * "Unstack from ‹parent›" of a stacked branch as Rust offers it (running while the session unstacks it, waiting behind
 * another rewrite), for a surface beside the menu; null for a branch that is not stacked. A component passes the actions
 * it subscribed to (`actions`, `useRowPart`)
 */
export function getBranchUnstackItem(branch: Branch, actions: readonly ActionState[] | undefined = actionsOf(branch.name)): MenuItem | null {
  return (branch.stack?.declaredParent ?? null) === null ? null : getUnstackItem(branch, actions)
}
