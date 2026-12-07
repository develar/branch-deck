import { useStore } from "zustand"
import { createStore } from "zustand/vanilla"
import type {
  FactsChanges,
  FactsView,
  Intent,
  News,
  PatronusRobot,
  PullRequestAvailability,
  PullRequestReviewEvent,
  RequestReadingState,
  RequestRow,
  ReviewReadingsView,
  ReviewRequest,
  RunningOperation,
  StackReadingState,
} from "@/lib/bindings"
import { getErrorCode, notifyError } from "@/lib/errors"
import { closeEventToasts, showEventToast, toastKeys } from "@/lib/event-toast"
import { announce } from "@/lib/os-notification"
import { describeRobot, openRobotUrl } from "@/lib/patronus"
import { openPullRequestUrl } from "@/lib/pull-request"
import type { ReviewFeedback, ReviewSource } from "@/lib/pull-request-review"
import { reviewToastActionLabel } from "@/lib/pull-request-review"
import type { ReviewIntent, StackReviewIntent } from "@/lib/review-request-actions"
import { approvedCommitOf } from "@/lib/review-request-actions"
import { FORMAL_APPROVAL_COMMENT, describeNewRequests, describeReview, mergeReviewRequests, reviewRequestKey } from "@/lib/review-requests"
import { showRepository } from "@/lib/show-repository"
import { joinNames } from "@/lib/text"
import { runFailure, runIntent } from "@/model/intents"
import { getRowPart, refreshSessionFacts } from "@/model/store"
import { recordReviewRequest } from "@/stores/activity"
import { branchSyncStore } from "@/stores/branch-sync"
import { watchRobot } from "@/stores/patronus"
import { getSelectedProject, repositoryStore, useSelectedProjectPath } from "@/stores/repository"

/*
 * "Your Turn": the pull requests of others that wait for the user's review in the selected repository
 * (openspec/specs/repository/review-requests/spec.md). The session of the repository lists them (after a sync, on a focus, every
 * five minutes focused or not, by the refresh button: `remote_facts::scheduler`) and tells which are new (its news,
 * `reviewRequested`); the store keeps them as its view has them (`applyReviewRequestsFacts`), with what is the page's:
 * which are unread, the reviews the user submitted from the app, the toasts of the news.
 */

/** The review requests of one repository */
export interface RepositoryReviewRequests {
  /** null until the first answer */
  readonly availability: PullRequestAvailability | null
  /** Waiting the longest first; kept when a refresh fails */
  readonly requests: readonly ReviewRequest[]
  /** The rows of `requests` in their order, a chain of them as one stack (Rust's `RequestRow`s) */
  readonly rows: readonly RequestRow[]
  /** All that wait, also beyond the 50 GitHub returns */
  readonly totalCount: number
  /** `Date.now()` of the last answer with the requests, 0 = never: the age of the rows after a failure */
  readonly checkedAt: number
  /** The refresh button asked, and the answer is not in yet */
  readonly isRefreshing: boolean
  /** `reviewRequestKey`s of the requests that came after the first answer and were not opened yet */
  readonly unread: ReadonlySet<string>
  /** The reviews the user submitted from the app in this session, by pull request number */
  readonly reviewed: Readonly<Record<number, SubmittedReview>>
  /** What each waiting request leaves to read as the session read it ahead (`facts.reviewReadings`), by number */
  readonly readings: ReadonlyMap<number, RequestReadingState>
  /** What each stack leaves to read, by the number of its bottom */
  readonly stackReadings: ReadonlyMap<number, StackReadingState>
}

/** A review the user submitted from the app: the review says it, and keeps the request once it left the list */
export interface SubmittedReview {
  readonly event: PullRequestReviewEvent
  /** The commit the review is on */
  readonly commitId: string
}

/** A write of the user to a pull request on review */
export type ReviewAction = PullRequestReviewEvent | "safePush"

export interface ReviewRequestsState {
  /** By repository path; in memory only, GitHub is asked again after a restart */
  readonly repositories: Readonly<Record<string, RepositoryReviewRequests>>
}

