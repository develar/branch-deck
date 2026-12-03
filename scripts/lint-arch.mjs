// The architecture rules of the page that no type checks (`pnpm lint:arch`). The page acts on the code of an error
// (`ApiError.code`, `getErrorCode` of src/lib/errors.ts), never on its words, which the backend may change:
// - `message-control`: the words of an error compared (`===`, `!==`, `==`, `!=`, except with null or undefined),
//   searched (`includes`, `startsWith`, `endsWith`, `match`, `indexOf`, a regex `test`) or switched on. The words are
//   `.message` (also `["message"]`), `getErrorDetails(…)`, `describeError(…)`, `String(error)`, and a name bound to
//   one of them (`const { message } = result.error`, `const text = getErrorDetails(error)`);
//   An `ErrorEvent` of the engine is no error of the app: `event.message === RESIZE_LOOP` of the listener of
//   src/lib/page-errors.ts, which tells a ResizeObserver loop by the only words the engine gives it, passes
//   (`ENGINE_EVENT_MODULE`), that comparison alone;
// - `error-kind`: `CommandErrorKind` or the `kind` of an error (`error.kind`, `result.error.kind`), the type the
//   error had before `ApiError`; the `kind` of a tagged union (a robot's failure, a diff row) is no error;
// - `route-error-code`: a `routeCommandError` of an e2e test without the code its error answers.
// The facts of the remote services are the session's (docs/design/rust-domain-authority.md, "Факты"), asked by its
// scheduler on its clock; no store or hook polls on a timer of its own:
// - `poll-timer`: a `setTimeout` or a `setInterval` in src/stores or src/hooks (their tests aside); a timer of the UI (a
//   debounce, a hover intent, the tick of the relative times) is an entry of ALLOWLIST that says so.
// The rules of the domain are Rust's (`domain-policy`, docs/design/rust-domain-authority.md, s8-policy): the page presents
// what the view decides and decides nothing itself:
// - `rule-module`: a rule module whose rule moved into Rust comes back (`RULE_MODULES`), or src/lib or src/hooks (their
//   tests aside) exports a function or a constant named as a rule: `can…`, `needs…`, `allows…`, `…Blocker`,
//   `…Decision`, `is…Blocked`, or an order of the facts of a row (`…Outranks…`, `…Precedes…`, `…Masks…`: which fact
//   a surface shows is Rust's, `domain_policy::row_status`), or, src/stores too, what landed a subject (`isLanded…`,
//   `…LandingBranchCount`: Rust's `landedStates`, `NextStep.lands`); a formatter (`format…`) words a reason Rust gave and
//   decides nothing;
// - `view-landing-read`: a read of what the Patronus view says landed or holds (`landedBy`, `landedByRobot`, the `rest`,
//   the `hold` and the `push` of its `landing`, of a branch or of a whole stack; the types the page gets have none of
//   them, so this is the second guard) in src (its tests and test-support aside): the view may be of another table,
//   stale while the view of this one is derived; the page reads what Rust decides of the table as it is
//   (`landedStates`, `NextStepView.rest`, `NextStepView.hold`, `NextStep.lands`, `BranchPush.actionBlocker`).
// - `failed-read`: a read of whether the last sync failed a branch (`.hasError`) in src (its tests, test-support and the
//   projection of the view, src/model, aside): what a branch whose sync failed offers is Rust's, its actions, its push
//   and its side stack (`NextStepView.push`); an entry of ALLOWLIST names a layout that reads it.
// The operations are the session's (docs/design/operations.md): Rust admits, joins and queues every one of them and lays
// them over the actions of the view; the page only knows which of its surfaces started one (`src/stores/indicators.ts`):
// - `operations-store`: the deleted registry of the page comes back (`src/stores/operations.ts`), or src/stores or
//   src/lib (their tests aside) exports an admission of its own: `runOperation`, `getOperationBlocker`, `findSame`,
//   `operationItem`, `whenRewritesDone`, `whileSyncing`, `setSessionStep`, or a function that admits, queues or joins
//   an operation (`admit…`, `queue…Operation`, `join…Operation`).
// The main window reads nothing before its subscription (docs/design/rust-domain-authority.md, s13-warm-start): the start
// injects the frame of its session, the view names the prefix, the subscription answers a missing git with its code,
// and the session syncs a repository synced before as it opens:
// - `startup-read`: a command in the start of the main window (`src/main.tsx`, `src/router.ts`) or in the store of the
//   selected repository (`src/stores/repository.ts`) but those the user asks for (`USER_COMMANDS`), a read of the
//   prefix outside the Settings window (`commands.resolveBranchPrefix`), or an open sync of the page
//   (`syncBranches("open")`), in src (its tests aside);
// - `last-sync-read`: a read of `lastSyncTime` in src (its tests and test-support aside) outside what shows "Last
//   synced" (`ConfigurationHeader.tsx`, `RepositorySelector.tsx`) and its schema (`repositoryState.ts`): whether a
//   repository was synced before is the session's (`RepositoryView.synced`: the time of the app or the mark of a sync of
//   `brd`), read from the view; a write of the time (`lastSyncTime: syncedAt` of `recordSynced`) passes.
// The session knows when a table came, the page only guesses it (`ended` of `projectView`, src/model/store.ts: a reload of
// a warm window ends no run there), so nothing of a table is read or settled on that guess: a part of the table comes
// with the view (the plan of the fixups, the unchecked archived branches), a read the table changes keys on
// `commitsRevision`:
// - `run-end-read`: a read of `syncCount` in src (its tests and test-support aside) outside the store that holds it
//   (`src/stores/branch-sync.ts`) and the projection that counts it (`src/model/store.ts`); a count of the runs the
//   window saw end (a mark for E2E, whether any sync ended) is an entry of ALLOWLIST that says so;
// - `projection-read`: a command (`commands.…`) or a call it leaves running (`void …(`) in a projection of the view
//   (a `function project…` of src/model/store.ts): the view is what the projection shows, it asks nothing.
// The page calls the engine only through its intents (docs/design/rust-domain-authority.md, s14-fence); a command of the
// app (`app(…)` of crates/app-api/src/commands.rs) has no plan and one calling module:
// - `intent-call`: an `engine` command of the registry (`commands.execute`, `commands.cancelOperation`) called outside
//   `src/model/intents.ts`, or an `app(…)` command called outside its module of `APP_COMMAND_CALLERS`, in src (its tests
//   aside); an entry of `APP_COMMAND_CALLERS` that names no `app(…)` command or whose module doesn't call it fails too.
// A presenter words what the caller selected of the view (src/presenters):
// - `presenter-state`: a `.getState()` of a store, or an import of a value of a store module (`@/stores/…`,
//   `@/model/store`: its getters read the store, `getRowPart`, `getPullRequest`, `getOperationWords`), in src/presenters
//   (their tests aside): a presenter imports a store for its types only, the caller passes the part it selected.
// A run in the repository of its press (docs/design/rust-domain-authority.md, "Конкурентность"): the key of the selected
// project is read before the run waits for anything, never after the user may have selected another repository:
// - `late-project-read`: a read of the selected project (`getSelectedProject`, `getSelectedRepositoryPath`,
//   `getDiffRepositoryPath`, `getEffectiveBranchPrefix`, `getFullBranchName`, `getFullStackBranchName`,
//   `vcsRequestFactory.`, `repositoryStore.getState()`) after the first `await` of an async function, its operand
//   included, in src (its tests aside): the function captures the key before it.
// The E2E tests poll at the intervals of their own `expect` (docs/design/e2e-testing.md, "Polls and reads"):
// - `e2e-expect`: a file of tests/e2e but `fixtures/base-test.ts` that imports `expect` from "@playwright/test", whose
//   `poll` waits up to a second between its tries; the `expect` of `fixtures/base-test.ts` (or `test-fixtures.ts`) asks
//   every 50 ms.
// A test waits for the answer of an operation, never for its effect by time (docs/contributing/e2e-tests.md, "Wait for the
// state, never for time"):
// - `e2e-remote-poll`: an `expect.poll` of tests/e2e that reads the remote of a repository (`getRemoteBranches`,
//   `getRemotePushes`, `remotePushes`, `pushedBranches`, `revision`), what an operation wrote at a fake (`gitHubWrites`,
//   `gitHubMutations`, a write of `gitHubRequests`, the `starts`, `restarts` or `cancels` of the log of Patronus) or the
//   held answers a request reached (`getArrivedAnswers`): the operation has an answer (`runAndWaitForAnswer(page,
//   "execute", …)`), after which the test reads it once, and a held answer its arrival (`repo.arrival(answer)`, which
//   answers once a request reached it); a poll of a few seconds after the press failed where the operation took longer
//   under load. A write the operation makes while
//   it waits for the test (a start from a pull request reads the reply of the bot on the clock of the session) is an
//   entry of ALLOWLIST with its reason and its `count`.
// - `e2e-list-read-once`: an `expect(await …)` of tests/e2e whose value is a list the page shows, read once: an
//   `evaluateAll`, `allTextContents` or `allInnerTexts` in it, or a call of a function that reads one, of the same file
//   or of tests/e2e/helpers (`listReaders`). The page shows a list once the facts it is of came, which a loaded machine
//   brings seconds after the last state the test waited for (the Landing overview of `land-together.spec.ts` read
//   empty in 20 of 20 runs under load): `await expect.poll(() => read()).toEqual(…)` waits for it.
// The focus is one token, `bd-focus` of src/index.css (docs/design/ui-theme.md, "Focus"), never a look of its own:
// - `focus-ring`: a class of src (its tests aside) whose variants name a focus (`focus:`, `focus-visible:`,
//   `focus-within:`, `group-focus-visible/…:`, `has-[…:focus-visible]:`) and whose utility draws a ring, an outline, a
//   shadow or the ring colour (`ring-3`, `ring-ring/30`, `outline-1`, `shadow-md`, `border-ring`), or the ring colour
//   or a ring offset under any variant (`ring-ring`, `outline-ring/50`, `ring-offset-background`); `outline-none` and
//   `outline-hidden` under a focus take the outline away and pass.
// A path cut from its start is one component, `StartTruncatedText` of src/components/shared (docs/contributing/frontend.md,
// "Paths"): a box of `dir="rtl"` starts its text at its right edge, so a box wider than its path pushed the path to the
// right (the folders of the Files tree, 1.8.0):
// - `rtl-cut`: a `dir` of `"rtl"` or a `direction` of rtl (`direction: "rtl"`, `[direction:rtl]`) in src (its tests
//   aside) outside `StartTruncatedText.tsx`.
// Every `ResizeObserver` of the page is made by `observeSize` (src/lib/observe-size.ts, docs/contributing/frontend.md, "A
// flushSync in the delivery of a ResizeObserver"), which lets an element a change resized in the rendering update of its
// report go, so no observer of ours makes a ResizeObserver loop:
// - `resize-observer`: a `new ResizeObserver` in src (its tests aside) outside `observe-size.ts`.
// The rows the main window shows are of one session of its repository: under the view of another (a slot of a lease
// pool leased again, `installAnother` of src/model/store.ts) a row of the same name is another branch, so what a store
// held of a row goes (`forgetRows`, src/stores/view-rows.ts):
// - `row-store`: a module of src (its tests and test-support aside) that creates a store (`createStore`) and names what
//   identifies a row (`ROW_KEYS`: a branch by its name, the root of a stack, the subject of a landing) without forgetting
//   the rows (`onRowsForgotten`): a confirm, a popover, a form, a dialog or a choice of a row of the rows before would
//   show on the row of the same name and act on what the session before held. A store that only projects the view (its
//   answers come anew with the view of another session), is keyed by what a commit is (a tip, a robot) or holds no row
//   is an entry of ALLOWLIST that says so.
// A component wakes only for what it shows (docs/design/rendering-performance.md, Key Decision 3): the hook of a part of
// a row (`useRowPart`) answers the whole part, a new object with every patch of it, and the next step of every branch
// waits for the landing needs after each sync that moved a tip, then has them, so a row that read the ring of its node
// off the whole step rendered with every such patch (131 of the 141 rows of `perf:table`):
// - `part-field-read`: a field read off the answer of `useRowPart(…)` (`useRowPart(name, "landing")?.node.ring`, an
//   argument of one call deep too: `useRowPart(stackReadinessKey(root), "landing")?.node`) in src (its tests aside);
//   the hook selects it (`useRowPart(name, "landing", step => step?.node.ring ?? false)`, an object of the part kept
//   by `sameJson`). It reads one line at a time and only the inline read: a part kept in a name and read later
//   (`const step = useRowPart(…)`), a call the formatter splits over lines and arguments two calls deep pass it. The
//   guard of what renders is the render counter (`row-renders.spec.ts`, `perf:table`), this rule only of its first
//   cause.
// Scanned: src/**/*.ts(x) and tests/e2e/**/*.ts, comments left out. An exception is an entry of ALLOWLIST with its
// file, its rule and the reason it holds, only of a timer of the UI (`poll-timer`), of a write a test polls
// (`e2e-remote-poll`, with the exact `count` of its findings in the file), of a store of the view (`row-store`) and of
// a count of the runs the window saw end (`run-end-read`; `EXCEPTED_RULES`): every other rule holds without exceptions; an entry that matches nothing fails, so the list never
// outlives its code.
import { globSync, readFileSync } from "node:fs"
import { join } from "node:path"

