import { useStore } from "zustand"
import { createStore } from "zustand/vanilla"
import type { OperationId, OperationStep, PatronusPushMode, RunningOperation, TransferProgress } from "@/lib/bindings"
import { stackReadinessKey, stackRootOfReadinessKey } from "@/lib/whole-stack"
import { presentOperationLockWait } from "@/presenters/lock-wait"
import type { OtherProcessRun } from "@/presenters/operations"
import { presentOtherProcess } from "@/presenters/operations"
import { branchSyncStore, getStackIslandRoots, structureIn, useBranchSyncField } from "@/stores/branch-sync"
import { getSelectedRepositoryPath, useSelectedProjectPath } from "@/stores/repository"
import { onRowsForgotten } from "@/stores/view-rows"

/** The two starts of a robot the app offers: a Safe Push and a Dry Run */
export type SafePushMode = Extract<PatronusPushMode, "rebaseAutosquash" | "dryRun">

/**
 * Where the popover of a start opens: at the Safe Push slot of the branch's row, or at the slot of the header of the
 * stack island whose main line the branch ends (the island's Safe Push, also while the island is collapsed)
 */
export type SafePushPlacement = "row" | "stack-header"

/** Where the start of a subject shows (`startPlaceOf`) */
export interface StartPlace {
  /** What starts: the branch, the key of the whole stack (`stackReadinessKey`), the last branch of a straight chain */
  readonly subject: string
  /** The row of its slot: the branch, the root of the whole stack, the last branch of a straight chain */
  readonly row: string
  readonly placement: SafePushPlacement
}

/**
 * Where the start of `key` (a branch, `stack:<root>`) shows, its popover and its progress: a branch at its row; the
 * whole stack at the header of its island, of a small stack at the root's row; a straight chain has no stack branch,
 * so its whole stack starts as the Safe Push of its last branch, at the header of its island. `placement`: where the
 * press asked it. Null for a whole stack the table has no stack branch nor chain of
 */
export function startPlaceOf(key: string, placement?: SafePushPlacement): StartPlace | null {
  const root = stackRootOfReadinessKey(key)
  if (root === null) {
    return { subject: key, row: key, placement: placement ?? "row" }
  }
  const header = placement ?? (getStackIslandRoots().has(root) ? "stack-header" : "row")
  const whole = structureIn(branchSyncStore.getState(), root).wholeStack
  switch (whole?.kind) {
    case "forking":
      return { subject: key, row: root, placement: header }
    case "chain":
      return { subject: whole.leaf, row: whole.leaf, placement: header }
    default:
      return null
  }
}

/** The popover of a start that has something to say before it starts (`presentLand` of its plan, `confirm`) */
export interface SafePushAsk {
  readonly branchName: string
  readonly mode: SafePushMode
  readonly placement: SafePushPlacement
  /** The merge profile chosen where the start was asked (`Safe Push With ›`); undefined: the branch's own */
  readonly profileId?: string | null
  /** A Safe Push without review, with a merge profile that skips the code-owner review (the Create Pull Request dialog) */
  readonly bypassReview?: boolean
  /**
   * A Safe Push and Request Review…: a review after landing opens with the start, its reviewers picked in the popover
   * (show of ship/show/ask, `Land.requestReview`)
   */
  readonly requestReview?: boolean
}

/**
 * A start of a subject as its slot shows it ("Checking…", "Waiting…", "Pushing 45%", "Starting…"): the operation of
 * the session that runs it (`RepositoryView.operations`, a `land` intent of the subject), or the click that waits for
 * its plan; no other start of the subject runs meanwhile
 */
