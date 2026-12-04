# Rendering Performance

**Status:** Implemented  
**Updated:** 2026-10-30  
**Tags:** [frontend, react, zustand, performance]

## Problem

The main window shows every branch of a repository. Each row has about 20 store subscriptions: the branch, its tip
and remote tip, the robot, the pull request, the push state, the landing span. A row re-renders its whole subtree
(actions, chips, the Safe Push slot) when one of them changes.

The sync streams one event per commit, plus one status and one remote status per branch. Two things made this cost
more than the rows themselves:
- **Selectors ran on every event.** Each event was its own store update, and `useStore` (on `useSyncExternalStore`)
  runs every subscriber's selector on every update. Among them were the table rows (about ten subscribers, O(n²)), the
  stack descendants of every row (O(n²) in total) and the robot of every branch (a scan of all robots, so
  O(branches × robots)).
- **Every row re-rendered at least twice per sync.** Each row read the whole project record, and a sync replaced that
  record two or three times, even when the issue links it sent were unchanged.

## Solution Overview

- **Rendering:** [React Compiler](https://react.dev/learn/react-compiler) memoizes every component and hook, so a
  subtree re-renders only when its inputs change.
- **Selectors:** the store does less per update. The session in Rust gathers the events of a sync for about a frame
  and sends one patch of what changed; the page applies a patch in one update.
  Derived structure (rows, stack children, the robot of a branch) is cached on what it is computed from. Records that
  a refresh answers unchanged keep their identity. A component selects the field it shows, not the record that holds
  it.

## Design

### Architecture

```mermaid
flowchart LR
    E[sync events, one per commit] --> T[TableState of the session, Rust]
    T -->|16 ms, a step, the run's end| P[ViewPatch: the parts that changed]
    P -->|"Channel of subscribe_view"| A[src/model/store.ts: base and epoch checked]
    A -->|one setState, the records of changed parts only| S[branchSyncStore]
    A -->|the sections| O[project, archived, landed, unapplied stores]
    S --> R[layoutOf: key of order, parents, issues, sections]
    R --> W[table rows, cached on the key]
```

- **Batching in Rust.** The session of a worktree and its prefix (`repository_model::session`, its actor in
  `runtime.rs`) folds the events of its sync into `TableState` (`table.rs`) and sends its subscribers a `ViewPatch`
  of what changed (`state.rs`): at most one every 16 ms, at once on the start of a run, on its step from building to
  detection and on its end. A patch names the parts of a branch that changed (`head`, `commits`, `sync`, `copies`,
  `remote`, `structure`: its stack, whether it is parked and its section, placed once per grouping by
  `repository_model::derive`, the fields it lacks left out); the page splits the order into the rows of each section by
  it (`rowsOf`, `src/model/structure.ts`), never a second list of the same names on the wire. So the first sync of
  `branch_table_large` sends fewer bytes in its patches than its events had, and a sync that changes nothing sends the
  state of its run only (`the_patches_of_a_large_table_cost_less_than_its_events` in `state_test.rs` checks both). Late
  events of a run that ended are dropped by its run id; a session opened again starts another epoch.
- **Applying in the page.** `src/model/store.ts` subscribes the main window to the session of the selected repository
  (`subscribe_view`, by path, the prefix Rust's) and applies each patch whose base is the version it holds
  (`applyViewPatch`, `src/model/patch.ts`, as `repository_model::patch` does): one of another epoch, or after a gap,
  asks for the snapshot (`get_snapshot`), one that came before the subscription answered waits for its view, a
  session that went away is subscribed again, and so is one whose request answers another epoch than the view's while
  the session open now has no view of the view's epoch either (its actor died and took the subscription with it); one
  that does is the window's, so the answer is of a session the window left (the late answer of the prefix it left) and
  is dropped, the subscription kept. A subscription made again counts the requests still in flight on the one it
  replaces, so Sync stays busy for them. A patch builds again only the records of the branches and stacks it
  names; a branch whose state alone changed keeps its commits and their index, so the row of an untouched branch does
  not render again.
  [@test] ../../src/model/store.test.ts (`takes the snapshot when a patch of another epoch comes: the session was opened again`, `subscribes again when the snapshot finds the session gone, keeping the table until the new view comes`, `subscribes again when a sync answers another epoch than its view's: the actor of the session died, and the sync opened it again`, `keeps Sync busy for the requests still in flight when it subscribes again: the subscription made again counts them`, `drops the late answer of the session of the prefix it left: its subscription to the new one holds, Sync busy for the request of the new one`)
  - Updates of other stores run in the same pass: the issue links (`updateProject`), the archived names (marked new
    only for what this patch archived), the landed status, the unapplied branches.
  - Nothing depends on the moment of arrival in the page: the session orders a push against the syncs
    (`TableState::end_push`, [Session facts](git-operations.md#session-facts)), so the applier shows every remote
    status a patch brings. The outcome of a push (or of the deletion of an archived or unapplied branch) is one patch
    of the parts it changed, whose version the command answers (`whenSessionViewAt`); no sync follows it.
  - `isSyncing` is true from the request (`sync`, `requestSessionSync`) until the store holds the version its answer
    names (`SyncAnswer.version`), the last patch of the run that served it; a request of a session the window left
    counts for that session only.
- **Structure.** Where each branch is (its parent, children, descendants, ancestors, main line, parked state and
  section) is Rust's, a part of its view that keeps its identity while no patch carries it. `layoutOf` builds a key from
  the order and each branch's parent, issue and section, and reuses the previous layout while the key is the same.
  - `branchTableRowsIn` keeps one cache for all rows and one for a filter's `visible` set, so the ten subscribers share
    one computation per layout; depth and lanes are the page's presentation of the parents.
  - `getStackChildren`, `getStackDescendants` and `mainLineOf` read the structure: no walk of the order.
- **Landing.** What the rules decide for each subject (a branch, `stack:<root>` the whole stack) is Rust's too, a part
  of the view by the subject's key ([Session facts](git-operations.md#the-landing-of-a-session)): the next step and
  the node (`nextSteps`), the actions with their reasons (`actions`, `robot:<id>` a robot's), the decisions of the
  default starts (`lands`), the push orders (`pushes`), the open pull request (`openPullRequests`), what landed it
  (`landedStates`) and whether its robot needs the user (`attention`, which the landing overview and the Dock list).
  `View::diff` derives them on every patch over the table and the facts (the pushes, the lands and
  what landed not while a sync runs) and sends only the keys whose value changed (`diff_keyed`, by `PartialEq`) and
  those removed, so a patch that moves one branch carries the parts of that branch and of what its change decides, and
  `applyViewPatch` replaces only those records. The view the session keeps takes the derived parts as they were
  derived (moved in, not copied from the patch) and copies only the parts of the table and the facts; the whole first
  patch of the 141 rows, every part derived and compared from nothing, is a budget: at most 2 ms in a release build
  (B10), 40 ms in a debug one. A row reads its part with one kept reference (`useRowPart(name,
  "landing")`, `useRowPart(name, "actions")`) and words it in the render (`presentNextStep`, `presentLandingNode`,
  `presentAction`): no row derives a rule, and no selector reads the seven stores the step was made of
  (`useNextStepStores` and its `getBranchNextStepNow` per row on every change of a store are gone). Beside the part
  a row selects only what its words need (`useStepInputs`: the target, the operation and the start that run on it,
  the robot of a restart and its actions, the pull request a review step names) and the move that runs on it, which
  the page lays over the step.
  [@test] ../../crates/repository-model/src/derive_budget_test.rs (`a_flush_derives_the_next_steps_of_the_141_rows_of_the_large_table_within_its_budget`)
- **Push progress** has its own store (`pushProgressStore`, by operation). Its ticks, every 100 ms at most
  (`PROGRESS_INTERVAL` of the push), reach only `useOperationPushProgress`, not every selector of the branch store: a
  push button finds the operation that pushes its branch in the view (`useBranchPushProgress`, `pushOperationIn`), so
  the one push of a stack writes one tick for all its branches (`setOperationPushProgress`).
- **The robot of a branch:** the session names it in its view (`robotId`, matched in Rust by one index per list of
  robots, `domain_policy::robot_match`), and a row reads it by id (`useBranchRobot`); the landing overview takes the
  ids of every row once per view (`useRowRobots`, a `WeakMap`).

### Key Decisions

1. **Decision**: React Compiler through its Rust port, `oxc-transform-react` (the `compiler` option of
   `@vitejs/plugin-react`, `vite.config.ts`), not Babel (`babel-plugin-react-compiler`).
   **Rationale**: the port compiles the same 572 functions as the Babel plugin 1.0, fails the build for the same
   reasons, and passes all E2E tests; the build takes 1.5 s instead of 7.4 s and there is no Babel. The port is still
   marked experimental: `oxc-transform-react` is pinned to the version `@vitejs/plugin-react` declares (`^0.152.0`
   is `<0.153.0`), and both move together.

2. **Decision**: `panicThreshold: "all_errors"`: a function the compiler cannot compile fails `vite build` and the dev
   server's transform.
   **Rationale**: by default the compiler skips such a function quietly and it runs without memoization. Its usual
   causes are caught early instead:
   - a disable comment for a React rule (Oxlint reports it as `react/rule-suppression`): read the latest values
     through `useEffectEvent` instead (`InlineForm`, `DiffView`);
   - `try` with `finally` but no `catch`: use `promise.finally(…)` (`SquashCommitsDialog`);
   - a JSX element as a parameter default: use `prop ?? <… />` in the body (`ui/toast.tsx`).

3. **Decision**: the compiler does not replace narrow store selectors.
   **Rationale**: memoization saves the render, not the selector, which runs on every store update. Selectors return a
   primitive, a joined string, or an interned record. The hooks a row calls for its own parts do not even run on a
   change of the others: `useBranchSyncEntry(field, key, select)` (its branch, the next step and the actions of its
   subject: `useBranchRowFacts`, `useRowPart`) wakes only when its entry is another object, `useBranchSyncField(field, select)`
   (the operations of the session, the baseline) only when its field is, and `select` gets that part alone, so it
   reads nothing it is not woken for (`src/stores/branch-sync.ts`: one listener of the store compares the parts).
   Within its own entry a row renders only for what it shows: a patch of the sync of a branch makes a new record of
   it, and the row and its cells read `Branch.row` (its texts, its count of commits, its remote status and its stack,
   and of its sync only what the push, the menu and the commits say: an error, a block, why the sync did not build
   it), which `branchOf` of `src/model/store.ts` keeps as the same object while it is equal; the status of the row is
   a leaf that reads the whole branch (`BranchRowStatus`). The status text says only what a sync did not build (empty
   while it syncs and once it built the branch), so the progress of a sync and its result leave `row` as it was. A
   sync that changes nothing renders the 141 statuses and no row, a step of the progress of the first sync the
   statuses of the branches it reached; a selector over the whole store that picks the records of other branches
   picks their `row` (`useUnpushedParent`), so the push of a stacked branch does not render for the sync of its parent.
   The selected project is read by field
   (`useSelectedProjectPath`); `useSelectedProject` re-renders on every change of the
   metadata. A menu a component renders comes from a selector memoized on the states of the stores its builder reads
   and on its own arguments (`useBranchMenu`, `StackIslandMenu` of the "⋯" of an island header, `menuSources`; the read
   of the Safe Push popover, the actions of the review), a memo of each subscriber (`useSourceMemo`), never a cache by
   a key that two subscribers share: a cache by branch held one menu for the menu of a row that still faded out and
   for the command palette opened on the row, whose `setExpanded` differs, each read replaced the other's entry, every
   read answered a new menu, and React rendered both again until it gave up ("Maximum update depth exceeded", React
   #185, the window blank); the palette, which read the menu of the branch of its last open also while closed, beside
   every menu of that branch opened later, reads it only while it shows. Or the menu takes the state it marks as a
   parameter (the running operations of the session and the busy states this window
   gave its own, `getOperationWords()` of the builder handed to `getRobotActionItems` and `BlockerWords`, selected by
   a component with `useOperationWords` only while an item of it runs, waits or is busy, [Running
   Operations](operations.md); a presenter reads no store: it imports a store module for its types only, and the
   readers of what is built on demand are the callers', `src/lib/pull-request-now.ts`, `getRobotActionItemsNow`,
   `getRequestReviewItemNow`, `presenter-state` of `pnpm lint:arch`): a `getState()` inside the builder
   would be memoized on its other arguments, and a menu reopened while it still fades out showed its first state (a
   Safe Push the pull request no longer allowed). The "⋯" of an island opened before the pull requests loaded showed
   "Create Pull Request of the Stack…" and never the items of #12. The node of a row is its part of the view, one kept
   reference (`useRowPart(name, "landing")`), worded in the render (`useLandingNode`, `presentLandingNode`); only the
   move that runs on the row, which the page lays over the node, is a selector of its text. A component that shows one
   field of a part selects it and wakes only when that value changes, not with every patch of the part, which replaces
   the part whole (`applyViewPatch`), each of its objects new: a primitive by itself (`useRowPart(name, "landing", step
   => step?.node.ring ?? false)`, the ring of the node of a row; the words of what landed a branch, `useLandedIn`), an
   object kept while it says the same (`useRowPart(name, "landing", step => step?.status, sameJson)`: the status of a
   row, the hold of a branch, the blocker of its push, the node of a row, the item of Push with Children of a root, the
   fixes of a stack problem, the step a status says the wait of, of a row and of an island header, `useBranchStepWait`
   and `useStackStepWait`; one kept answer per subscriber, `useBranchSyncEntry`). After a sync that moved tips on the same
   baseline the next step of every branch keeps the landing needs of the tips before while the new ones are computed
   ([Next Step](../../openspec/specs/branch/next-step/spec.md#requirement-facts-without-an-answer-the-needs-of-tips-that-moved-stand-until-the-new-ones-come)),
   so no step whose needs stay is patched: the sync renders the step of the branch it changed alone (`NextStepSlot`,
   which reads the whole step), and neither another row, a status cell nor an island (`part-field-read` of `pnpm
   lint:arch`, which catches only a field read inline off the answer); until 2026-11-17 every step waited and came
   back, two patches of every step after each such sync. What reads the nodes of many rows (the
   filter chips, the states of a stack, the landing overview) counts their kinds without the words (`getNodeKindNow`)
   and words only the nodes it lists.

4. **Decision**: the batch of about 16 ms is the session's, in Rust (`PATCH_INTERVAL` of `runtime.rs`, wall time), not
   a timer of the page; the page applies each patch as its channel delivers it.
   **Rationale**: no animation frames run in a hidden window, and WebKit throttles the timers of a hidden page to a
   second; the start of a run, its step to detection and its end send at once anyway. Within a sync, a reader of the
   store sees it at most one patch late.

5. **Decision**: unchanged answers keep their identity:
   - `updateProject` with values equal to the stored ones (`stableStringify` for objects);
   - a part of the session's view equal to the one it sent last (`View::diff`, by `PartialEq`): no patch names it, so
     the page keeps its record (a remote status, the commits of a branch whose state alone changed);
   - the same issue groups;
   - the pull requests a listing answers unchanged (the session's `PullRequestsFact`, keyed by branch: a patch names
     only the pull requests that changed, as the robots by id);
   - an archived branch whose integration info is the same.

   **Rationale**: every row selects from these records. A new object with the same content re-renders every row and
   evicts caches keyed on the object, such as the compiled issue patterns.

6. **Decision**: a sync event carries a conflict without its contents (`MergeConflictInfo`: the commits, the file
   names with their conflict counts, the missing commits); a view that shows the conflict reads what it shows
   (`src/stores/file-merges.ts`: one `get_file_merges` per conflict and whitespace choice for the conflicting files;
   the missing commits read their diffs per commit; "Loading the conflict…" in an open item until then). The conflict
   windows get the conflict and the repository in their data and read the merges themselves.
   **Rationale**: the contents are whole files, up to 8 MiB each: 20 KiB to 40 MiB a conflict in the monorepo, and a
   sync sends each conflict twice (the error of the commit and the status of the branch) at every run. Rust serialized
   them, the IPC carried them, the page parsed them and the stores kept them, for conflicts nobody opened. A conflict
   in a 5.6 MiB file was 2 × 28 MiB of JSON per sync, now 2 × 1.3 KiB.

7. **Decision**: the roots of Base UI a row would mount for its popups mount when they are first wanted, and a table has
   one context menu for its rows.
   - A tooltip or a popover of a row is `lazy` (`<Tooltip lazy>`, `<Popover lazy>`, `<HoverDescription lazy>`: the
     status text, the name and the stack chip, the node, the chips, the push, the step, the Safe Push button) and the
     "⋯" of a row (`MoreActionsMenu`) mounts its menu and its tooltip the same way (`useLazyRoot`): until the first
     pointer over its trigger or focus in it, the trigger is a plain element with the same look, name and ARIA
     (`PlainTrigger`: `aria-haspopup`, `aria-expanded="false"`), and the content is not rendered. The first intent
     mounts the root in the same event (`flushSync`: a press that follows meets the real trigger) and replays itself
     on the trigger that took the place of the plain one: the focus moves to it, the pointer enters and moves over it,
     so the hover opens its popup after the delay it always had. The root stays from then on; one opened from code (a
     confirm of a push) mounts while it is open. No IPC: a hover of a row reads nothing (`hoverIpc`). The
     intent replays once (a ref marks it): a view of the main window runs the effects of its rows again as it shows
     (React's `Activity`), and a replay there opened the popup of every trigger hovered before with the pointer
     elsewhere and gave the focus back to a push button focused before ([Main Views](../../openspec/specs/repository/main-views/spec.md)).
     A trigger that came under a still pointer (WebKit tells its enter at once) is mounted, but its replay is no move:
     the popup opens with the next move over it (`hoverOpensOnMove`, `src/lib/pointer-moves.ts`).
   - In the content of a popover the roots mount with their triggers (`EagerRootsContext`, set by `PopoverContent`):
     a popup mounts its content as it opens, one at a time, so it has no mount to save; and a trigger swapped under the
     pointer would close a popup a hover opened, whose safe polygon keeps it open for the element the pointer went to
     (the `relatedTarget` of the `mouseleave` of its trigger), which the swap took out of the page: the Safe Push of
     the robot's popover, the steps of the landing overview and the buttons of the Safe Push popover closed their
     popup under the press.
   - The right-click of every row of a table opens one menu (`TableContextMenu`, the body a `TableMenuBody`): the
     branch table, its stack islands and the Parked card share it, the archived and the unapplied tables have one
     each. The body finds the row by `data-branch-name` and opens the menu of that row at the pointer, none on a row
     an operation works on (`data-processing`); outside a row (the commits under it, an inline form) the right-click
     stays the page's.

   **Rationale**: a root of Base UI is a store, its floating context and its interactions; a menu root also a
   composite list. A row mounted a dozen of them (the context menu, the "⋯" menu and its tooltip, the tooltips of the
   status text, the folder button and the stack chip, the popovers of the node, the push, the chips), and the 141 rows
   of `branch_table_large` spent most of their first mount on roots nobody opened (the profile below). A tooltip or a
   popover is opened on a few rows of a session; a menu at a time.

### The main thread of a sync

`pnpm perf:table` (`tests/perf/branch-table.perf.ts`, Chromium) measures what a sync costs the page: the script and
task time of its events and of everything they derive (`Performance.getMetrics` of the page, before and after), on the
`branch_table_large` template, 141 rows with robots running on ten, in a page of its own per run (the setup of a
repository keeps the page and its rows, and a sync onto them is no first sync), the median of 5 runs, on an M-series
Mac with other work beside it, master and the change measured in turns:

| 2026-10-21 | first sync, script / task | sync that changes nothing, script / task | `get_repository_view` per run |
|---|---|---|---|
| the hold and landing rule in the page | 325–327 / 498–518 ms | 47–51 / 108–115 ms | — |
| the repository view of the backend | 234–271 / 389–471 ms | 45–55 / 111–116 ms | 2 |

The rule was three maps (`landingSpansIn`, `landedByIn`, `pushHoldsIn`) memoized in one slot on the identity of the
branches, which every 16 ms batch of a sync copies: each batch computed them again. Then the backend decided it for the
table the last sync of the session kept, asked by the page (`get_repository_view`, the table above); since s7-4 the
session derives it itself and sends it as the part `patronus` of its view ([Git Operations](git-operations.md#session-facts)),
and the page indexes the part (`factsOf` in `src/stores/patronus.ts`):
- the session derives it only when an input changed (the table it committed, the robots, the remote branches a push
  moved: `patronus_inputs`), one derivation at a time, and the patch carries only the branches and stacks whose facts
  changed, so the page asks nothing and a sync that changed nothing derives nothing;
- the facts of a view keep their objects while they are equal (`keptFacts`), so no row renders again for a patch that
  changed another branch;
- the Dock waits for the view of the robots as they are (`useRepositoryViewCurrent`: the part not `stale` while it is
  derived), so no badge comes and goes before it.

[@test] ../../src/stores/patronus.test.ts (`keeps the facts of a branch as the same objects when a patch of the view changes only another branch`)
[@test] ../../crates/repository-model/src/session_test.rs (`the_session_derives_the_patronus_view_and_its_landing_needs_once_patronus_answered`)

A sync that changes nothing cost little before and costs the same now. The rest of the per-row work was then the
page's (`getNextStepFacts` of each row on every change of a store); since s8 the session derives it too (below).

| 2026-10-24 | first sync, script / task | sync that changes nothing, script / task |
|---|---|---|
| the `SyncEvent` channel, its events sent once the sync was done (the mock before) | 235–245 / 412–464 ms | 32–55 / 72–119 ms |
| the `SyncEvent` channel, its events sent as the sync ran (as the app's channel sent them) | 387–465 / 749–908 ms | 66 / 112–142 ms |
| the patches of the session | 345–395 / 779–967 ms | 31–50 / 71–97 ms |
| the patches of the session, the stage landed, at load 42–84 | 408–455 / 1134–1321 ms | 39–44 / 114–136 ms |
| the `SyncEvent` channel of master `abaec1e3`, streamed, in the same turns | 482–613 / 1031–1423 ms | 77–166 / 153–292 ms |
| 2026-10-25, the facts in the session (s7), on the Mac Studio at load 15, three turns, master first | 547–632 / 1124–1317 ms | 47–54 / 127–135 ms |
| master `20d2b938` (the page asks the facts and the view of the robots), in the same turns | 524–648 / 1114–1433 ms | 50–57 / 123–129 ms |
| 2026-10-26, the rules in `domain-policy` (s8), on the Mac Studio at load 4.5–7.5, three turns, master first | 473–549 / 942–1059 ms | 46–57 / 107–126 ms |
| master `21e7e183` (the page derives the next step, the node and the actions of each row), in the same turns | 499–543 / 1042–1094 ms | 41–50 / 121–135 ms |

The rows before 2026-10-24 measured less than the app spent: the mock server answered the sync command before the session
with its `SyncEvent`s once the sync was done, so the page applied its 432 events in one or two batches and rendered the rows once,
1.1 s after the click, while the app's channel sent them as the sync ran. The session sends its patches as the run
goes in the mock too (at most one per `PATCH_INTERVAL`, 16 ms, `runtime.rs`), so the first sync now includes about 40
renders of the progress of the rows, which show 0.3 s after the click instead of at the end. Measured in turns against
master with its events sent the same way (a throwaway change of its mock), the first sync costs the same task time and
less script, and a sync that changes nothing about half. Measured again in three turns once the stage landed, with
the focus, the push outcomes, the review window and the late facts of master in, at a load of 42 to 84 on 18 cores
(other sessions building and testing beside it): the first sync costs less script and about the same task time (10 %
more in two turns, less in the third), a sync that changes nothing half the script and less task time.

Once the facts of the remote services came in the patches of the session (s7), the page applies them and asks none:
measured against master on the Mac Studio, both sides waiting until no step of a row waits for a fact before the sync
that changes nothing (`waitForStepFacts`: the landing needs come in a patch of the Patronus view after the rows and
chips, 28 KB, which a run without the wait counted in that sync when the first one was fast), the first sync and a sync
that changes nothing cost what they cost on master: in three turns at a load of 15 on 20 cores the medians of the
stage are 558 / 1158 ms and 51 / 133 ms against 616 / 1408 ms and 51 / 124 ms. Turns at a load of 9 to 60 (other
sessions' tests on the Studio) spread two- to fourfold on both sides and are no comparison.

Once the rules came into Rust (s8: the next step, the node, the actions, the decisions of the starts and the push
orders are parts of the view, [Landing](#architecture) above), a row presents its part and derives nothing: in three
turns against master on the Mac Studio, each the median of three runs, the medians of the stage are 498 / 988 ms for
the first sync and 47 / 112 ms for a sync that changes nothing, against 522 / 1059 ms and 45 / 128 ms: 5 % less script
and 7 % less task time for the first sync, the same script and 12 % less task time for a sync that changes nothing.
The goal of the stage for the script of the first sync, 30 % less (B4 of [Rust as the Domain
Authority](rust-domain-authority.md#бюджеты-производительности)), is not reached.

`PERF_PROFILE=1 pnpm perf:table` adds a run of the first sync under the CPU profiler
(`tests/results/perf/first-sync-chromium.cpuprofile`), and since s15-4 one of a sync that changes nothing
(`resync-chromium.cpuprofile`). Its profile at the end of s9 said where the time goes: the
mount of the 141 rows was about half of the busy main thread, its JavaScript mostly the roots of Base UI each row
mounts (tooltips, popovers, its context menu and its "⋯" menu) and React; the patches of the progress of the rows
woke every selector of the store, 7,324 of them for each of the 54 changes of the store; the last three patches
changed the next step and the actions of every subject as the Patronus view and the landing needs came; and a
composite of Base UI asked the style of a filter chip while the rows were mounting, a recalc of the whole page. Since,
the hooks of a row wake only for their own part (Decision 3: 1,300 listeners a patch) and the chosen chip is the
active item of its group (`FilterChip`). In three turns against master `21e7e183` on the Mac Studio, each the median
of three runs: 487 / 911 ms for the first sync and 44 / 84 ms for a sync that changes nothing, against 499 / 1029 ms
and 45 / 121 ms: 2 % less script and 11 % less task time for the first sync, 30 % less task time for a sync that
changes nothing. The script of the first sync is the mount of the rows and the patches of every subject, which the
listeners did not cost; what is left of B4 goes to s13 (the roots of Base UI mounted on the first hover, one menu of
the table, the cached frame).

Since s13 the roots of Base UI a row would mount for its popups mount at the first hover or focus of their trigger, and
a table has one context menu for its rows (Key Decision 7). In three turns on the Mac Studio at a load of 4 to 10, each
the median of three runs, master `21e7e183`, the stage before the step (`cbc347f37`) and the step in that order: the
first sync costs 278 / 728 ms of script / task against 574 / 1061 ms before the step and 622 / 1305 ms on master, a sync
that changes nothing 33 / 87 ms against 50 / 137 and 50 / 130 ms; 52 % less script for the first sync than before the
step, 55 % less than master. The goal of B4, at most 365 ms of script for the first sync, is reached. The IPC stays as
it was (`hoverIpc` 1, `menuIpc` 0, `popoverIpc` 1, three commands until the rows). The profile of the first sync
after the step: 864 ms of a busy main thread against 1,159 ms, React's own work 158 ms against 231 ms; the hooks of
the roots of Base UI (`fastHooks`, 134 ms with their callees) are gone from the rows; a composite of Base UI still
spends 31 ms (`CompositeRoot`), which s13-7 left: with B4 reached it is no lever of the patches.

s13-7 looked at what the patches of the end of a sync carry (a log of the channel of the page on the same template):
the first sync sends the next steps and the actions of every subject three times after its commit, with the commit,
with the view of the robots and with their landing needs (198, 345 and 286 KB). The end of a sync now waits for the
view of its robots when its commit derives it again, one interval at most, so the two go in one patch
([Git Operations](git-operations.md#the-table-of-a-session)); the cold first sync keeps its three, as Patronus is asked
for the robots of a table only once there is one (their view comes about 120 ms after the commit), and a debug build of
the test server derives the view of 141 rows in about 20 ms, past the interval (a release build within it). The
patches that went are those of the warm start: the frame lost the landing needs, so the view Patronus answered over
its table set the step of every row to wait for them and their answer set it back (100 and 78 KB); a frame keeps them
with their inputs now, by branch name, and the first sync that leaves the tips of the frame computes them not again.
perf:table measures the warm start (the robots and the needs a first page read in the frame, its first sync held
until the rows are in the page; the main thread from the reload until the page holds the view of the session with the
sync committed and the view of its robots and their needs derived over it). Three turns on the Mac Studio at a load of
5 to 7, each the median of three runs, master `21e7e183`, the stage before the step (`e7212dea0`) and the step:

| 2026-10-28 | first sync, script / task | sync that changes nothing | warm start, script / task | warm start, patches | rows of the frame | commands before the rows |
|---|---|---|---|---|---|---|
| master `21e7e183` | 577 / 1194 ms | 48 / 121 ms | — | — | — | — |
| before the step | 261 / 695 ms | 33 / 82 ms | 219 / 425 ms | 11, 392 KB | 358 ms | 1 |
| the step | 258 / 704 ms | 32 / 93 ms | 172 / 337 ms | 10, 231 KB | 329 ms | 1 |

The first sync costs 55 % less script than master: B4 (at most 365 ms) holds. The warm start costs 21 % less script
and task and 41 % fewer bytes, and asks one command before its rows, the subscription (B7).

[@test] ../../src/stores/branch-sync.test.ts (`wakes the hooks of a branch only when its own entry changed, those of a field only when the field did`)

What the page no longer derives the session derives on every patch, so its time is a budget too (B10 there, at most
2 ms in a release build for the 141 rows): `derive_budget_test.rs` measures a flush (the readiness the session asks,
the next step, the node and the actions of every row and whole stack) and the whole first patch of the view (every
part derived and compared from nothing), as below. In a release build on the Mac Studio, three
runs at a load of 3: 0.60–1.09 ms per flush and 1.70–2.14 ms for the whole first patch (medians 0.60 and 1.71 ms).
The test measures the CPU work of the derive, which runs alone on its thread (`test_utils::cpu_time::thread_work`: the
instructions the process retired on macOS, the CPU time of the thread on Linux, the cycles on Windows, whose CPU time
counts ticks of 15.6 ms), in units of a fixed work of the same kind on that thread (a map of 2,000 branch names, its
clone and their comparison) measured right before and right after each derive, in each of 21 rounds, and the median
round decides. A slower machine or build does the reference slower too, and the references beside a derive follow it to
a core of the other speed. On macOS the count is the work alone: an instruction is retired once however long it waits,
so a loaded machine changes no unit (a flush 1.06 and a first patch 1.94 units for each of 30 copies at once beside 16
busy loops, load 89–128, the same as quiet), and the budgets are a flush within 1.5 units and the first patch within
2.7, between the work now and twice it (2.12 and 3.88). Time and cycles grow on a loaded machine through the caches
and the memory it shares with the other processes: in the time of macOS the first patch measured 2.45–2.81 units quiet
and 3.4–3.9 beside full test runs (load 40–90), over a budget of 3.5, which failed the test on 2026-11-25. So in time
and in cycles the budgets are wider (a flush within 2.1 units and the first patch within 3.5 in the time of Linux, 1.55
and 3.0 in the cycles of Windows), each between the slowest run there and a derive of twice the work, and a measurement
over its budget is taken again, at most three times, the best of three deciding, every one printed. The table of the
calibration on arm64 (the developer Mac, Linux in Docker, Windows in the Parallels VM) is in the test; the x86 runners
of CI were not measured. A macOS without instruction counters (a virtual machine, as the macOS runner of CI, reads 0
instructions) counts the CPU time of the thread instead, decided once per process (`test_utils::cpu_time::work_unit`),
within budgets of its own: a flush within 2.8 units and the first patch within 5.4, a third above the developer Mac in
its time at load 65–77 (2.1 and 3.9, 2026-11-30), about twice the work of a quiet one.

The final measurements of the rework (s14, [Итог s14](rust-domain-authority.md#итог-s14)) ran the tree of s0a
(`66938306`, the page that derived the table from `SyncEvent`s) and the tree of s14 in turn on the Mac Studio, two
turns of five runs each in Chromium at a load of 4 to 20: the first sync 378 / 394 ms of script against 303 / 301 ms
(−22 %), its task 616 / 646 ms against 784 / 769 ms (+22 %: the script of the page went down, the rest of its task
did not), a sync that changes nothing 61 / 57 ms against 36 / 42 ms, the first rows 1865 / 2037 ms against
1569 / 1600 ms; the derivation in a release build, three runs at a load of 12.6: 0.67–0.69 ms per flush and
2.01–2.03 ms for the whole first patch, 1 % over B10.

The first patch then lost a third of its time (s16-2, [s16-rust-budgets](rust-domain-authority.md#s16-rust-budgets)),
its bytes the same: the view the session keeps takes the parts the rules derived instead of a second copy of them from
the patch, and a part of a view that has none takes the map of the patch whole; both default starts of a subject (a
Safe Push and a Dry Run) are decided over one reading of its facts, the branch found by the index of the table; a
qualified ref name, by which the rules look up the tip of every row, is checked without a sanitized copy and built with
one allocation; the actions of a branch are sized once. In a release build on the Mac Studio, three runs at a load of
3.8 to 5.7: 0.60–0.67 ms per flush and 1.32–1.53 ms for the whole first patch, within B10.

The bytes of the patches are budgets too (s16-3), on the same session of 141 rows with every fact answered, as the
channel carries them in JSON: the first patch, the snapshot a window subscribes to, at most 560 KB (509 235 bytes: the
actions 143 KB, the branches 111 KB, the landing decisions 77 KB, the next steps 72 KB, the facts 68 KB), the patch of
one robot that fails at most 3.4 KB and that of one readiness answer at most 2.7 KB (3 075 and 2 460 bytes: the fact
and the parts of its one row), and a flush that changes nothing sends no patch.
[@test] ../../crates/repository-model/src/patch_bytes_test.rs (`the_patches_of_the_view_of_141_rows_stay_within_their_bytes`)

WebKit, the engine of the app, lost one thing on the way: a layout of the view after its width changed (`relayoutMs`,
what each frame of a resize of the window costs) took 110.91 ms against 6.68 ms in the tree of s0a. The cause was the
container of the view, `@container/branch-view` on `BranchColumnsRoot` (`src/components/branch/BranchColumns.tsx`,
from 2026-10-26, for the words "with children" of `ChildrenPushButton` at `@4xl`): without it the same tree took
5.43 ms (three runs), and the layouts of a text that changes (`widerTextMs`, `sameWidthTextMs`) went back from 0.37 and
0.35 ms to 2.07 and 1.44 ms. Chromium paid nothing for it (0.71 ms). Since s15-1 the words read `data-wide` of the
root, which the column registry sets as the width of the view crosses 56rem, and the view is no container
([Branch columns](ui-theme.md#branch-columns), "Room, not a container query"): on the Mac Studio in turns, five runs
each at a load of 9 to 13, the container 111.5 and 125.6 ms, the flag 6.25 and 7.59 ms; a text 2.63–2.84 and
1.76–2.03 ms against 0.37–0.40 inside the container (the tree of s0a: 2.39 and 1.71 ms). In the final turns of s15
([Итог s15](rust-domain-authority.md#итог-s15), two tours of five runs each at a load of 6 to 8) the view took 6.05 and
5.86 ms against 6.86 and 6.47 ms of the tree of s0a, 9–12 % less. A text of the same width took 1.60–1.89 against
1.58–1.86 ms, the same within the noise; a wider text 2.65 and 2.45 against 2.40 and 2.21 ms, and 2.67–2.74 against
2.50–2.55 ms in six more turns of the same measure: 7 % more, then the one measure of Итог s14 in which the page was
slower than the tree of s0a. That floor was older than s15 (master without the container took as long) and not of the
rows: hiding the content of any column, the other rows or the islands in both trees alike kept the gap (a throwaway
attribution, three tours of five runs each at a load of 4 to 7). A text that changes its width invalidates the
intrinsic widths of every box up to the root of the window, and the layout that follows goes up through all of them
and lays the islands out again; since 2026-10-22 four more boxes stand between the view and the column of the window,
the panel group of the Activity side panel around `main` (`ResizablePanelGroup`), and taking them out of the layout
(`display: contents`) took 0.19–0.39 ms off the stage's tree, the size of the gap (the tree of s0a has none). Since the
review of s15 the view contains its layout and its inline size (`contain-inline-size contain-layout` on
`BranchColumnsRoot`, [Branch columns](ui-theme.md#branch-columns), "Contained"), and the change stops at the view: in
two tours of `pnpm perf:table --project=webkit` in turns with the tree of s0a a wider text took 1.40 and 1.74 ms
against 2.53 and 2.89, a text of the same width 1.23 and 1.50 against 1.82 and 2.20, a relayout of the view 4.67 and
5.38 against 6.72 and 7.21 (the second tour under another run's load, 9 to 31); Chromium 0.18 ms a text, as before.

Since s15-2 `perf:table` also says where the task time of a sync goes and what a sync renders. The main thread of
each sync has the layouts and the style recalcs of the page beside its script and task time, with their time
(`firstSyncLayouts`, `firstSyncLayoutMs`, `firstSyncStyles`, `firstSyncStyleMs`, the same of the resync; `LayoutCount`,
`LayoutDuration`, `RecalcStyleCount` and `RecalcStyleDuration` of the same CDP metrics): a layout or a recalc that a
script forces, a read of a size, counts in its script time too, and the task time beyond the three is mostly paint, the
commit to the compositor and the browser's own work. The renders come from the render counter of the page
(`countRender`, [E2E Testing](e2e-testing.md), "Render counter"), in every engine: `resyncRows`, the branch rows a
sync that changes nothing renders, and `oneBranchSyncRows`, those of a sync that found one more commit on one branch,
with the renders of the table card and of the island cards in that sync. In its first runs (2026-10-29, on the Mac
Studio at a load of 7 to 32, which says nothing of the times) a sync of one more commit on `feature-050` rendered that
row alone, in Chromium and in WebKit, and neither the table nor an island (B3: one row); a sync that changes nothing
rendered all 141 rows, as the status of each went from `Created` to `Unchanged` (B5). The final turns of s15 counted the
same in both engines and both tours, after s15-4 with no row of a sync that changes nothing (below).

Since s15-4 a row reads what it shows beside its status (`Branch.row`, Key Decision 3) and its status is a leaf of its
own: a sync that changes nothing renders the 141 statuses and no row (`resyncRows` 0), a sync of one more commit on one
branch its row and its status alone, no table, no island (`row-renders.spec.ts`: the keys exact; their counts are the
patches, which the session batches by 16 ms). A status asks the hooks of a robot only for a branch with one (ten of the
141). The resync measures its own sync now: its button clicked as the DOM clicks it and its end watched in the page
(`syncInPage`), since the locators of Playwright, which wait by their selector engine over the whole document on every
frame, ran in the main thread of the page and were charged to it; the first sync still waits with them. On the Mac
Studio in turns, three runs each, the stage before the step and the step:

| 2026-10-29 | first sync, script / task | sync that changes nothing, script / task | rows it renders |
|---|---|---|---|
| before, the wait of the locators, load 5.3–6.4 | 294 / 723, 277 / 707 ms | 37.3 / 99, 34.4 / 104 ms | 141 |
| the step, the wait of the locators, in the same turns | 231 / 643, 236 / 661 ms | 11.8 / 74, 12.7 / 68 ms | 0 |
| before, the wait in the page, load 2.5–10.6 (a turn under another run taken again) | 283 / 707, 284 / 701 ms | 32.4 / 63, 39.4 / 67 ms | 141 |
| the step, the wait in the page, in the same turns | 238 / 677, 228 / 637, 238 / 672 ms | 8.3 / 42, 8.9 / 32, 8.3 / 31 ms | 0 |

A sync that changes nothing costs 75 % less script, within B5 (at most 10 ms); the first sync, whose progress no longer
renders the rows, 17 % less script and 6 % less task. What the resync still spends is the patches (their JSON and their
records, `branchOf` of 141 branches), the selectors over the whole store that each patch runs (the units of the landing
indicator, `getLandingUnitsNow`; Push with Children of each row, `useUnpushedChildren`; the counts of the filter chips)
and the 141 statuses (`PERF_PROFILE=1` writes the profile of a resync beside that of the first sync).

On 2026-11-17 the same measure rendered 131 rows and each island twice for the sync of one more commit on one branch,
in Chromium and in WebKit (`oneBranchSyncRows` 131, `oneBranchSyncIslandRenders` 6; run 1794901217007-86606 on the Mac
Studio, again in 1794903664293-57100): since 918ac6849 (2026-10-31) a row read the ring of its node off its whole next
step, and since cfdb49097 (2026-11-13) an island the hold of its root, and the hook of a part answers the whole part,
a new object with every patch of it. After each sync that moved a tip the session computes the landing needs of the
new tips, and the next step of every branch waits for them meanwhile, then has them: two patches of the 131 steps the
needs decide (the ten whose robot runs stay), each of which woke every such row and every island, though nothing they
read of it changed. `row-renders.spec.ts` synced without Patronus, where no needs are computed. A component selects
the field it shows since, an object of it kept while it says the same (`useRowPart(subject, part, select, sameJson)`,
Key Decision 3), and the test syncs with Patronus answering too: the step of each row renders (`step:<name>`), of the
rows and of their status cells only those of the branch, no card. On the Mac Studio in turns, the tree before the step
and the step twice, three runs each in both engines (run 1794904382889-31720, at a load of 37 to 10, which says
nothing of the counts): `oneBranchSyncRows` 131, 1, 131, 1 and `oneBranchSyncIslandRenders` 6, 0, 6, 0 in Chromium
and in WebKit alike, the table 0 and `resyncRows` 0 in all four; the test failed on the tree before the step with the
nine other rows and the island, each rendered twice. The counter of a status counted its outer leaf, which reads the
branch, while the cell inside it (`RowStatusCell`) read the status off the whole step too and rendered twice in each
row; it counts the cell now (`oneBranchSyncStatuses`), and the cell keeps the status and the words of what landed the
branch while they say the same: in turns without the kept answers and with them (run 1794907311904-89399, three runs
each), `oneBranchSyncStatuses` 131, 1, 131, 1 in Chromium and in WebKit alike, the rows 1 in all.

Since #237 (2026-11-17) the patches of the needs went too: while the session computes the landing needs of tips a sync
moved on the same baseline, each branch keeps the answer of the tips before
([Next Step](../../openspec/specs/branch/next-step/spec.md#requirement-facts-without-an-answer-the-needs-of-tips-that-moved-stand-until-the-new-ones-come)),
so a step whose needs stay gets no patch, and a start waits for the fresh needs in its decision, not in the step. The
sync of one more commit on one branch renders the step of that branch alone (`oneBranchSyncSteps` of `perf:table`,
`row-renders.spec.ts` with Patronus: `step:docs`), where every step rendered before.

Since s15-5 the column registry writes the widths of the columns less often. The first sync had cost more task time than
the tree of s0a while its script was less (784 / 769 ms against 616 / 646 ms in [Итог
s14](rust-domain-authority.md#итог-s14)): the mock of s0a sent the events of a sync at its end, so its page rendered the
rows once, and this one renders the progress of the run, 40 to 70 patches. A trace of the first sync in each tree
(Chromium, the events of the page summed by name, self time, on an M5 Max) said where the rest went: style recalcs 98 ms
against 61–64 ms, layout 27 against 12–13 ms, paint and the compositor's update (`Paint`,
`PaintArtifactCompositor::Update`, compositing inputs, prepaint) 66 against 15–18 ms. Of the style, six recalcs restyled
the whole view (about 6,700 elements, 12–17 ms each), each after a write of the track variables on the root of the view,
which every element inherits: the rows as they mounted, the zeros the registry wrote before its first measurement, the
widths measured, the state narrowing as the last rows of the run ended ("syncing 0/1…" to "created"), the steps the end
of the run brought and the robots; the tree of s0a restyled it four times. The recalcs of the progress itself touch one
to seventeen elements a frame; a frame of the progress costs about 2 ms beyond its script (the layout of the table 0.35,
paint 0.65, the compositor's update 0.34, compositing inputs 0.3, the hit test of the hover 0.2 ms), which the tree of
s0a, rendering no progress, did not pay.

Now the registry writes nothing before its first measurement, and while a sync runs a track only widens ([Branch
columns](ui-theme.md#branch-columns), "A running sync moves no column"): the narrowing of the run waits for its end,
whose commit brings the steps of the rows too, so the first sync restyles the whole view four times, as the tree of s0a
did. On the Mac Studio in turns, the tree of s0a, the stage before the step and the step, `PERF_RUNS=5 pnpm perf:table
--project=chromium` and, for the counts, a throwaway copy of the attribution in each tree (five runs, medians; its hooks
add to the task of each):

| 2026-10-30, load 5.5–10.5 | first sync, script / task | style recalcs | layouts |
|---|---|---|---|
| the tree of s0a `66938306` | 404 / 662, 421 / 680 ms | 35 in 105 ms, 36 in 110 ms | 13 in 22 ms, 12 in 23 ms |
| before the step | 248 / 708, 247 / 700 ms | 107 in 148 ms, 107 in 170 ms | 67 in 55 ms, 70 in 59 ms |
| the step | 252 / 621, 233 / 629 ms | 108 in 105 ms, 106 in 131 ms | 69 in 57 ms, 66 in 52 ms |

A turn before them at a load of 11 to 17 measured 413 / 670, 286 / 783 and 238 / 589 ms. These turns measured a first
form of the step, which also held the columns of a first start until its view settled; the late facts in WebKit showed
that hold lasting a moment past the facts, so it went, and the form that stayed restyles the whole view the same four
times: 230 / 589 ms against 403 / 652 ms of the tree of s0a in a turn at a load of 14 to 35, and 238 / 620 against 408 /
658 ms in one at 54 to 15 (the tree of s0a first, under the higher load). The first sync costs 10–12 % less task time
than before the step and 6–8 % less than the tree of s0a in the same turns, its script 38–45 % less; the page asks what
it asked (3 commands until its rows, nothing on a hover or a menu, one `set_demand` for a popover), and the patches stay
the session's, one per 16 ms as the run goes, none coalesced (B15). The style recalcs cost about what they cost in the
tree of s0a; what that tree is still spared is the layout and the paint of the progress, 40 to 70 frames. The tree of
s0a measured 616 / 646 ms in Итог s14 and 652 to 680 ms in these turns.

The final turns of s15 ([Итог s15](rust-domain-authority.md#итог-s15)) ran the tree of s0a and the stage in turn on the
Mac Studio, two tours of five runs each in Chromium at a load of 6 to 8 (the first side of s0a began at 15, the tail of
another's run, and measured what its second tour did), the layouts and the style recalcs of the tree of s0a and the
sync that changes nothing by both waits from one throwaway copy of the attribution in each tree:

| 2026-10-30 | first sync, script / task | its layouts, its style recalcs | sync that changes nothing, script / task: in the page; by the locators | first rows |
|---|---|---|---|---|
| the tree of s0a `66938306` | 402.8 / 666, 397.4 / 653 ms | 12–13 in 21–23 ms, 33–38 in 103–108 ms | 59.5 / 95, 56.5 / 94 ms; 59.3 / 128, 61.1 / 130 ms | 1961, 1934 ms |
| s15 `310045a89` | 231.6 / 561, 231.4 / 607 ms | 37–40 in 36–41 ms, 61–65 in 93–127 ms | 8.4 / 36, 8.4 / 30 ms; 13.0 / 69, 13.0 / 64 ms | 1537, 1554 ms |

The first sync costs 42 % less script and 7–16 % less task than the tree of s0a: its style recalcs cost what they cost
there, its layouts 15–18 ms more, those of the 40 to 70 frames of the progress, which the tree of s0a did not render. A
sync that changes nothing costs 85 % less script waited for in the page (B5, at most 10 ms) and 78 % less by the
locators, which add about 4 ms of their own; the first rows come 20 % sooner (23 % in WebKit).

### The IPC of the branch view

`pnpm perf:table` counts the IPC of the page on the same template too, in every engine, from the counters of the Tauri
mock (`window.__ipcStats`, [E2E Testing](e2e-testing.md)), each read once the page shows its state and no command is
pending: the messages of the first sync and the commands invoked until its rows and chips (`firstSyncPatches`, the
patches of the session on the channel of `subscribe_view`, before 2026-10-24 the `SyncEvent`s of the sync command;
`firstSyncInvokes`), the bytes of a sync that changes nothing (`resyncIpcBytes`: parameters, answers and channel
messages), and the commands of a rest of the pointer on a row (`hoverIpc`, on its "⋯" until its tooltip shows,
`restOnBranchRow`), of its menu opened by a right click (`menuIpc`, the one menu of the table) and of its
robot's popover (`popoverIpc`). The counts are exact, the same in every run, except the patches: the session sends at
most one per 16 ms of the run, so their number follows how long the sync took. The commands of the app's own timers are
left out (`withoutAppTimers` of ipc-helpers.ts, as the E2E test of these numbers): the debounced writes of the settings
(`set_setting`: the settled layout of the view, the record of the sync) and the check for updates after the start
(`check_for_updates`), which fire wherever a run is; the rows before 2026-10-25 count them (3 `set_setting` in the
first sync of Chromium and 2 in the hover of WebKit once s6 landed). The bytes of the patches without the page are the
budgets of `patch_bytes_test.rs` (above), which prints them:
`cargo nextest run -p repository-model -E 'test(/patch_bytes/)' --no-capture`.

| 141 rows, robots on ten | first sync: messages / invokes | sync that changes nothing: bytes | hover / menu / popover |
|---|---|---|---|
| 2026-10-22, the `SyncEvent` channel | 432 / 8 | 201670 | 1 / 0 / 0 |
| 2026-10-24, the `SyncEvent` channel on master | 432 / 11 | 201890 | 1 / 0 / 0–1 |
| 2026-10-24, the patches of the session, Chromium | 65–77 / 10 | 24784 | 1 / 0 / 0 |
| 2026-10-24, the patches of the session, WebKit | 49–71 / 10 | 24657–24784 | 1 / 0 / 0 |
| 2026-10-24, the stage landed, Chromium | 63 / 12 | 25054 | 1 / 0 / 0 |
| 2026-10-24, the stage landed, WebKit | 72 / 10 | 24784 | 3 / 0 / 0 |
| 2026-10-25, the facts in the session (s7), Chromium, the app's timers left out | 60–102 / 1 | 25290–25691 | 1 / 0 / 1 |
| 2026-10-26, the rules in `domain-policy` (s8), Chromium, three turns | 61–63 / 3 | 25290–26384 | 1 / 0 / 1 |
| master `21e7e183`, Chromium, in the same turns | 61–63 / 1 | 26384–26388 | 1 / 0 / 1 |
| 2026-10-29, the review read as its window opens (s15), Chromium, Mac Studio, two runs at load 48 | 68 / 3 | 26360 | 0 / 0 / 1 |
| 2026-10-29, the same runs, WebKit | 70 / 3 | 25272 | 0 / 0 / 1 |
| 2026-10-30, s15 landed ([Итог s15](rust-domain-authority.md#итог-s15)), Chromium, Mac Studio, two tours | 65 / 3 | 26356 | 0 / 0 / 1 |
| the same tours, WebKit | 67 / 3 | 25272 | 0 / 0 / 1 |
| the tree of s0a `66938306` in the same tours, both engines | 432 / 8 | 201670 | 1 / 0 / 0 |

A sync on the `SyncEvent` channel sent every branch again, changed or not: one `commitSynced`, `branchStatusUpdate` and
`remoteStatusUpdate` per branch, and the `branchesGrouped` of the whole table (about 100 KB of the 200 KB). A patch
carries only the parts of a branch that changed (`TableState`, [Git Operations](git-operations.md#session-facts)):
a sync that changes nothing sends the state of the run and the build and copies of each branch, no commit, 24 KB in
5 patches by the mock server's own count (on 2026-10-24, by an ignored test of the mock server since replaced with the
budgets of `patch_bytes_test.rs`: the first sync 46 patches, 195 KB, the snapshot 177 KB). The facts of the remote services come in the patches of the session too (`facts`: the robots, the pull
requests, the readiness, the review requests, the details of a robot): no store asks them and none polls on a timer of
its own (`poll-timer` of `pnpm lint:arch`), so the first sync invokes only `sync` and two `set_demand` (11 or 12
commands on master `20d2b938`, the reads of the facts and of the view of the robots; since s8 the page tells the rows
it shows as they are, and Rust asks the readiness of those whose step waits for it, `domain_policy::readiness::wanted`,
where the page filtered them before), the menu of a row nothing and the popover of its
robot one `set_demand` (the details it shows, which the session reads and sends as a patch, again every minute of a
running robot while it is open), the hover of a row nothing. The review of a branch is read ahead as its window opens,
beside the start of the window (`prefetch_review`, [Branch Review](../../openspec/specs/branch/branch-review/spec.md)),
not on a hover or a focus of its row as before 2026-10-29: a pointer that passes over the table costs no IPC and no git.
An E2E test pins these numbers.
[@test] ../../tests/e2e/patronus/patronus.spec.ts (`should ask the session nothing for the hover and the menu of a row, and tell it only the details of the robot whose popover opens`)

### The observers of sizes

Every `ResizeObserver` of the page is made by `observeSize` (src/lib/observe-size.ts, the reasons in
docs/contributing/frontend.md, "A flushSync in the delivery of a ResizeObserver"), which watches the page with one
`MutationObserver` from a report of an observer to the end of its delivery, and observes the elements a change of it
may have resized anew. The page observes 1004 elements once the first sync of the 141 rows of `branch_table_large`
showed them, no popup open; the tooltip of the ⋯ of a row adds two of its own. What the mechanism costs there
(Chromium, 2026-11-15, three runs each, eight of the last column; a probe of the calls of every observer of the page,
never committed):

| | Before a1937e6d | a1937e6d to 1d261595 | 1d261595 to 939ed49e | Now |
|---|---|---|---|---|
| `MutationObserver.observe` in the first sync | 2880 | 55–58 | 36–42 | 33–55 |
| Records in the first sync | ~1360 | 15 | 83–215 | 35–123 |
| `ResizeObserver.observe` / `unobserve` in the first sync | ~1200 / ~195 | 1165 / 163 | ~1200 / ~200 | 1153–1218 / 165–216 |
| A sync that changes nothing, 60 idle frames | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| The menu of a row | 1 observe | 1 observe | 1 observe | 1 observe |

Before a1937e6d it watched the subtree of every observed element and the ancestors of each, always. Since, the page
is watched only while a delivery is open. A change in a callback or in the chain of microtasks after it can resize any
element (`SPAN_MICROTASKS`: 256 microtasks, run in the checkpoint of the callback, before any task, a hop an await of
some nanoseconds); a change past the chain, in a task (a render of React) or in the microtasks of the update later
still, lets go only the elements it is in: when it let go every element of the depth, the first sync observed 2167 to
3169 times and let go 1165 to 2167, the cells of every row, once or twice. The chain of 256 changed none of the counts
beyond the noise of the runs: the same probe on 939ed49e, whose chain was two microtasks, gave 1165–1186 / 167–184
observes and unobserves, 31–32 `MutationObserver.observe` and 52–61 records. The main thread (`TaskDuration`) is the same within its noise (600 to
900 ms for the first sync under the load of the machines it ran on).

### Loading

Every window loads the same `index.html`. A sub-window (`/review`, `/conflicting-files`, `/missing-commits`)
used to download and compile the main window's tree before its own page: 61 modulepreloads, about 1.1 MB of JS.
- A window loads its page by the path of its URL (`loadWindowPage` of `src/router.ts`: six pages, each a chunk of
  its own), the main page as the sub-window pages, and the root renders once the page is here, with it
  (`src/main.tsx`). Not a `React.lazy` under `Suspense`: its fallback committed before the chunk came, and React
  reveals a boundary that showed its fallback no sooner than 300 ms after it, so every window showed 0.3 s later
  (`commit-review open 376 ms: loaded 20, shell 354` against `78 ms: loaded 20, shell 58`, eight opens each in E2E on
  this Mac). react-router did the same before with `createBrowserRouter`, its lazy routes and a `HydrateFallback`,
  and navigated nowhere: 93,764 bytes of the eager part.
- The main window's Create Pull Request dialog (`src/pages/IndexPage.tsx`) loads on first open and then stays mounted;
  Settings is a sub-window of its own (`/settings`).
- The command palette keeps in the start of the main window only its ⌘K and the state of an open (`CommandPalette`);
  its dialog (`CommandPaletteDialog`) is a chunk the first open loads, and then stays mounted. The chunk is 7.7 KB, and
  the Combobox of Base UI it pulls in 48.6 KB more, which no other surface of the start uses. The first open waits for
  the chunk with nothing shown and the focus where it was, then mounts the dialog closed and opens it (`flushSync`), so
  it animates in as every later open and takes the focus into its search; a dialog that mounts open skips its enter
  animation, and a `React.lazy` under `Suspense` would show it only after React's 300 ms throttle (above). It is not
  preloaded when the window is idle: every start, and every E2E test, would load it all the same.
- The commit preview (`CommitList`) loads on first open too. It pulls in the file tree; the commit review loads only in
  the review window. The resizable panels are the main window's too, the divider of the Activity panel.
- A sub-window is built hidden, on the canvas colour of the theme, and shows once its page settled the content of the
  latest open (`markWindowContentReady`: `WindowPage` on its render, a review once `DiffView` painted its first
  screen), at most 300 ms after the page committed its shell (`sub_window_drawn`, said by the first render of
  `WindowTitleBar`; the budget kept by the backend, because a hidden page's timers are throttled). Nothing on that
  path waits for an animation frame: a hidden WKWebView runs none, and a show from `requestAnimationFrame` waited 3 s
  for the fallback. The painter of `DiffView` paints in its
  effects and its scroll events, never on an animation frame ([Diff View](diff-view.md)).
- The main window is built hidden too and shows the same way (`show_when_settled`, `sub_window_ready`), on its first
  frame with content: the title row with the first rows of its sync, or with a state that has no rows (no repository,
  Welcome, Ready to Sync, an error), said by `BranchCreator` ([Title Bar](../../openspec/specs/repository/title-bar/spec.md#main-window)).
  It used to show right after its build: a bare canvas for about 0.3 s, then the title row over an empty body for
  0.5 s, then the rows. Its budget is 1 s after the page committed its shell, the title row and the loading table
  (the rows of the IntelliJ monorepo came about 0.6 s after the load), then the shell shows; 3 s after the load when
  the page commits no shell, 3 s after the build when it never loads. The budget counted from the load once: at load
  60–96 the first render may come long after it, and the budget showed a bare canvas. Each deadline holds only until
  the page gets a stage further: the fallback of the build once showed a page that had loaded 2.26 s after the build,
  0.74 s later, before its budget and with the warning that it did not load. Until the window showed, no patch waits for a timer
  of the page, which WebKit throttles in a hidden page up to a second: the session merges them on its clock in Rust,
  and the page applies each as it comes. The deadlines run on the backend's clock (`wait_for_deadline`), never on a timer of the hidden page. The
  log has the time of the first rows from the build ("main open 812 ms: loaded 240, shell 300") and, from the backend,
  what showed the window. A cold first start after an install on the monorepo ("main open 6199 ms: loaded 1506"): the
  budget showed the title row and the loading table 1.0 s after the load (WebKit's `window visible 1` 2.5 s after the
  build); the sync started 2.25 s after the build and sent its rows 3.7 s later,
  1.9 s of it in the listing of the branches (`read_baseline_listing`), whose `for-each-ref --sort=-committerdate`
  with the subjects read the commits of 452 refs from a cold pack (0.09 s warm), none of which the rows show. The
  listing reads refs only since (0.03 s); the rest of those 3.7 s is cold work the rows need, the commit list ahead of
  the baseline with its notes and the stores of the grouping, while the update check reads beside them
  ([Git Operations](git-operations.md#virtual-branch-sync)).
- The main window starts warm: before it is built, Rust opens the session of the selected project seeded from the
  frame its last run saved and puts the seed into the init script (`window.__BD_MODEL__`, `src-tauri/src/warm_start.rs`,
  [Onboarding](../../openspec/specs/repository/onboarding/spec.md#before-the-first-sync)), so the first frame with content is the
  rows of that frame, not the loading table, and `BranchCreator` says the content settled on them. The load of the
  main page puts the seed into the store before the first render (`adoptCachedModel` in `src/router.ts`, beside the
  import of the page) and subscribes holding it: one `subscribe_view`, whose answer is the patch from the seed (or
  nothing), and its channel, before the rows (B7, `warm-start.spec.ts`), beside what every page tells as it loads and
  which reads nothing
  of the repository (`sub_window_loaded`, `get_settings_changes`, the `set_demand` of its subscription: `PAGE_PROTOCOL`
  of `tests/e2e/helpers/ipc-helpers.ts`). The page reads no prefix and no git setup of its own (the view names the
  prefix, the subscription answers a missing git with its code) and asks no sync as it opens: the first sync, which the
  session started before the webview loaded, patches only what differs from the frame (`startup-read` of
  `pnpm lint:arch` keeps those reads out of the start). The JSON of
  the view is a string the page parses (`JSON.parse('…')`), which JavaScript engines parse faster than the same object
  as a literal. Without a frame (a first start, another schema, a prefix the config left) the page starts as above.
- The first frame of a window is its content: a window due to show waits for its webview to present the page as it
  is (`show_window`, `-[WKWebView _doAfterNextPresentationUpdate:]`, then `[CATransaction flush]`), at most 1 s. A
  page says its content settled from an effect, after React's commit and before WebKit's rendering update, and the
  window used to be ordered in at once, 6–8 ms before the update that painted the rows: its first frames were the
  layers of the frame before, the title row over an empty table (or the bare canvas when no frame had the shell yet),
  for 25–80 ms in the check copy of the release app and for 0.67 s when the page was busy for 0.6 s after its ready,
  as it is on a loaded machine. WebKit does not stop a hidden page: the remote layer tree paints and commits while the
  window is hidden ("Should we suspend painting while not visible … Probably", `RemoteLayerTreeDrawingArea`), and no
  reason freezes the layer tree then; the presentation answers 15–80 ms after the ready, and the window is ordered in
  after it, on the rows ([Real App Checks](../contributing/real-app-checks.md#an-agents-check-copy)). Elsewhere the
  webview tells no presentation and the window shows at once, with no earlier frame to show. WebKitGTK paints nothing
  while its view is not visible (`DrawingAreaCoordinatedGraphics::suspendPainting`). In the VM (2026-10-29, the check
  copy of the release build, cold and warm, [Real App Checks](../contributing/real-app-checks.md#linux-in-the-vm)) GTK
  creates the X window at the show (it realizes the window then, after its titlebar), 50–120 ms after the backend
  logs the show; its pixels are transparent with GTK's shadow until WebKit's first paint 107–275 ms later, and that
  paint is the whole page, the title row with the rows (of the frame on a warm start), never a canvas or a part of
  the page. On the screen GNOME animates that transparent window in under X11, a see-through outline for about 0.2 s;
  under Wayland, GNOME's default, the first frame it shows of the window has the page, as it fades in. The app hands
  WebKitGTK's frames to the window through shared memory (`WEBKIT_DMABUF_RENDERER_FORCE_SHM=1`,
  `force_webkit_shm_frames` of `src-tauri/src/main.rs`, unless the user set it or `WEBKIT_DISABLE_DMABUF_RENDERER`): on
  Fedora 45 under X11 with the proprietary NVIDIA driver (WebKitGTK 2.54.3, 2026-12-02) its DMA-BUF frames painted
  nothing, the window stayed transparent, and empty with the system title bar (an opaque window). WebKit keeps its GPU
  rendering; the cost is a copy of each frame into shared memory, and the processes the app starts inherit the variable
  (another WebKitGTK app opened from it draws the same way). WebView2 paints a hidden page (it is `visible` to itself,
  its first rendering update came 6–9 ms after the shell, while the window was hidden), and Windows fades the window in
  from that frame: the frames of the fade had the shell or the Welcome card from the first one on, never a bare canvas.
- The review page imports `CommitReviewCode` statically (the page is the chunk the window loads): a `React.lazy` there
  committed its fallback even after the chunk was loaded and revealed the diffs only after React's 300 ms throttle.
  The page starts the highlight worker when its module loads, beside the reads of the files and the diffs.
- A review window starts its reads with its page (`startReviewWindowReads`): the files and the patch of the commit
  review into their stores, the segments of the branch review for its first read (`readReview`). The chunk of
  its page holds the diff engine (about 640 KB to parse, about 100 ms in the release build), and the reads waited for
  it before. Only a review window loads them: `src/lib/review-window-start.ts`, which `main.tsx` imports before
  `src/router.ts`, imports their chunk of about 19 KB with the stores they fill (`import()` by the label of the
  window), so it is asked before the chunk of the page, which `main.tsx` asks for next. A chunk asked after it waited
  behind the requests of the page: in Chromium the reads of the commit review then started at 62 ms after the open
  instead of 32, its diffs came 9 ms later. Asked first, they start at 35 ms (the window loads its eager part 7 ms
  sooner), and the review paints as before (`commit-review open 79 ms: loaded 21, shell 62, diffs 62` against `80 ms:
  loaded 28, shell 63, diffs 64` before, the branch review 100 ms in both, eight opens each in E2E on this Mac).
  Without react-router (s15-7) they start at 31 ms and the review paints 2–4 ms sooner (`77–78 ms: loaded 20, shell
  58, diffs 61` against `79–82 ms: loaded 21, shell 62, diffs 63` of the tree before it, the branch review 97–98 ms
  against 100–103, at the same load). The Undo toast of a rewrite (`src/lib/undo-toast.ts`) is a module apart from
  `src/lib/command.ts`, so the reads never load the Activity store and its presenters (74 KB of
  chunks before).
- A loading line ("Loading changes…", "Loading diff…", "Loading files…", `LoadingLine`) shows only after 300 ms: a
  read from a cache answers before, and a spinner that flashes for a frame reads as a delay where there was none. The
  review shows what it has meanwhile (the tree, the headers of the files). The diff of a file that opens while it is
  still read is its view already, with one row whose word "Loading…" shows after the same 300 ms
  ([Diff View](diff-view.md), "The first rows of a view").
- The page logs the phases of each open ("review open 96 ms: loaded 41, files 44, diffs 47, painted 88"): a new
  window loads the app (`loaded`), a reused one only renders.

The eager part, which every window loads before its page (B13 of [Rust as the Domain
Authority](rust-domain-authority.md#бюджеты-производительности); the entry and the modulepreloads of `dist/index.html`,
`pnpm perf:eager-js` below), is the entry and 11 modulepreloads: 587,718 bytes (192,248 gzipped) since s15-7, 131,566
under the 719,284 of the tree of s0a; 681,308 (221,764) after s15-6, 810,173 (264,689) in 16 files before it. The root
of every window loads no store of the main window: `stores/auth.ts`, which `App.tsx` imports for the sign-ins, imports
nothing of the session
(the store of a session puts its fact `auth` into it, `applyAuthFacts` from `model/store.ts`; the read of it again
and the toast of a failed read are `model/auth-facts.ts`, which the main page and the issue popover import); the
reads of a review window load in a review window only (above); `describeError` words the holder of a `busy` error by
`presenters/lock-wait.ts`, which imports no other presenter (`presenters/operations.ts` imported the words of the
rewrites). Before, the root of every window reached the store (`App.tsx` → `stores/auth.ts` → `model/store.ts`,
15.7 KB, with `stores/branch-sync.ts`, 11.4 KB, and the rules of the rows), so its import beside the page in the main
route moved nothing (rolldown warned `INEFFECTIVE_DYNAMIC_IMPORT`), and `main.tsx` reached the reads of the reviews
with `lib/command.ts`, the Activity store and its presenters (`presenters/activity.ts`, `presenters/outcome.ts`,
`lib/patronus.ts`). The modules of the page in the eager part went from 186,305 bytes to 63,857 (64,029 since s15-7);
the packages are 502,672 (react-dom 206,896, Base UI 117,834 with its utils, zod 87,809), the bundler's code 21,017;
react-router, 93,764 bytes, went with s15-7 (above). What a window loads before its first render, the eager part and
the static closure of the chunk of its page (of the store of the session too for the main window), after s15-6:
Settings 920,168 bytes in 39 files (1,042,688 before), the commit review 1,223,624 in 50 (1,330,278 in 46), the main
window 1,783,236 in 66 (1,791,269 in 63), the other windows within 3 KB of before, in more and smaller chunks; s15-7
takes 93,590 bytes off each, in as many files (Settings 826,578, the commit review 1,130,034, the main window
1,689,646). Earlier, after s13: 801,652 bytes (261,332) against 797,568 (258,780) on master `5879479e5`, 0.5 % more:
s13 removed the reads of the start (1.8 KB) and added the seed
(1.2 KB of `model/store.ts`) and the lazy roots of the popups of a row (3.1 KB: `useLazyRoot`, `popover`, `tooltip`).

`pnpm perf:eager-js` (`scripts/perf/eager-js.mjs`) measures it. It builds the page into `tests/results/perf/eager-js/`
with source maps that no file names (`vp build --sourcemap hidden`, so the bytes are those of `pnpm build`), or reads
the build `--dist` names, and prints the entry and the modulepreloads of its `index.html` with their bytes and gzip,
the total beside the budget of B13 (719,284 bytes, the tree of s0a), and from the source maps the bytes of each
package, of each module of the page (`--top`) and of the bundler's own code, which no map names: the imports and
exports between the chunks, the list of their dependencies and the preload helper. `tests/results/perf/eager-js.json`
keeps the report. On 2026-10-29, after s15-1: 806,609 bytes (263,474 gzipped), 87,325 over the budget; on
2026-10-30, after s15-6: 681,308 (221,764), 37,976 under it; after s15-7: 587,718 (192,248), 131,566 under it; in the
final measurement of s15, 587,747 (192,258) against 719,284 (235,088) of the tree of s0a by the same script (its build
read with `--dist`), 18.3 % less.

`preloadInterFont` (`vite.config.ts`) adds a `<link rel="preload">` for the upright InterVariable face to the built
`index.html`. Without it the browser finds the font only after the CSS applies, and a window paints first in the
system font, then lays out again. The preload names the URL the stylesheet asks for, its query too (`?v=4.1` of
`inter-ui`), and the build fails when no stylesheet names the face. Until 2026-12-04 it named the file alone, another
URL to the browser: every window downloaded the 352,240 bytes twice, and the text waited for the download of the
stylesheet all the same.

What the main window asks for until its Sync is enabled (E2E, `simple`, Chromium), before and after the dialog of the
palette and the URL of the preload (2026-12-04): 76 requests of 2,797,463 bytes (71 scripts of 1,882,211, the
stylesheet, InterVariable twice, JetBrains Mono) against 76 of 2,391,819 (72 scripts of 1,828,717: the Base UI code the
Combobox shares with the Select of the repository selector went into two small chunks of its own). In two pairs of
full `pnpm e2e` runs the navigation to an enabled Sync took p50 308 and 279 ms before, 244 and 265 ms after (p90 465
and 429 against 377 and 400), and Playwright with its Chromium 1,696 and 1,714 CPU-s against 1,637 and 1,659.

### Checking what the compiler compiled

`react({ compiler: { panicThreshold: "all_errors", logDiagnostics: true } })` in a temporary copy of `vite.config.ts`
logs the recoverable diagnostics of the compiler through Vite. With `all_errors`, a function it would skip stops the
build anyway. Each compiled function allocates its cache with the compiler runtime (`_c(n)` in the dev server's
output); `Symbol.for("react.memo_cache_sentinel")` in a build with `build.minify: false` counts its memoized values.

## References

- `vite.config.ts`: the plugin and its options
- `crates/repository-model/src/runtime.rs`, `state.rs`, `table.rs`: the session's fold of the events and its patches
- `crates/repository-model/src/derive.rs`, `action_view.rs`: the structure of each branch and the rows of each section,
  the landing parts of each subject; `derive_budget_test.rs`: their time
- `src/model/store.ts`, `src/model/patch.ts`: the page's applier of the patches, `useRowPart`
- `src/presenters/`: the words of the landing parts (`presentNextStep`, `presentLandingNode`, `presentAction`, `presentLand`)
- `src/stores/branch-sync.ts`: `layoutOf`, `branchTableRowsIn`
- `src/stores/file-merges.ts`: `useFileMerges`, the merges of the shown conflicts
- `src/stores/patronus.ts`: `useBranchRobot`, `useRowRobots`, the robot of a row from the view
- `src/router.ts`, `src/App.tsx`, `src/pages/IndexPage.tsx`: the lazy main page and dialogs
- `src/components/command-palette/CommandPalette.tsx`: the dialog of the palette, loaded at its first open
- [Distributed Settings](distributed-settings.md): the persisted stores the selectors read