export const reviewRequestsStore = createStore<ReviewRequestsState>(() => ({ repositories: {} }))

const EMPTY: RepositoryReviewRequests = {
  availability: null,
  requests: [],
  rows: [],
  totalCount: 0,
  checkedAt: 0,
  isRefreshing: false,
  unread: new Set(),
  reviewed: {},
  readings: new Map(),
  stackReadings: new Map(),
}

// ---- hooks ----

function useEntry<T>(select: (entry: RepositoryReviewRequests) => T): T {
  const repositoryPath = useSelectedProjectPath() ?? ""
  return useStore(reviewRequestsStore, state => select(state.repositories[repositoryPath] ?? EMPTY))
}

/** The rows of the requests of the selected repository (`RequestRow`), a stack as one; the same array while nothing changed */
export function useReviewRequestRows(): readonly RequestRow[] {
  return useEntry(entry => entry.rows)
}

/** The requests of the selected repository, waiting the longest first; the same array while nothing changed */
export function useReviewRequests(): readonly ReviewRequest[] {
  return useEntry(entry => entry.requests)
}

export function useReviewRequestsAvailability(): PullRequestAvailability | null {
  return useEntry(entry => entry.availability)
}

export function useReviewRequestsTotalCount(): number {
  return useEntry(entry => entry.totalCount)
}

export function useReviewRequestsCheckedAt(): number {
  return useEntry(entry => entry.checkedAt)
}

export function useIsRefreshingReviewRequests(): boolean {
  return useEntry(entry => entry.isRefreshing)
}

export function useUnreadReviewRequests(): ReadonlySet<string> {
  return useEntry(entry => entry.unread)
}

/** What the request `number` of the selected repository leaves to read, read ahead; undefined while nothing is known */
export function useRequestReading(number: number): RequestReadingState | undefined {
  return useEntry(entry => entry.readings.get(number))
}

/** What the stack whose bottom is `bottom` leaves to read, read ahead; undefined while nothing is known */
export function useStackReading(bottom: number): StackReadingState | undefined {
  return useEntry(entry => entry.stackReadings.get(bottom))
}

/** What waits for the user's review, for the badge of the Dock */
export function useReviewRequestCount(): number {
  return useEntry(entry => (entry.availability?.status === "available" || entry.requests.length > 0 ? entry.totalCount : 0))
}

/** What runs for pull request `number` of the selected repository now, if anything */
export function useReviewAction(number: number): ReviewAction | undefined {
  return useStore(branchSyncStore, state => getReviewBusy(state.operations)[number])
}

/**
 * What runs for the pull requests of the repository of the session now, by number: the reviews of the session
 * (`SubmitReview` operations, `RepositoryView.operations`), its Safe Push once the approval is in (or without one)
 */
export function getReviewBusy(operations: Readonly<Record<string, RunningOperation>>): Readonly<Record<number, ReviewAction>> {
  const busy: Record<number, ReviewAction> = {}
  for (const { intent, step } of Object.values(operations)) {
    if (intent.kind === "submitReview") {
      busy[intent.number] = intent.verdict === null || (intent.thenLand && step.kind === "starting") ? "safePush" : intent.verdict
    } else if (intent.kind === "approveStack") {
      // Approve N Pull Requests holds the review of every layer
      for (const layer of intent.layers) {
        busy[layer.number] = "approve"
      }
    }
  }
  return busy
}

/** Whether Approve N Pull Requests of the stack of `top` runs or waits in the session (`ApproveStack`, `RepositoryView.operations`) */
export function isApprovingStack(operations: Readonly<Record<string, RunningOperation>>, top: number): boolean {
  return Object.values(operations).some(({ intent }) => intent.kind === "approveStack" && intent.top === top)
}

// ---- the facts ----

function currentRepositoryPath(): string | null {
  const path = getSelectedProject()?.path ?? ""
  return path === "" ? null : path
}