/** `{ file, rule, reason, count? }`: a finding of `rule` in `file` that holds (`count` of them), and why */
export const ALLOWLIST = [
  { file: "src/hooks/useNow.ts", rule: "poll-timer", reason: "the tick of the relative times and of the time of a running robot: no request" },
  { file: "src/stores/update-project.ts", rule: "poll-timer", reason: "the bar of an Update Project that ended stays for END_HOLD_MS: no request" },
  { file: "src/stores/file-stream.ts", rule: "poll-timer", reason: "the streamed texts of a file are applied in batches of BATCH_MS: a render budget, no request" },
  {
    file: "src/stores/setup.ts",
    rule: "poll-timer",
    reason: "while Settings → Tools shows them, the CLIs of the machine are read every TOOLS_READ_INTERVAL_MS: no fact of a repository's session",
  },
  { file: "src/stores/activity.ts", rule: "poll-timer", reason: "the undo of an Activity entry is offered for UNDO_WINDOW_MS: no request" },
  { file: "src/hooks/useBranchSuggestions.ts", rule: "poll-timer", reason: "the names are suggested once typing rests: a debounce of the input" },
  { file: "src/hooks/useStackPathPointer.ts", rule: "poll-timer", reason: "the hover intent of a stack path: no request" },
  { file: "src/hooks/useRowCardHover.ts", rule: "poll-timer", reason: "the hover intent of the subject of a row opens its card, its leave closes it: no request" },
  { file: "src/hooks/useReviewerSearch.ts", rule: "poll-timer", reason: "the reviewers are searched once typing rests: a debounce of the input" },
  { file: "src/hooks/useCopyToClipboard.ts", rule: "poll-timer", reason: "the Copied state for 2 s: no request" },
  { file: "src/hooks/useCommitDrag.ts", rule: "poll-timer", reason: "the drag image goes once the browser took it: no request" },
  { file: "src/hooks/useAutoUpdate.ts", rule: "poll-timer", reason: "one check for updates shortly after the start of the app, never again by a timer" },
  { file: "src/hooks/useMovePreview.ts", rule: "poll-timer", reason: "the dry run of a move waits for the selection to rest: a debounce" },
  { file: "src/stores/branch-sync.ts", rule: "row-store", reason: "the table of the view: installAnother resets it (resetTable) and projects the view of the other session" },
  { file: "src/stores/archived-branches.ts", rule: "row-store", reason: "the archived branches of the view: installAnother resets them with the table (resetArchivedBranches)" },
  { file: "src/stores/patronus.ts", rule: "row-store", reason: "the Patronus view of the session by repository, which the snapshot of the other session replaces" },
  { file: "src/stores/pull-requests.ts", rule: "row-store", reason: "the pull requests the session lists, which the snapshot of the other session replaces" },
  { file: "src/stores/review-readiness.ts", rule: "row-store", reason: "the readiness the session answers by subject, which the snapshot of the other session replaces" },
  { file: "src/stores/repository.ts", rule: "row-store", reason: "the selected repository and its paths: names a branch only to build its full name, holds no row" },
  {
    file: "src/stores/conflict-fix.ts",
    rule: "row-store",
    reason: "the fix of the conflicts of the commits of the table it was asked for: a fix of other commits is stale by its key",
  },
  {
    file: "src/stores/robot-coverage.ts",
    rule: "row-store",
    reason: "the commit map of a running robot by the robot and the tip it took: what a commit is, the same under any lease",
  },
  { file: "src/hooks/useStackIndependence.ts", rule: "row-store", reason: "a count of resets; the answers are keyed by the branch and its tip, what a commit is" },
  { file: "src/stores/unapplied-branches.ts", rule: "row-store", reason: "the unapplied branches of the view: installAnother resets them with the table (resetUnappliedBranches)" },
  { file: "src/stores/landed.ts", rule: "row-store", reason: "the landed report of the session, which the view of the other session projects anew" },
  { file: "src/stores/review-requests.ts", rule: "row-store", reason: "the review requests the session lists, which the snapshot of the other session replaces" },
  { file: "src/stores/robot-stats.ts", rule: "row-store", reason: "the Safe Push statistics of the repository, of no row" },
  { file: "src/stores/commit-files.ts", rule: "row-store", reason: "the changed files of a commit by its id, what a commit is" },
  { file: "src/stores/activity.ts", rule: "row-store", reason: "the log of what ran in the repository, its entries name branches but are no rows" },
  { file: "src/stores/branch-filter.ts", rule: "row-store", reason: "the text of the filter of the table, of no row" },
  { file: "src/stores/indicators.ts", rule: "row-store", reason: "the surfaces that started an operation of the session, by the operation, which the view of the session ends" },
  { file: "src/stores/update-project.ts", rule: "row-store", reason: "the run of Update Project of the repository, of no row" },
  {
    file: "src/hooks/useBranchSuggestions.ts",
    rule: "row-store",
    reason: "the names suggested for the commits of an inline form, by the commits, what a commit is; the form goes with forgetRows",
  },
  { file: "src/hooks/useSettledLayout.ts", rule: "row-store", reason: "the layouts the page settled, by the key of an element, of no row" },
  { file: "src/components/branch/BranchRow.tsx", rule: "failed-read", reason: "the row of a failed branch opens to the error of its sync: a layout, no action" },
  {
    file: "src/components/repository/SyncButton.tsx",
    rule: "run-end-read",
    reason: "data-sync-count, the mark E2E tests wait on for a run of the window to end: no read of the table",
  },
  {
    file: "src/components/branch/BranchCreator.tsx",
    rule: "run-end-read",
    reason: "hasSyncEnded: whether the window saw any sync end (one git deferred leaves no rows), for its empty states: no read of the table",
  },
  {
    file: "tests/e2e/next-step/next-step.spec.ts",
    rule: "e2e-remote-poll",
    count: 2,
    reason:
      "a start from a pull request comments, then reads the reply of the bot on the clock of the session, which only the test moves: the start answers after that, never by the comment",
  },
  {
    file: "tests/e2e/next-step/facts-without-answer.spec.ts",
    rule: "e2e-remote-poll",
    count: 1,
    reason:
      "a start from a pull request comments, then reads the reply of the bot on the clock of the session, which only the test moves: the start answers after that, never by the comment",
  },
]