export interface LandRun {
  readonly mode: SafePushMode
  /**
   * `checking`: the plan of a click, then the checks of the operation (the target, the landing gate, the retarget, the
   * cancel of the robot it replaces); `waiting`: another holder of the repository lock, or an operation of the session it
   * waits behind in the queue (an Update Project); then its push and its robot
   */
  readonly step: "checking" | "waiting" | "pushing" | "starting"
  /** While it waits for another holder of the repository lock: whom for, as the view names it ("Waiting for `brd pick` (pid 4242, for 12 s)") */
  readonly waitingFor: string | null
  /** While it waits in the queue of the session behind another operation (an Update Project): its operation, whose busy state names that one */
  readonly queued: RunningOperation | null
  /** The virtual branches its push sends, root first (the refs it reserves); empty without a push */
  readonly pushes: readonly string[]
  /**
   * Another process of the repository runs it (an agent's `brd safe-push`, `presentOtherProcess`): its words, which the
   * slot shows in place of its step; null for a start of this app
   */
  readonly by: OtherProcessRun | null
  /**
   * The operation of the start, which its actions beside the slot act on (`start_actions`: Cancel before its robot starts,
   * those of a start whose answer was lost); null while the click waits for its plan
   */
  readonly operation: RunningOperation | null
  /** A click that waits for the plan of its start, which nothing ran yet of: Escape or a press elsewhere ends it (`cancelLandAsking`) */
  readonly waitsForPlan: boolean
}

/** A click on a start that waits for its plan, then for the session to admit its operation (`beginLandAsking`) */
interface LandAsking {
  readonly mode: SafePushMode
  /** Of this click: its end and its cancel touch only it, never a click after it on the same start */
  readonly id: number
  /** Still waiting for its plan: nothing of the start ran, a cancel ends it */
  readonly waitsForPlan: boolean
}

export interface SafePushState {
  readonly ask: SafePushAsk | null
  /**
   * By `askingKey` of the repository and the subject: a click that waits for the plan of its start, which a switch of
   * the repository keeps to its own
   */
  readonly asking: Readonly<Record<string, LandAsking>>
  /** By operation: how far the push of a start this window runs is, as its channel tells it */
  readonly progress: Readonly<Record<OperationId, TransferProgress>>
}

export const safePushStore = createStore<SafePushState>(() => ({ ask: null, asking: {}, progress: {} }))

// the rows are of another session of the repository: no popover of a start of a branch of the rows before shows on a row
// of the same name, and no click waits for the plan of one there; the progress of a running operation stays its own
onRowsForgotten(() => safePushStore.setState({ ask: null, asking: {} }))

/** The ask of the popover at the slot of `branchName` in `placement`; null when none is open there */
export function useSafePushAsk(branchName: string, placement: SafePushPlacement): SafePushAsk | null {
  return useStore(safePushStore, state => (state.ask?.branchName === branchName && state.ask.placement === placement ? state.ask : null))
}

function askingKey(repositoryPath: string, key: string): string {
  return `${repositoryPath}\n${key}`
}

/** The subject of a start: the branch, or the key of the whole stack of a root (`stackReadinessKey`) */
function landKeyOf(operation: RunningOperation): string | null {
  const { intent } = operation
  if (intent.kind !== "land") {
    return null
  }
  return intent.subject.kind === "branch" ? intent.subject.name : stackReadinessKey(intent.subject.root)
}

/** The operation of the session that starts the subject `key` (a branch, `stack:<root>`) */
function landOperationIn(operations: Readonly<Record<string, RunningOperation>>, key: string): RunningOperation | undefined {
  return Object.values(operations).find(operation => landKeyOf(operation) === key)
}

/** The step of the slot of an operation's step */
function slotStep(step: OperationStep): LandRun["step"] {
  switch (step.kind) {
    case "waitingForLock":
    case "queued":
      return "waiting"
    case "pushing":
      return "pushing"
    case "starting":
    case "writing":
      return "starting"
    default:
      return "checking"
  }
}

/** The virtual branches the operation pushes: the refs it reserves, by their names after `{prefix}/virtual/` */
function pushedBranches(operation: RunningOperation): string[] {
  return operation.resources.flatMap(resource => {
    const at = resource.kind === "ref" ? resource.name.indexOf("/virtual/") : -1
    return resource.kind === "ref" && at !== -1 ? [resource.name.slice(at + "/virtual/".length)] : []
  })
}