function update(repositoryPath: string, patch: Partial<RepositoryReviewRequests> | ((entry: RepositoryReviewRequests) => Partial<RepositoryReviewRequests>)): void {
  reviewRequestsStore.setState(state => {
    const entry = state.repositories[repositoryPath] ?? EMPTY
    return { repositories: { ...state.repositories, [repositoryPath]: { ...entry, ...(typeof patch === "function" ? patch(entry) : patch) } } }
  })
}

/**
 * The review requests of the session of `repositoryPath` as its view has them now (`facts.reviewRequests`, with the
 * patch that brought them, `change`; null for a snapshot) and the news of the session the window tells now: the
 * requests a listing added are unread until opened and told once. A row keeps its object where nothing changed, so a
 * poll that brings nothing new re-renders nothing. Nothing is stored for a session GitHub has not answered yet
 */
export function applyReviewRequestsFacts(repositoryPath: string, facts: FactsView, change: FactsChanges | null): void {
  const part = facts.reviewRequests
  const entry = reviewRequestsStore.getState().repositories[repositoryPath]
  if ((change === null || change.reviewRequests != null) && !(entry === undefined && part.head.value === null)) {
    const known = entry ?? EMPTY
    const requests = mergeReviewRequests(known.requests, part.requests)
    const keys = new Set(requests.map(reviewRequestKey))
    const unread = [...known.unread].every(key => keys.has(key)) ? known.unread : new Set([...known.unread].filter(key => keys.has(key)))
    const rows = sameRows(known.rows, part.rows) ? known.rows : part.rows
    update(repositoryPath, { availability: part.head.value, requests, rows, totalCount: part.totalCount, checkedAt: part.checkedAt * 1000, unread })
  }
  const known = reviewRequestsStore.getState().repositories[repositoryPath]
  if ((change === null || change.reviewReadings != null) && known !== undefined) {
    update(repositoryPath, readingsOf(known, facts.reviewReadings))
  }
}

/**
 * The readings of `part` by number, each keeping its object where it did not change, so a row whose reading stayed
 * renders nothing again
 */
function readingsOf(known: RepositoryReviewRequests, part: ReviewReadingsView): Pick<RepositoryReviewRequests, "readings" | "stackReadings"> {
  return {
    readings: keptByKey(
      known.readings,
      part.requests.map(({ number, state }) => [number, state]),
    ),
    stackReadings: keptByKey(
      known.stackReadings,
      part.stacks.map(({ bottom, state }) => [bottom, state]),
    ),
  }
}

/** `entries` as a map, each value the one of `known` where it is the same; `known` itself where nothing changed */
function keptByKey<T>(known: ReadonlyMap<number, T>, entries: readonly (readonly [number, T])[]): ReadonlyMap<number, T> {
  const next = new Map<number, T>()
  let same = known.size === entries.length
  for (const [key, value] of entries) {
    const before = known.get(key)
    const kept = before !== undefined && JSON.stringify(before) === JSON.stringify(value) ? before : value
    same &&= kept === before
    next.set(key, kept)
  }
  return same ? known : next
}

function sameRows(a: readonly RequestRow[], b: readonly RequestRow[]): boolean {
  return a.length === b.length && a.every((row, index) => JSON.stringify(row) === JSON.stringify(b[index]))
}

/**
 * The requests of a review the news of the session name (`reviewRequested`): unread, recorded in Activity, a toast and
 * an OS notification. The main window's alone (`useReviewStatusRefresh`), after the store applied the facts of the same
 * patch (`applyReviewRequestsFacts`)
 */
export function tellReviewRequestNews(repositoryPath: string, news: readonly News[]): void {
  const requested = new Set(news.flatMap(({ event }) => (event.kind === "reviewRequested" ? event.numbers : [])))
  if (requested.size > 0) {
    const requests = (reviewRequestsStore.getState().repositories[repositoryPath] ?? EMPTY).requests.filter(request => requested.has(request.number))
    update(repositoryPath, latest => ({ unread: new Set([...latest.unread, ...requests.map(reviewRequestKey)]) }))
    tellNews(repositoryPath, requests)
  }
}