const SOURCES = ["src/**/*.{ts,tsx}", "tests/e2e/**/*.ts"]
/**
 * The rules an entry of ALLOWLIST may except: a timer of the UI, which `poll-timer` cannot tell from a poll, and a write a
 * running operation makes while it waits for the test, which `e2e-remote-poll` cannot tell from one after its answer
 */
const EXCEPTED_RULES = new Set(["poll-timer", "e2e-remote-poll", "row-store", "failed-read", "run-end-read"])
/** The rules whose entry of ALLOWLIST names the exact count of its findings in the file */
const COUNTED_RULES = new Set(["e2e-remote-poll"])

/** The rule modules of the page whose rules Rust decides now (`domain-policy`): deleted, they don't come back */
export const RULE_MODULES = ["src/lib/branch-next-step.ts", "src/lib/landing-node.ts", "src/lib/safe-push-decision.ts", "src/hooks/useStatusBadge.ts"]
/** The registry of the operations the page kept until the session admitted every one of them: deleted, it doesn't come back */
export const OPERATIONS_MODULE = "src/stores/operations.ts"
// the export of an admission of the page, its name the group
const ADMISSION_EXPORT =
  /^\s*export\s+(?:async\s+)?(?:function\s*\*?\s*|const\s+|let\s+)(runOperation|getOperationBlocker|findSame|operationItem|whenRewritesDone|whileSyncing|setSessionStep|admit[\w$]*|(?:queue|join)[\w$]*Operation)\b/
/** The sources whose exports an admission name refuses: the stores and the modules of the page, their tests aside */
const ADMITTING = /^src\/(?:stores|lib)\/(?!.*\.test\.tsx?$)/
// the export of a function or a constant named as a rule, its name the group
const RULE_EXPORT =
  /^\s*export\s+(?:async\s+)?(?:function\s*\*?\s*|const\s+|let\s+)((?:can|needs|allows)[A-Z][\w$]*|(?!format)[\w$]*(?:Blocker|Decision)|is[\w$]*Blocked|[\w$]+(?:Outranks|Precedes|Masks)[A-Z][\w$]*)\b/
/** The sources whose exports a rule name refuses: the modules and the hooks of the page, their tests aside */
const RULED = /^src\/(?:lib|hooks)\/(?!.*\.test\.tsx?$)/
// the export of what landed a subject, a rule of Rust's (`landedStates`, `NextStep.lands`), its name the group
const LANDING_EXPORT =
  /^\s*export\s+(?:async\s+)?(?:function\s*\*?\s*|const\s+|let\s+)(isLanded[\w$]*|[\w$]*[Ll]anded(?:Whole|Wholly)[\w$]*|(?!format)[\w$]*(?:Landing|Landed)[\w$]*Count|count[\w$]*(?:Landing|Landed)[\w$]*)\b/