/** The start of `key` as the operation of the view and the click have it */
function landRunOf(operation: RunningOperation | undefined, asking: LandAsking | undefined): LandRun | null {
  if (operation !== undefined && operation.intent.kind === "land") {
    const mode = operation.intent.mode === "dryRun" ? "dryRun" : "rebaseAutosquash"
    return {
      mode,
      step: slotStep(operation.step),
      waitingFor: presentOperationLockWait(operation),
      queued: operation.step.kind === "queued" ? operation : null,
      pushes: pushedBranches(operation),
      by: presentOtherProcess(operation),
      operation,
      waitsForPlan: false,
    }
  }
  return asking === undefined
    ? null
    : { mode: asking.mode, step: "checking", waitingFor: null, queued: null, pushes: [], by: null, operation: null, waitsForPlan: asking.waitsForPlan }
}

/** The start of the subject `key` that runs in the selected repository */
export function useLandRun(key: string): LandRun | null {
  const operation = useBranchSyncField("operations", operations => landOperationIn(operations, key))
  const path = useSelectedProjectPath() ?? ""
  const asking = useStore(safePushStore, state => state.asking[askingKey(path, key)])
  return landRunOf(operation, asking)
}

/** The start of the subject `key` that runs in the repository, by default the selected one */
export function getLandRun(key: string, repositoryPath: string = getSelectedRepositoryPath()): LandRun | null {
  return landRunOf(landOperationIn(branchSyncStore.getState().operations, key), safePushStore.getState().asking[askingKey(repositoryPath, key)])
}

/** How far the push of the start `op` this window runs is; null before its channel told it */
export function useLandProgress(op: OperationId | null): TransferProgress | null {
  return useStore(safePushStore, state => (op === null ? null : (state.progress[op] ?? null)))
}

/** Opens the popover of the start; replaces the popover of another start */
export function openSafePushPopover(ask: SafePushAsk): void {
  safePushStore.setState({ ask })
}

/** Closes the popover, of `branchName` only when given (another may have replaced it meanwhile) */
export function closeSafePushPopover(branchName?: string): void {
  const { ask } = safePushStore.getState()
  if (ask !== null && (branchName === undefined || ask.branchName === branchName)) {
    safePushStore.setState({ ask: null })
  }
}

let lastAskingId = 0

/**
 * Marks a click on the start of `key` in `repositoryPath` that waits: for its plan (`waitsForPlan`), which a cancel ends,
 * or for the session to admit the operation it started; its id ends it (`endLandAsking`)
 */
export function beginLandAsking(key: string, mode: SafePushMode, repositoryPath: string, waitsForPlan: boolean): number {
  const id = ++lastAskingId
  safePushStore.setState(state => ({ asking: { ...state.asking, [askingKey(repositoryPath, key)]: { mode, id, waitsForPlan } } }))
  return id
}

/** Ends the click `id` on the start of `key`, never one after it */
export function endLandAsking(key: string, repositoryPath: string, id: number): void {
  const asked = askingKey(repositoryPath, key)
  safePushStore.setState(state => {
    const { [asked]: current, ...rest } = state.asking
    return current?.id === id ? { asking: rest } : state
  })
}

/** Whether the click `id` on the start of `key` still waits: neither ended nor cancelled, nor forgotten with the rows */
export function isLandAsking(key: string, repositoryPath: string, id: number): boolean {
  return safePushStore.getState().asking[askingKey(repositoryPath, key)]?.id === id
}

/** Cancels the click on the start of `key` that waits for its plan (Escape, a press elsewhere): it starts nothing */
export function cancelLandAsking(key: string, repositoryPath: string = getSelectedRepositoryPath()): void {
  const asked = askingKey(repositoryPath, key)
  safePushStore.setState(state => {
    const { [asked]: current, ...rest } = state.asking
    return current?.waitsForPlan === true ? { asking: rest } : state
  })
}

/** Records how far the push of the start `op` is, as its channel tells it; null forgets it once the start ended */
export function setLandProgress(op: OperationId, progress: TransferProgress | null): void {
  safePushStore.setState(state => {
    const { [op]: current, ...rest } = state.progress
    if (progress === null) {
      return current === undefined ? state : { progress: rest }
    }
    return { progress: { ...rest, [op]: progress } }
  })
}