/**
 * Asks the session of the selected repository to list the review requests again (the refresh button, a review the user
 * submitted, a sign-in), `isRefreshing` until the answer is in the store; never fails: what went wrong is the
 * availability, and the rows stay
 */
export async function refreshReviewRequests(): Promise<void> {
  const repositoryPath = currentRepositoryPath()
  if (repositoryPath === null) {
    return
  }
  update(repositoryPath, { isRefreshing: true })
  try {
    await refreshSessionFacts(repositoryPath, "reviewRequests", "manual")
  } finally {
    update(repositoryPath, { isRefreshing: false })
  }
}

// ---- news ----

/** The requests of `numbers` that still wait for the user's review in the repository: listed, not reviewed */
function waitingRequests(repositoryPath: string, numbers: readonly number[]): ReviewRequest[] {
  const entry = reviewRequestsStore.getState().repositories[repositoryPath] ?? EMPTY
  return numbers.flatMap(number => entry.requests.find(request => request.number === number && entry.reviewed[number] === undefined) ?? [])
}

/**
 * New requests: one toast "alice requested your review" (or "3 reviews requested") with "Review", which opens the first
 * one that still waits; in the background an OS notification and the toast on focus. Each is an Activity entry. The
 * toast of one request is the toast of its pull request (`toastKeys.review`): the review the user submits takes its
 * place; a toast of several closes once none of them waits, and while the main window shows another repository
 */
function tellNews(repositoryPath: string, news: readonly ReviewRequest[]): void {
  const first = news[0]
  if (first === undefined) {
    return
  }
  for (const request of news) {
    recordReviewRequest(repositoryPath, request)
  }
  const { title, description } = describeNewRequests(news)
  const numbers = news.map(request => request.number)
  const key = news.length === 1 ? toastKeys.review(repositoryPath, first.number) : toastKeys.reviewRequests(repositoryPath, numbers)
  announce("reviewRequests", { title, body: description }, () =>
    showEventToast({
      key,
      watch: [reviewRequestsStore, repositoryStore],
      render: () => {
        const [waiting] = waitingRequests(repositoryPath, numbers)
        if (waiting === undefined || currentRepositoryPath() !== repositoryPath) {
          return null
        }
        return {
          type: "info",
          title,
          description,
          action: {
            label: "Review",
            onClick: () => {
              closeEventToasts(key)
              openReviewRequest(repositoryPath, waiting.number)
            },
          },
        }
      },
    }),
  )
}

// ---- the review ----

/**
 * Opens the review of a request of the repository (it must be the selected one) in its window, marking it read.
 * `intent` is the write the row's menu asked for, or "review" (D on the row).
 */
export function openReviewRequest(repositoryPath: string, number: number, intent: ReviewIntent | null = null, source: ReviewSource = "yourTurn"): void {
  if (repositoryPath !== currentRepositoryPath()) {
    return
  }
  const requests = source === "yourTurn" ? (reviewRequestsStore.getState().repositories[repositoryPath] ?? EMPTY).requests : reviewWindow.rowsOf(repositoryPath, source)
  const index = requests.findIndex(it => it.number === number)
  if (index === -1) {
    return
  }
  const request = requests[index]!
  markRead(repositoryPath, request)
  reviewWindow.open(repositoryPath, request, index, intent, source)
}

/**
 * Reviews the stack of requests `numbers` of Your Turn (the bottom first, every layer of its row, also those a filter
 * hides) in one review window (Review Stack); "review" (D on its header) shows its changes at once
 */
export function openReviewStack(repositoryPath: string, numbers: readonly number[], intent: StackReviewIntent | null = null): void {
  if (repositoryPath !== currentRepositoryPath()) {
    return
  }
  const requests = (reviewRequestsStore.getState().repositories[repositoryPath] ?? EMPTY).requests
  const layers = numbers.flatMap(number => requests.find(it => it.number === number) ?? [])
  if (layers.length > 0) {
    reviewWindow.openStack(repositoryPath, layers, intent)
  }
}

/**
 * Opens the pull request on GitHub from the card or the review: it is read then, and the next focus asks GitHub at once
 * (an approved pull request leaves the list)
 */