/** The sources whose exports a landing name refuses: the modules, the hooks and the stores of the page, their tests aside */
const LANDING_RULED = /^src\/(?:lib|hooks|stores)\/(?!.*\.test\.tsx?$)/
// a read of what the Patronus view says landed or holds: its `landedBy`, the `rest`, the `hold` and the `push` of the
// `landing` of a branch or of a whole stack
const VIEW_LANDING_READ = /\blandedBy(?:Robot)?\b|\b(?:get|use)(?:Stack|Branch)Landing\([^)]*\)\??\.(?:rest|hold|push)\b|\.landing\??\.(?:rest|hold|push)\b/
/** The sources that may not read it: the page, its tests and test-support aside */
const VIEW_READING = /^src\/(?!test-support\/)(?!.*\.test\.tsx?$)/
// a read of whether the last sync failed a branch
const FAILED_READ = /\.hasError\b/
/** The sources that may not read it: the page, its tests, test-support and the projection of the view aside */
const FAILED_READING = /^src\/(?!test-support\/)(?!model\/)(?!.*\.test\.tsx?$)/

/** The start of the main window and the store of the selected repository: they ask no command at start */
export const STARTUP_MODULES = ["src/main.tsx", "src/router.ts", "src/stores/repository.ts"]
/** The commands of `STARTUP_MODULES` that the user asks for (Browse), never asked at start */
const USER_COMMANDS = new Set(["browseRepository"])
const COMMAND_CALL = /\bcommands\.([\w$]+)/g
// the reads the start of the page made before its subscription, deleted in s13: the prefix (only Settings reads it,
// the view names it for the main window) and the open sync (the session runs it as it opens)
const PREFIX_READ = /\bcommands\.resolveBranchPrefix\b/
const OPEN_SYNC = /\bsyncBranches\(\s*(["'`])open\1/
/** The sources whose start a read refuses: the page, its tests aside */
const STARTING = /^src\/(?!.*\.test\.tsx?$)/
/** The window that reads the prefix of its own: Settings */
const SETTINGS = /^src\/components\/settings\//
// a read of when the app last synced a repository: its name anywhere but as the key of an object it writes, the
// name alone after the start of the object, a comma or the start of the line and before a colon (`lastSyncTime:
// syncedAt`; the branch of a ternary, `a ? state.lastSyncTime : 0`, is a read), or a destructuring that renames it
const LAST_SYNC = /\blastSyncTime\b/g
const LAST_SYNC_RENAMED = /\{[^}=]*\blastSyncTime\s*:[^}]*\}\s*=/
function lastSyncRead(line) {
  if (LAST_SYNC_RENAMED.test(line)) {
    return true
  }
  return [...line.matchAll(LAST_SYNC)].some(found => !(/(?:^|[{,])\s*$/.test(line.slice(0, found.index)) && /^\s*:/.test(line.slice(found.index + found[0].length))))
}
/** The sources that may not read it: the page, its tests, test-support and what shows "Last synced" aside */
const SYNC_DECIDING =
  /^src\/(?!test-support\/)(?!components\/repository\/(?:ConfigurationHeader|RepositorySelector)\.tsx$)(?!stores\/settings\/repositoryState\.ts$)(?!.*\.test\.tsx?$)/

// a read of the count of the runs the window saw end, its guess of when a table came
const RUN_END_READ = /\bsyncCount\b/
/** The sources that may not read it: the page, its tests, test-support, the store that holds it and the projection aside */
const RUN_END_READING = /^src\/(?!test-support\/)(?!stores\/branch-sync\.ts$)(?!model\/store\.ts$)(?!.*\.test\.tsx?$)/
/** The module whose projections of the view (`function project…`) ask nothing */
export const PROJECTION_MODULE = "src/model/store.ts"
const PROJECTION = /^(?:export\s+)?function\s+project[A-Z][\w$]*\s*\(/gm
// a command, or a call left running (`void read(…)`), in a projection
const PROJECTION_READ = /\bcommands\s*\.\s*[\w$]+|\bvoid\s+[\w$.]+\s*\(/g

/** The indexes of the reads in the projections of the view in `code`: from a `function project…` to its closing line */
function projectionReads(code) {
  const reads = []
  for (const found of code.matchAll(PROJECTION)) {
    const end = code.indexOf("\n}", found.index)
    const body = code.slice(found.index, end === -1 ? code.length : end)
    for (const read of body.matchAll(PROJECTION_READ)) {
      reads.push(found.index + read.index)
    }
  }
  return reads
}

/** The module of the page that calls the engine (`engine` of the registry): the intents of a repository */
export const INTENTS_MODULE = "src/model/intents.ts"
/** The one module of the page that calls each `app(…)` command of the registry (crates/app-api/src/commands.rs) */
export const APP_COMMAND_CALLERS = {
  cancel_symbol_search: "src/hooks/useSymbolNavigation.ts",
  cancel_conflict_fix: "src/stores/conflict-fix.ts",
  set_window_focus: "src/model/store.ts",
  sync: "src/model/store.ts",
  link_pull_request: "src/stores/reviews.ts",
  unlink_pull_request: "src/stores/reviews.ts",
  mark_branch_reviewed: "src/lib/review-plan.ts",
  sign_in: "src/lib/sign-in-run.ts",
  cancel_sign_in: "src/lib/sign-in-run.ts",
  sign_out: "src/lib/sign-in-run.ts",
  record_activity: "src/stores/activity.ts",
  clear_activity: "src/stores/activity.ts",
  set_setting: "src/stores/settings/persistent-store.ts",
  set_repository_config: "src/hooks/useConfigWrite.ts",
  set_companion: "src/hooks/useConfigWrite.ts",
  add_companion: "src/hooks/useConfigWrite.ts",
  unlink_primary: "src/hooks/useConfigWrite.ts",
  claim_news: "src/lib/os-notification.ts",
  open_sub_window: "src/lib/window-management.ts",
  sub_window_loaded: "src/lib/sub-window.ts",
  sub_window_drawn: "src/lib/sub-window.ts",
  sub_window_ready: "src/lib/sub-window.ts",
  show_window_menu: "src/lib/title-bar-mouse.ts",
  browse_repository: "src/stores/repository.ts",
  set_auto_sync_menu_checked: "src/hooks/useMenuSync.ts",
  set_unattended_menu_checked: "src/hooks/useMenuSync.ts",
  restart_app: "src/lib/restart.ts",
  check_for_updates: "src/hooks/useAutoUpdate.ts",
  install_update: "src/hooks/useAutoUpdate.ts",
  install_agent_cli: "src/hooks/useInstallAgentCli.ts",
  set_unattended_mode: "src/lib/unattended.ts",
  install_ide_app: "src/hooks/useInstallAgentCli.ts",
  remove_ide_app: "src/hooks/useInstallAgentCli.ts",
  trim_pools: "src/hooks/useTrimPools.ts",
  air_open_draft: "src/lib/air-launch.ts",
  run_cli_tool_action: "src/stores/cli-tools.ts",
  cancel_cli_tool_action: "src/stores/cli-tools.ts",
}
/** The table of the registry (`commands_json_test.rs` writes it from `COMMANDS`): the class of each command */
const REGISTRY = "crates/app-api/commands.json"
/** The sources whose calls of the registry the classes refuse: the page, its tests aside */
const CALLING = /^src\/(?!.*\.test\.tsx?$)/
// a call of a command of the bindings, across lines as Oxfmt breaks a chain (`commands\n  .setRepositoryConfig(…)`)
const BINDING_CALL = /\bcommands\s*\.\s*([\w$]+)/g

/** The commands of the registry at `root` by the name the bindings give them (`signIn`): `{ name, class }` */
export function readRegistry(root) {
  let table
  try {
    table = JSON.parse(readFileSync(join(root, REGISTRY), "utf8"))
  } catch {
    return new Map()
  }
  return new Map(table.map(command => [command.name.replace(/_([a-z0-9])/g, (_, letter) => letter.toUpperCase()), { name: command.name, class: command.class }]))
}

/** The calls of the commands of `registry` in `text`: `{ command, line }`, the command as the registry names it */
function registryCalls(text, registry) {
  return [...text.matchAll(BINDING_CALL)].flatMap(call => {
    const command = registry.get(call[1])
    return command === undefined ? [] : [{ command, line: text.slice(0, call.index + call[0].length).split("\n").length }]
  })
}

/** The sources whose presenters word what the caller selected: src/presenters, their tests aside */
const PRESENTING = /^src\/presenters\/(?!.*\.test\.tsx?$)/
const STATE_READ = /\.getState\s*\(/
// an import of a value of a store module, over lines: its getters read the store; `import type` reads nothing
const STORE_IMPORT = /(?<![\w$])import\s+(?!type\s)[^;"'`]*?\bfrom\s*["'](?:@\/stores\/[^"']+|@\/model\/store)["']/g

/** The sources whose runs read the selected project before they wait: the page, its tests aside */
const RUNNING = /^src\/(?!.*\.test\.tsx?$)/
// a read of the selected project, of its path, its prefix, the full names of its branches or its requests
const PROJECT_READ =
  /(?<![\w$])(?:getSelectedProject|getSelectedRepositoryPath|getDiffRepositoryPath|getEffectiveBranchPrefix|getFullBranchName|getFullStackBranchName)\s*\(|(?<![\w$])vcsRequestFactory\s*\.|(?<![\w$])repositoryStore\s*\.\s*getState\s*\(/g
// a token of an async function: `async function`, `async (…) =>`, `async x =>`, `async method(…) {`
const ASYNC = /(?<![\w$.])async(?![\w$])/g
const AWAIT = /(?<![\w$.])await(?![\w$])/g

/** `text` with the contents of its quoted strings blanked (a template keeps its code), so a brace or a word in one counts for nothing */
function withoutStrings(text) {
  return text.replace(/"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'/g, quoted => quoted[0] + " ".repeat(quoted.length - 2) + quoted[0])
}

const OPENING = { "(": ")", "[": "]", "{": "}", "<": ">" }

/** The index after the bracket that closes the one at `open` (`(`, `[`, `{`, `<`), or -1 */
function afterClosing(code, open) {
  const close = OPENING[code[open]]
  let depth = 0
  for (let index = open; index < code.length; index++) {
    if (code[index] === "=" && code[index + 1] === ">") {
      index++
    } else if (code[index] === code[open]) {
      depth++
    } else if (code[index] === close && --depth === 0) {
      return index + 1
    }
  }
  return -1
}

function skipSpace(code, index) {
  while (index < code.length && /\s/.test(code[index])) {
    index++
  }
  return index
}

/** The body `{ start, end }` of the block at `open` (`{`): the text between its braces */
function blockAt(code, open) {
  const end = afterClosing(code, open)
  return end === -1 ? null : { start: open + 1, end: end - 1 }
}

/** The body of an arrow whose `=>` ends at `index`: its block, else its expression up to where it ends */
function arrowBody(code, index) {
  const start = skipSpace(code, index)
  if (code[start] === "{") {
    return blockAt(code, start)
  }
  let depth = 0
  for (let at = start; at < code.length; at++) {
    const char = code[at]
    if ("([{".includes(char)) {
      depth++
    } else if (")]}".includes(char) && --depth < 0) {
      return { start, end: at }
    } else if (depth === 0 && (char === "," || char === ";")) {
      return { start, end: at }
    } else if (depth === 0 && char === "\n") {
      // a line of its own ends the expression, one that goes on (`.then(…)`, `?? x`, an operator at the end) doesn't
      const next = code[skipSpace(code, at)] ?? ""
      const last = code.slice(start, at).trimEnd().at(-1) ?? ""
      if (!".?:&|+-*/%=<>".includes(next) && !"=>&|+-*/%?:(,".includes(last)) {
        return { start, end: at }
      }
    }
  }
  return { start, end: code.length }
}

/** The body after the parameters of a function that end at `index`: past its return type to its `{` (`arrow`: to `=>`) */
function bodyAfterParameters(code, index, arrow) {
  let at = skipSpace(code, index)
  if (code[at] !== ":") {
    return arrow ? (code.startsWith("=>", at) ? arrowBody(code, at + 2) : null) : code[at] === "{" ? blockAt(code, at) : null
  }
  let depth = 0
  for (at++; at < code.length; at++) {
    if (depth === 0 && arrow && code.startsWith("=>", at)) {
      return arrowBody(code, at + 2)
    }
    if (depth === 0 && !arrow && code[at] === "{") {
      return blockAt(code, at)
    }
    if (code.startsWith("=>", at)) {
      at++
    } else if ("([{<".includes(code[at])) {
      depth++
    } else if (")]}>".includes(code[at]) && --depth < 0) {
      return null
    }
  }
  return null
}

/** The body of the async function whose `async` ends at `index`, or null when no function follows */
function asyncBodyAfter(code, index) {
  let at = skipSpace(code, index)
  let arrow = true
  if (/^function(?![\w$])/.test(code.slice(at, at + 9))) {
    arrow = false
    at = skipSpace(code, at + "function".length)
    at = code[at] === "*" ? skipSpace(code, at + 1) : at
    at = skipSpace(code, at + (/^[\w$]*/.exec(code.slice(at))?.[0].length ?? 0))
  } else {
    const name = /^[\w$]+/.exec(code.slice(at))?.[0]
    if (name !== undefined) {
      const after = skipSpace(code, at + name.length)
      if (code.startsWith("=>", after)) {
        return arrowBody(code, after + 2)
      }
      // a method: `async load(…) {`
      arrow = false
      at = after
    }
  }
  if (code[at] === "<") {
    at = skipSpace(code, afterClosing(code, at))
  }
  if (code[at] !== "(") {
    return null
  }
  const parameters = afterClosing(code, at)
  return parameters === -1 ? null : bodyAfterParameters(code, parameters, arrow)
}

/** The indexes in `code` of the reads of the selected project after the first `await` of an async function */
function lateProjectReads(code) {
  const bodies = [...code.matchAll(ASYNC)].flatMap(token => asyncBodyAfter(code, token.index + token[0].length) ?? [])
  const reads = new Set()
  for (const body of bodies) {
    const nested = bodies.filter(other => other !== body && other.start >= body.start && other.end <= body.end)
    const text = code.slice(0, body.end)
    AWAIT.lastIndex = body.start
    let first = AWAIT.exec(text)
    while (first !== null && nested.some(other => first.index >= other.start && first.index < other.end)) {
      first = AWAIT.exec(text)
    }
    if (first === null) {
      continue
    }
    for (const read of text.slice(first.index).matchAll(PROJECT_READ)) {
      reads.add(first.index + read.index)
    }
  }
  return [...reads].toSorted((a, b) => a - b)
}

// the words of an error: the whole receiver of `.message` (`result.error.message`), so `typeof error.message ===
// "string"` is a check of the type; the helpers that answer the message; an error as a string
const WORDS = [
  String.raw`(?<![\w$.?])[\w$][\w$.?]*\.message\b(?!\s*\()`,
  String.raw`(?<![\w$.])(?:getErrorDetails|describeError)\([^()]*\)`,
  String.raw`(?<![\w$.])String\(\s*[\w$.?]*(?:[eE]rror|\berr|\be|[fF]ailure|[rR]ejection|[rR]eason|[cC]ause)\s*\)`,
]
const SEARCH = String.raw`\??\.(?:includes|startsWith|endsWith|match|matchAll|indexOf|lastIndexOf|search)\(`
// a name bound to the words: `const { message } = result.error`, `const { message: text } = error`, `const text =
// error.message`, `const text = getErrorDetails(error)`
const DESTRUCTURED = /\{([^{}]*)\}(?=[\s}\]]*=(?![=>]))/g
const ASSIGNED = new RegExp(String.raw`\b(?:const|let|var)\s+([\w$]+)\s*(?::[^=]+)?=\s*(?:${WORDS.join("|")})\s*(?:[;\n]|$)`, "g")
// a type of a destructured field (`{ message: string }`), never a name
const TYPE_NAMES = new Set(["string", "number", "boolean", "unknown", "any", "never"])
const ERROR_KIND = /\bCommandErrorKind\b|\b(?:error|err|apiError|rejection)\??\.kind\b|\.error\??\.kind\b/
const ROUTE_ERROR = /\brouteCommandError\(/g
const EXPECTING = /^tests\/e2e\/(?!fixtures\/base-test\.ts$)/
const PLAYWRIGHT_EXPECT = /(?<![\w$])import\s+\{[^}]*(?<![\w$])expect(?![\w$])[^}]*\}\s*from\s*["']@playwright\/test["']/g
const TIMER = /(?<![\w$])(?:window\.)?set(?:Timeout|Interval)\(/
/** A poll of the `expect` of a test, `expect.poll(` or `expect` and `.poll(` on the next line */
const POLL = /(?<![\w$])expect\s*\.\s*poll\s*\(/g
/** The reads of the remote of a repository and of what an operation wrote at a fake, in the callback of a poll */
const REMOTE_READ =
  /(?<![\w$])(?:getRemoteBranches|getRemotePushes|remotePushes|pushedBranches|revision|gitHubWrites|gitHubMutations|getArrivedAnswers)\s*\(|(?<![\w$])gitHubRequests\s*\([^,()]+,\s*["'](?:POST|PATCH|PUT|DELETE)["']|\)\s*\.\s*(?:starts|restarts|cancels)(?![\w$])/
/** A read of a list the page shows, of every element of a locator */
const LIST_READ = /\.\s*(?:evaluateAll|allTextContents|allInnerTexts)\s*\(/
/** An `expect` whose value is awaited at once: what it asserts is read once */
const EXPECT_AWAITED = /(?<![\w$.])expect\s*\(\s*await\s/g
/** The declaration of a function, its name the first group */
const FUNCTION_DECLARED = /(?<![\w$])function\s+([\w$]+)\s*\(/g

/**
 * The names of the functions of `text` (without comments) whose body reads a list the page shows (`LIST_READ`), so that
 * an `expect(await name(…))` reads it once
 */
export function listReaders(text) {
  const names = new Set()
  for (const declared of text.matchAll(FUNCTION_DECLARED)) {
    const open = text.indexOf("{", declared.index + declared[0].length + argumentsAt(text, declared.index + declared[0].length - 1).length)
    let depth = 0
    for (let index = open; index !== -1 && index < text.length; index++) {
      if (text[index] === "{") {
        depth++
      } else if (text[index] === "}" && --depth === 0) {
        if (LIST_READ.test(text.slice(open, index))) {
          names.add(declared[1])
        }
        break
      }
    }
  }
  return names
}

/** The sources whose timers are polls unless they say otherwise: the stores and the hooks, their tests aside */
const TIMED = /^src\/(?:stores|hooks)\/(?!.*\.test\.tsx?$)/

/** The sources whose classes draw the focus only through the token: the page, its tests aside */
const FOCUSING = /^src\/(?!.*\.test\.tsx?$)/
/** A class: the text between spaces and quotes, `focus-visible:ring-3`, `has-[[data-slot=x]:focus-visible]:ring-3` */
const CLASS_TOKEN = /[^\s"'`{}(),;]+/g
/** A utility that draws a focus of its own under a focus variant: a ring, an outline, a shadow, a border of the ring colour */
const FOCUS_DRAWING = /^-?(?:ring|inset-ring|outline|shadow)(?:-|$)|^border(?:-[trblxyse])?-ring(?:\/|$)/
/** The utilities that take the outline away: what a control inside a group that draws the focus uses */
const FOCUS_REMOVING = /^outline-(?:none|hidden)$/
/** The ring colour or a ring offset under any variant: the colour of the focus is the token's */
const RING_COLOUR = /^(?:ring|inset-ring|outline|border(?:-[trblxyse])?|bg|text|shadow|decoration|fill|stroke)-ring(?:\/|$)|^ring-offset-/

/** The module whose listener reads the words of an `ErrorEvent` of the engine (`message-control`) */
export const ENGINE_EVENT_MODULE = "src/lib/page-errors.ts"
/** The one comparison of the words of an engine's `ErrorEvent` in its listener: with the words of a loop */
const ENGINE_EVENT_COMPARISON = /\bevent\.message === RESIZE_LOOP\b/g

/** The one module that makes a `ResizeObserver` of the page */
export const SIZE_OBSERVER_MODULE = "src/lib/observe-size.ts"
/** A `ResizeObserver` made: `new ResizeObserver(`, `new window.ResizeObserver(` */
const NEW_RESIZE_OBSERVER = /\bnew\s+(?:(?:window|globalThis)\.)?ResizeObserver\b/

/** The sources whose paths are cut from their start only by `StartTruncatedText`: the page, its tests aside */
const CUTTING = /^src\/(?!.*\.test\.tsx?$)/
/** The one component that sets the direction of a path */
export const START_TRUNCATED_MODULE = "src/components/shared/StartTruncatedText.tsx"
/** The modules whose stores `row-store` reads: the page, its tests and test-support aside */
const ROW_HOLDING = /^src\/(?!test-support\/)(?!.*\.test\.tsx?$)/
// a store created (`createStore` of zustand), a branch named, and the forget of the rows
const STORE_CREATED = /(?<![\w$.])createStore\s*(?:<[^(]*>)?\s*\(/
// what identifies a row of the branch table: a branch (`branchName`, `branch`, the `name` of a row or a tip), the root
// of a stack (`root`, `stackRoot`), the subject of a landing (`subject`), a key of a row (`branchKey`, `rowKey`)
const ROW_KEYS = /(?<![\w$])(?:branchName|branch|name|root|stackRoot|subject|branchKey|rowKey)(?![\w$])/
const ROWS_FORGOTTEN = /(?<![\w$.])onRowsForgotten\s*\(/
/** The sources whose components read the parts of the rows by `useRowPart`: the page, its tests aside */
const PART_READING = /^src\/(?!.*\.test\.tsx?$)/
/**
 * A field read off the whole part `useRowPart(…)` answers, its arguments one call deep at most: `useRowPart(name,
 * "landing")?.node`, `useRowPart(name, "actions").find`, `useRowPart(stackReadinessKey(root), "landing")?.node`
 */
const PART_FIELD_READ = /(?<![\w$.])useRowPart\s*\((?:[^()]|\([^()]*\))*\)\s*\??\./
/** A direction of rtl: `dir="rtl"`, `dir={wide ? "rtl" : undefined}`, `direction: "rtl"`, `[direction:rtl]` */
const RTL = /\bdir\s*=\s*(?:["'`]rtl["'`]|\{[^}\n]*["'`]rtl["'`])|\bdirection\s*:\s*["'`]?rtl\b|\[direction:rtl\]/

/** The variants and the utility of a class, split at the colons outside its brackets: `has-[a:b]:c` is `has-[a:b]`, `c` */
function classParts(token) {
  const parts = []
  let depth = 0
  let start = 0
  for (let index = 0; index < token.length; index++) {
    const char = token[index]
    if (char === "[") {
      depth++
    } else if (char === "]") {
      depth--
    } else if (char === ":" && depth === 0) {
      parts.push(token.slice(start, index))
      start = index + 1
    }
  }
  parts.push(token.slice(start))
  return parts
}

/** Whether a class draws a focus of its own instead of the token (`focus-ring`) */
function ownFocus(token) {
  const parts = classParts(token)
  const utility = parts.pop().replace(/^!|!$/g, "")
  if (utility === "" || utility.startsWith("[")) {
    return false
  }
  if (RING_COLOUR.test(utility)) {
    return true
  }
  return parts.some(variant => variant.includes("focus")) && FOCUS_DRAWING.test(utility) && !FOCUS_REMOVING.test(utility)
}

/** The text of a source without its comments: a line or block comment becomes spaces, so columns and lines stay */
function withoutComments(text) {
  return text.replace(/\/\*[\s\S]*?\*\/|(?<![:"'`\w])\/\/[^\n]*/g, comment => comment.replace(/[^\n]/g, " "))
}

/** The arguments of the call whose `(` is at `open`: the text up to its closing parenthesis */
function argumentsAt(text, open) {
  let depth = 0
  for (let index = open; index < text.length; index++) {
    if (text[index] === "(") {
      depth++
    } else if (text[index] === ")" && --depth === 0) {
      return text.slice(open + 1, index)
    }
  }
  return text.slice(open + 1)
}

/** The names `text` binds to the words of an error, as alternatives of a pattern */
function wordNames(text) {
  const names = new Set()
  for (const [, fields] of text.matchAll(DESTRUCTURED)) {
    const field = /(?:^|,)\s*message\s*(?::\s*([\w$]+))?\s*(?:=[^,]*)?(?:,|$)/.exec(fields)
    if (field !== null && !TYPE_NAMES.has(field[1] ?? "")) {
      names.add(field[1] ?? "message")
    }
  }
  for (const [, name] of text.matchAll(ASSIGNED)) {
    names.add(name)
  }
  return [...names].map(name => String.raw`(?<![\w$.?])${name.replaceAll("$", "\\$")}\b(?!\s*[(:])`)
}

/** The pattern of a branch on the words of an error, in `text`: the words compared, searched, tested or switched on */
function messageControl(text) {
  const words = `(?:${[...WORDS, ...wordNames(text)].join("|")})`
  const notNull = String.raw`(?!\s*(?:null|undefined)\b)`
  return new RegExp(
    [
      String.raw`(?<!typeof\s+)${words}\s*[!=]=?=(?!=)\s*${notNull}`,
      String.raw`(?<![!=<>])[!=]=?=\s*${words}(?!\s*[(.\w])`,
      `${words}${SEARCH}`,
      String.raw`\.test\(\s*${words}\s*\)`,
      String.raw`\bswitch\s*\(\s*${words}\s*\)`,
    ].join("|"),
  )
}

/** `error["message"]` as `error.message`, so one pattern reads both */
function withDotMessage(text) {
  return text.replace(/(\?\.)?\[\s*(["'`])message\2\s*\]/g, (_, optional) => (optional === undefined ? ".message" : "?.message"))
}

/** Whether `line` of `file` reads at the start of the main window: a command of its start, the prefix, an open sync */
function startupRead(file, line) {
  if (STARTUP_MODULES.includes(file) && [...line.matchAll(COMMAND_CALL)].some(([, command]) => !USER_COMMANDS.has(command))) {
    return true
  }
  return (!SETTINGS.test(file) && PREFIX_READ.test(line)) || OPEN_SYNC.test(line)
}

/** The registry of this repository: the default of `findProblems` */
const OWN_REGISTRY = readRegistry(join(import.meta.dirname, ".."))

/** Whether `file` may call `command` of the registry (`{ name, class }`): the engine from the intents, a command of the app from its module */
function callAllowed(file, command, callers) {
  switch (command.class) {
    case "engine":
      return file === INTENTS_MODULE
    case "app":
      return callers[command.name] === file
    default:
      return true
  }
}

/**
 * The findings of one source: `{ file, line, rule, text }`; `registry` (`readRegistry`) and `callers`
 * (`APP_COMMAND_CALLERS`) say who calls a command
 */
export function findProblems(file, source, { registry = OWN_REGISTRY, callers = APP_COMMAND_CALLERS, readers = new Set() } = {}) {
  const text = withDotMessage(withoutComments(source))
  const lines = text.split("\n")
  const sourceLines = source.split("\n")
  const problems = []
  const controlled = messageControl(text)
  if (RULE_MODULES.includes(file)) {
    problems.push({ file, line: 1, rule: "rule-module", text: "a rule module whose rule Rust decides (domain-policy)" })
  }
  if (file === OPERATIONS_MODULE) {
    problems.push({ file, line: 1, rule: "operations-store", text: "the registry of the page: the session admits every operation (RepositoryView.operations)" })
  }
  lines.forEach((line, index) => {
    const at = { file, line: index + 1, text: source.split("\n")[index].trim() }
    if (controlled.test(file === ENGINE_EVENT_MODULE ? line.replace(ENGINE_EVENT_COMPARISON, "") : line)) {
      problems.push({ ...at, rule: "message-control" })
    }
    if (ERROR_KIND.test(line)) {
      problems.push({ ...at, rule: "error-kind" })
    }
    if (TIMED.test(file) && TIMER.test(line)) {
      problems.push({ ...at, rule: "poll-timer" })
    }
    if (RULED.test(file) && RULE_EXPORT.test(line)) {
      problems.push({ ...at, rule: "rule-module" })
    }
    if (LANDING_RULED.test(file) && LANDING_EXPORT.test(line)) {
      problems.push({ ...at, rule: "rule-module" })
    }
    if (VIEW_READING.test(file) && VIEW_LANDING_READ.test(line)) {
      problems.push({ ...at, rule: "view-landing-read" })
    }
    if (FAILED_READING.test(file) && FAILED_READ.test(line)) {
      problems.push({ ...at, rule: "failed-read" })
    }
    if (ADMITTING.test(file) && ADMISSION_EXPORT.test(line)) {
      problems.push({ ...at, rule: "operations-store" })
    }
    if (STARTING.test(file) && startupRead(file, line)) {
      problems.push({ ...at, rule: "startup-read" })
    }
    if (SYNC_DECIDING.test(file) && lastSyncRead(line)) {
      problems.push({ ...at, rule: "last-sync-read" })
    }
    if (RUN_END_READING.test(file) && RUN_END_READ.test(line)) {
      problems.push({ ...at, rule: "run-end-read" })
    }
    if (PRESENTING.test(file) && STATE_READ.test(line)) {
      problems.push({ ...at, rule: "presenter-state" })
    }
    if (FOCUSING.test(file) && (line.match(CLASS_TOKEN) ?? []).some(ownFocus)) {
      problems.push({ ...at, rule: "focus-ring" })
    }
    if (CUTTING.test(file) && file !== START_TRUNCATED_MODULE && RTL.test(line)) {
      problems.push({ ...at, rule: "rtl-cut" })
    }
    if (CUTTING.test(file) && file !== SIZE_OBSERVER_MODULE && NEW_RESIZE_OBSERVER.test(line)) {
      problems.push({ ...at, rule: "resize-observer" })
    }
    if (PART_READING.test(file) && PART_FIELD_READ.test(line)) {
      problems.push({ ...at, rule: "part-field-read" })
    }
  })
  if (ROW_HOLDING.test(file) && ROW_KEYS.test(text) && !ROWS_FORGOTTEN.test(text)) {
    const created = STORE_CREATED.exec(text)
    if (created !== null) {
      const line = text.slice(0, created.index).split("\n").length
      problems.push({ file, line, rule: "row-store", text: sourceLines[line - 1].trim() })
    }
  }
  if (PRESENTING.test(file)) {
    for (const found of text.matchAll(STORE_IMPORT)) {
      const line = text.slice(0, found.index).split("\n").length
      problems.push({ file, line, rule: "presenter-state", text: sourceLines[line - 1].trim() })
    }
  }
  if (CALLING.test(file)) {
    for (const { command, line } of registryCalls(withoutStrings(text), registry)) {
      if (!callAllowed(file, command, callers)) {
        problems.push({ file, line, rule: "intent-call", text: sourceLines[line - 1].trim() })
      }
    }
  }
  if (RUNNING.test(file)) {
    const code = withoutStrings(text)
    for (const index of lateProjectReads(code)) {
      const line = code.slice(0, index).split("\n").length
      problems.push({ file, line, rule: "late-project-read", text: sourceLines[line - 1].trim() })
    }
  }
  if (file === PROJECTION_MODULE) {
    const code = withoutStrings(text)
    for (const index of projectionReads(code)) {
      const line = code.slice(0, index).split("\n").length
      problems.push({ file, line, rule: "projection-read", text: sourceLines[line - 1].trim() })
    }
  }
  if (EXPECTING.test(file)) {
    for (const found of text.matchAll(PLAYWRIGHT_EXPECT)) {
      const line = text.slice(0, found.index).split("\n").length
      problems.push({ file, line, rule: "e2e-expect", text: sourceLines[line - 1].trim() })
    }
  }
  if (file.startsWith("tests/e2e/")) {
    const reading = new Set([...readers, ...listReaders(text)])
    const callsReader = value => [...value.matchAll(/(?<![\w$.])([\w$]+)\s*\(/g)].some(call => reading.has(call[1]))
    for (const found of text.matchAll(EXPECT_AWAITED)) {
      const value = argumentsAt(text, text.indexOf("(", found.index))
      if (LIST_READ.test(value) || callsReader(value)) {
        const line = text.slice(0, found.index).split("\n").length
        problems.push({ file, line, rule: "e2e-list-read-once", text: sourceLines[line - 1].trim() })
      }
    }
    for (const found of text.matchAll(POLL)) {
      if (REMOTE_READ.test(argumentsAt(text, found.index + found[0].length - 1))) {
        const line = text.slice(0, found.index).split("\n").length
        problems.push({ file, line, rule: "e2e-remote-poll", text: sourceLines[line - 1].trim() })
      }
    }
  }
  for (const call of text.matchAll(ROUTE_ERROR)) {
    // the declaration of the helper
    if (/function\s+$/.test(text.slice(0, call.index))) {
      continue
    }
    if (!/\bcode\s*:/.test(argumentsAt(text, call.index + call[0].length - 1))) {
      const line = text.slice(0, call.index).split("\n").length
      problems.push({ file, line, rule: "route-error-code", text: source.split("\n")[line - 1].trim() })
    }
  }
  return problems
}

/**
 * The findings of the repository at `root` that the allowlist does not hold, the entries that match nothing, and the
 * entries of `callers` (`APP_COMMAND_CALLERS`) that name no `app(…)` command of its registry or whose module doesn't call it
 */
export function lintArchitecture(root, allowlist = ALLOWLIST, callers = APP_COMMAND_CALLERS) {
  const used = new Set()
  // the findings each entry of ALLOWLIST holds, by its index
  const held = new Map()
  const problems = []
  const registry = readRegistry(root)
  // the functions of the helpers of the E2E tests that read a list the page shows, for `e2e-list-read-once` in every spec
  const readers = new Set(globSync("tests/e2e/helpers/**/*.ts", { cwd: root }).flatMap(file => [...listReaders(withoutComments(readFileSync(join(root, file), "utf8")))]))
  // the modules that call each command of the app, by its name in the registry
  const called = new Map()
  // `/` on every platform, as the allowlist names a file
  for (const file of globSync(SOURCES, { cwd: root })
    .map(path => path.replaceAll("\\", "/"))
    .toSorted()) {
    const source = readFileSync(join(root, file), "utf8")
    if (CALLING.test(file)) {
      for (const { command } of registryCalls(withoutStrings(withoutComments(source)), registry)) {
        called.set(command.name, (called.get(command.name) ?? new Set()).add(file))
      }
    }
    for (const problem of findProblems(file, source, { registry, callers, readers })) {
      const allowed = allowlist.findIndex(entry => entry.file === problem.file && entry.rule === problem.rule)
      if (allowed === -1) {
        problems.push(`${problem.file}:${problem.line}: ${problem.rule}: ${problem.text}`)
      } else {
        used.add(allowed)
        held.set(allowed, (held.get(allowed) ?? 0) + 1)
      }
    }
  }
  for (const [name, module] of Object.entries(callers)) {
    const command = [...registry.values()].find(it => it.name === name)
    if (command?.class !== "app") {
      problems.push(`APP_COMMAND_CALLERS: ${name} is no app(…) command of ${REGISTRY}: remove it`)
    } else if (called.get(name)?.has(module) !== true) {
      problems.push(`APP_COMMAND_CALLERS: ${name} is not called in ${module}: name the module that calls it, or remove it`)
    }
  }
  allowlist.forEach((entry, index) => {
    if (!EXCEPTED_RULES.has(entry.rule)) {
      problems.push(
        `ALLOWLIST: ${entry.file} (${entry.rule}): the rule takes no exception, only a timer of the UI (poll-timer), a write of a waiting operation (e2e-remote-poll), a store of the view (row-store), a layout of a failed branch (failed-read) and a count of the runs the window saw end (run-end-read) do`,
      )
    } else if (typeof entry.reason !== "string" || entry.reason.trim() === "") {
      problems.push(`ALLOWLIST: ${entry.file} (${entry.rule}) gives no reason`)
    } else if (!used.has(index)) {
      problems.push(`ALLOWLIST: ${entry.file} (${entry.rule}) matches nothing: remove it`)
    } else if (COUNTED_RULES.has(entry.rule) && entry.count !== held.get(index)) {
      problems.push(`ALLOWLIST: ${entry.file} (${entry.rule}) holds ${held.get(index)} finding(s), its count says ${entry.count}: name the exact count`)
    }
  })
  return problems
}

if (import.meta.main) {
  const problems = lintArchitecture(join(import.meta.dirname, ".."))
  if (problems.length > 0) {
    console.error(problems.join("\n"))
    console.error(
      `${problems.length} architecture problem(s): the page acts on the code of an error, never on its words, polls on no timer of its own, decides no rule of the domain, admits no operation, reads nothing before its subscription, reads nothing of a table on a guessed end of a run, calls the engine only through its intents and a command of the app from one module, presents what the caller selected, reads the selected project before it waits, draws the focus only with the bd-focus token and forgets the rows of a view of another session (scripts/lint-arch.mjs)`,
    )
    process.exit(1)
  }
}