export function openRequestOnGitHub(request: ReviewRequest, path = ""): void {
  const repositoryPath = currentRepositoryPath()
  if (repositoryPath !== null) {
    markRead(repositoryPath, request)
    void refreshSessionFacts(repositoryPath, "reviewRequests", "afterWrite")
  }
  openPullRequestUrl(`${request.url}${path}`)
}

// ---- reviews ----

/**
 * The feedback of a write asked for in the main window: a toast whose action opens the pull request (it is read then)
 * or the robot, and the error toast
 */
export function mainReviewFeedback(request: ReviewRequest): ReviewFeedback {
  return {
    toast: ({ key, title, description, target }) =>
      showEventToast({
        key,
        render: () => ({
          type: "success",
          title,
          description,
          action: { label: reviewToastActionLabel(target), onClick: () => (target.kind === "robot" ? openRobotUrl(target.url) : openRequestOnGitHub(request)) },
        }),
      }),
    error: notifyError,
  }
}

/** "Cannot approve pull request #123" */
function reviewFailure(event: PullRequestReviewEvent, number: number): string {
  return event === "approve" ? `Cannot approve pull request #${number}` : `Cannot request changes on pull request #${number}`
}

/**
 * Submits a review of the user on `commitId`, the commit the user reviewed (`SubmitReview`, in the session of the
 * repository whose request it is): an approval or a request for changes with `body`. Said by `feedback` (a toast with
 * "Open Pull Request", in the window that asked) and in Activity; the session asks GitHub again at once, so the
 * reviewed request leaves the list (the review keeps it). Resolves to false when GitHub refused (told).
 */
export async function submitReview(
  repositoryPath: string,
  request: ReviewRequest,
  event: PullRequestReviewEvent,
  commitId: string,
  body: string | null = null,
  feedback: ReviewFeedback = mainReviewFeedback(request),
): Promise<boolean> {
  const intent: Intent = { kind: "submitReview", number: request.number, verdict: event, commit: commitId, body, thenLand: false }
  const failure = runFailure(await runIntent(repositoryPath, intent), NO_REVIEW)
  if (failure !== null) {
    feedback.error(reviewFailure(event, request.number), failure)
    return false
  }
  tellReviewed(repositoryPath, request, event, commitId, feedback, body)
  return true
}

/**
 * Formal Approve: approves `commitId` at once with `FORMAL_APPROVAL_COMMENT` (`submitReview`), no review of the changes
 * asked first; the row approves the head GitHub shows, the review window the commit it shows. Its toast and Activity
 * say "Formally approved #123".
 */
export function formalApprove(repositoryPath: string, request: ReviewRequest, commitId: string, feedback: ReviewFeedback = mainReviewFeedback(request)): Promise<boolean> {
  return submitReview(repositoryPath, request, "approve", commitId, FORMAL_APPROVAL_COMMENT, feedback)
}

/** A layer of a stack as the review window shows it: its pull request and the head the window fetched */
export interface ShownLayer {
  readonly request: ReviewRequest
  readonly commit: string
}

/**
 * Approve N Pull Requests of the stack of `top` (`ApproveStack`): every layer of `layers` (the bottom first, as the window
 * shows them) on the head it shows, but those the user approved on it already. GitHub's head of every layer is read
 * first: the layer whose head moved and every layer above it are refused by their numbers, in one error toast, the
 * layers below it approved, in one toast "Approved #301 and #302" of the stack, which opens its top; the toast of the
 * refusal offers Fetch Again (`fetchAgain`), which reads the new commits. Resolves to whether every layer it was asked to
 * approve is approved.
 */
export async function approveStack(repositoryPath: string, top: number, layers: readonly ShownLayer[], feedback: ReviewFeedback, fetchAgain: () => void): Promise<boolean> {
  const intent: Intent = { kind: "approveStack", top, layers: layers.map(({ request, commit }) => ({ number: request.number, commit })) }
  const run = await runIntent(repositoryPath, intent)
  if (run.kind !== "ran") {
    feedback.error(`Cannot approve the stack of #${top}`, runFailure(run, NO_REVIEW))
    return false
  }
  const byNumber = new Map(layers.map(layer => [layer.request.number, layer]))
  const approved: ShownLayer[] = []
  const refused: { readonly number: number; readonly error: unknown }[] = []
  for (const { effect, status } of run.outcome.effects) {
    if (effect.kind !== "submitReview") {
      continue
    }
    const layer = byNumber.get(effect.number)
    if (status.kind === "done" && layer !== undefined) {
      approved.push(layer)
    } else if (status.kind === "failed") {
      refused.push({ number: effect.number, error: status.error })
    } else if (status.kind === "skipped" && status.reason != null) {
      refused.push({ number: effect.number, error: status.reason })
    }
  }
  if (approved.length > 0) {
    tellStackApproved(repositoryPath, top, approved, feedback)
  }
  if (refused.length > 0) {
    const title = `Cannot approve ${joinNames(refused.map(({ number }) => `#${number}`))}`
    // a head that moved since the fetch: the new commits are a fetch away
    if (refused.some(({ error }) => getErrorCode(error) === "plan_changed")) {
      notifyError(title, refused[0]!.error, { children: "Fetch Again", onClick: fetchAgain })
    } else {
      feedback.error(title, refused[0]!.error)
    }
  }
  return refused.length === 0
}

/** The approvals of a stack are in: one toast of the stack, each layer read and reviewed as its own approval would be */
function tellStackApproved(repositoryPath: string, top: number, approved: readonly ShownLayer[], feedback: ReviewFeedback): void {
  const numbers = approved.map(({ request }) => `#${request.number}`)
  const topRequest = approved.find(({ request }) => request.number === top)?.request ?? approved.at(-1)!.request
  feedback.toast({
    key: toastKeys.review(repositoryPath, top),
    title: `Approved ${joinNames(numbers)}`,
    description: approved.length === 1 ? approved[0]!.request.title : `${approved.length} pull requests of the stack`,
    target: { kind: "pullRequest", url: topRequest.url },
  })
  for (const { request } of approved) {
    markRead(repositoryPath, request)
  }
  update(repositoryPath, entry => ({
    reviewed: { ...entry.reviewed, ...Object.fromEntries(approved.map(({ request, commit }) => [request.number, { event: "approve" as const, commitId: commit }])) },
  }))
}

/** The review of the user is in: the next state of the toast of the request, before the request it closes leaves */
function tellReviewed(repositoryPath: string, request: ReviewRequest, event: PullRequestReviewEvent, commitId: string, feedback: ReviewFeedback, body: string | null = null): void {
  const { number } = request
  const title = describeReview(event, number, body)
  feedback.toast({ key: toastKeys.review(repositoryPath, number), title, description: request.title, target: { kind: "pullRequest", url: request.url } })
  markRead(repositoryPath, request)
  update(repositoryPath, entry => ({ reviewed: { ...entry.reviewed, [number]: { event, commitId } } }))
}

/** A review the session has no plan of: never, its plan is the intent's */
const NO_REVIEW = "The repository has no session to review in"

/**
 * Approves `commitId` (unless the user approved it already) and starts a Safe Push of the pull request
 * (`SubmitReview` with `thenLand`): the `/patronus merge` comment, which deletes its branch once merged, only while
 * GitHub shows the approved commit (else refused, and nothing is commented). The 👍 of the bot is the start ("Safe Push
 * started", with the robot when the user's robots list it); a refusal says the bot's reason. The approval is told as
 * soon as it is in, the start in its place. The main window shows the request's repository first (`showRepository`):
 * the robot of the start is watched there. Resolves to whether it started.
 */
export async function approveAndSafePush(
  repositoryPath: string,
  request: ReviewRequest,
  commitId: string,
  feedback: ReviewFeedback = mainReviewFeedback(request),
): Promise<boolean> {
  const { number } = request
  const notShown = repositoryPath === currentRepositoryPath() ? null : await showRepository(repositoryPath)
  if (notShown !== null) {
    feedback.error(SAFE_PUSH_FAILURE, notShown)
    return false
  }
  // Rust knows whether the user approved this commit: then the Safe Push alone is left
  const approved = approvedCommitOf(getRowPart(`pull:${number}`, "actions")) === commitId
  let told = approved
  const tellApproval = () => {
    if (!told) {
      told = true
      tellReviewed(repositoryPath, request, "approve", commitId, feedback)
    }
  }
  const intent: Intent = { kind: "submitReview", number, verdict: approved ? null : "approve", commit: commitId, body: null, thenLand: true }
  // the approval is in once the Safe Push starts: its toast first, the start in its place
  const run = await runIntent(repositoryPath, intent, event => event.kind === "step" && event.step.kind === "starting" && tellApproval())
  const review = run.kind === "ran" ? run.outcome.effects.find(({ effect }) => effect.kind === "submitReview")?.status : undefined
  if (review?.kind === "failed") {
    feedback.error(reviewFailure("approve", number), review.error)
    return false
  }
  if (review?.kind === "done") {
    // a run it joined tells no steps
    tellApproval()
  }
  const failure = runFailure(run, NO_REVIEW)
  if (failure !== null) {
    feedback.error(SAFE_PUSH_FAILURE, failure)
    return false
  }
  const result = run.kind === "ran" && run.outcome.result.kind === "review" ? run.outcome.result : null
  if (result?.comment?.accepted !== true) {
    feedback.error(SAFE_PUSH_FAILURE, `Patronus did not answer the comment within a minute: see pull request #${number}`)
    return false
  }
  tellStarted(repositoryPath, request, result.robot ?? null, feedback)
  return true
}

/** The Safe Push of the reviewed pull request started: the next state of the toast of its approval, one toast of the pull request */
function tellStarted(repositoryPath: string, request: ReviewRequest, robot: PatronusRobot | null, feedback: ReviewFeedback): void {
  const { number } = request
  const title = "Safe Push started"
  const key = toastKeys.review(repositoryPath, number)
  if (robot === null) {
    // the robot is not the user's: the pull request tells how it goes
    feedback.toast({ key, title, description: `#${number} ${request.title}`, target: { kind: "pullRequest", url: request.url } })
    return
  }
  watchRobot(robot, `#${number} ${request.title}`)
  const description = describeRobot(robot)
  feedback.toast({ key, title, description, target: { kind: "robot", url: robot.url } })
}

const SAFE_PUSH_FAILURE = "Cannot start the Safe Push"

/** The request is read: opened in the app or on GitHub */
export function markReviewRequestRead(repositoryPath: string, request: ReviewRequest): void {
  markRead(repositoryPath, request)
}

function markRead(repositoryPath: string, request: ReviewRequest): void {
  const key = reviewRequestKey(request)
  update(repositoryPath, entry => {
    if (!entry.unread.has(key)) {
      return {}
    }
    const unread = new Set(entry.unread)
    unread.delete(key)
    return { unread }
  })
}

// ---- review refs ----

/** The opener of the review of a request as this store sees it; set by the main window (`useReviewRuns`), whose opener imports this store */
export interface ReviewWindowConnection {
  /** Shows the request in the window, opened or reused */
  readonly open: (repositoryPath: string, request: ReviewRequest, index: number, intent: ReviewIntent | null, source: ReviewSource) => void
  /** Shows a stack of requests in the window (Review Stack), its layers the bottom first */
  readonly openStack: (repositoryPath: string, layers: readonly ReviewRequest[], intent: StackReviewIntent | null) => void
  /** The rows of a list other than Your Turn the window walks (Reviews) */
  readonly rowsOf: (repositoryPath: string, source: ReviewSource) => readonly ReviewRequest[]
}

let reviewWindow: ReviewWindowConnection = { open: () => {}, openStack: () => {}, rowsOf: () => [] }

export function connectReviewWindow(connection: ReviewWindowConnection): void {
  reviewWindow = connection
}

/** Forgets the data (tests) */
export function resetReviewRequests(): void {
  reviewRequestsStore.setState({ repositories: {} })
}
