# Async Patterns and spawn_blocking

**Status:** Implemented  
**Updated:** 2026-10-29  
**Tags:** [async, performance, tauri]

## Problem

Tauri commands must be async to avoid blocking the UI thread, but git operations are inherently blocking I/O using synchronous system calls. Running blocking operations directly in async functions blocks the async worker threads, starving the runtime and degrading performance.

The challenge: How to bridge async Tauri commands with synchronous git operations without blocking async threads or adding unnecessary complexity?

## Solution Overview

Use `spawn_blocking` to move all blocking I/O to dedicated thread pools. Tauri commands become thin async wrappers that immediately delegate to synchronous core functions running on blocking threads. This maintains clean separation between async coordination and blocking execution.

## Design

### Architecture

```mermaid
flowchart TD
    subgraph "Frontend"
        A[JavaScript Call]
    end
    
    subgraph "Tauri Async Runtime"
        B[Async Command Handler]
        C[spawn_blocking]
    end
    
    subgraph "Blocking Thread Pool"
        D[Sync Core Function]
        E[Git Operations]
    end
    
    A -->|IPC| B
    B -->|Move to blocking pool| C
    C --> D
    D --> E
    E -->|Result| D
    D -->|Result| C
    C -->|Await| B
    B -->|Response| A
    
    style B fill:#f9f,stroke:#333,stroke-width:2px
    style D fill:#9f9,stroke:#333,stroke-width:2px
```

### Thread Pool Architecture

```mermaid
flowchart LR
    subgraph "Async Worker Threads"
        A1[Worker 1]
        A2[Worker 2]
        A3[Worker N]
    end
    
    subgraph "Blocking Thread Pool"
        B1[Blocking 1]
        B2[Blocking 2]
        B3[Blocking 512]
    end
    
    A1 -->|spawn_blocking| B1
    A2 -->|spawn_blocking| B2
    A3 -->|spawn_blocking| B3
    
    style A1 fill:#f9f
    style A2 fill:#f9f
    style A3 fill:#f9f
    style B1 fill:#9f9
    style B2 fill:#9f9
    style B3 fill:#9f9
```

### Key Decisions

1. **Decision**: Synchronous GitCommandExecutor
   **Rationale**: Git operations are blocking; no benefit from async complexity

2. **Decision**: spawn_blocking in every Tauri command that runs git or reads files
   **Rationale**: Consistent pattern, prevents async thread blocking. A command that talks HTTP (Patronus,
   `crates/app-api/src/remote/patronus.rs`) awaits the request on the async runtime with one shared `reqwest::Client`,
   and only its git part (which repository) goes through `run_blocking`, or through the services of its session
   (`ServiceHost`), whose host reads it off the workers.

3. **Decision**: Separate core functions from command handlers
   **Rationale**: Core logic is testable without async runtime

4. **Decision**: Clone state for 'static lifetime
   **Rationale**: spawn_blocking requires 'static, State is not 'static

5. **Decision**: JoinSet.spawn_blocking for parallel operations
   **Rationale**: Direct spawning without double-async wrapper

### Implementation Notes

Pattern structure:
- **Command**: an async body of the registry of app-api (`crates/app-api/src/`, its families), wrapped as a `#[tauri::command]` by `src-tauri/src/api.rs`
- **Core Function**: Synchronous implementation with actual logic
- **State Cloning**: Clone `State<T>` before moving to blocking thread
- **Error Mapping**: Convert JoinError to user-friendly message

Parallel operations:
- Use `JoinSet::spawn_blocking` directly
- Avoid `spawn(async { spawn_blocking(...) })` double-spawning
- Semaphore for concurrency limiting when needed (`max_parallel_git_processes()` in `git_executor::concurrency`)

Sync pipeline (`sync_core::sync::sync_branches`):
- Phase 1, one `spawn_blocking`: issue config, baseline, commit grouping; sends `IssueNavigationConfig`,
  `UnassignedCommits`, `BranchesGrouped` and `Fixups` (each also when empty) before any per-branch work starts, so the
  frontend always knows the branch set and the plan of its fixups before per-branch events arrive
- Phase 2, concurrently: integration detection in one `spawn_blocking`, and branch processing as
  semaphore-bounded `JoinSet::spawn_blocking` tasks; joined with `tokio::join!` so one failure doesn't orphan the other

### Operation spans

Every command of the app that can fail (`Result<_, ApiError>`) and every `brd` run is an operation with an id of its
own (`sync_utils::operation_id::OperationId`, a ULID: 48 bits of milliseconds, 80 random bits, so the ids of the app
and of every `brd` process never collide and sort by time). `crates/app-api/src/command_scan_test.rs` checks the
commands, as their sources read: the bodies of the entries of the registry of app-api (`commands.rs` names the body of
each, which the app's wrapper of `src-tauri/src/api.rs` and the E2E server's route of `invoke.rs` both call, so the
server's error names its operation too); `src-tauri` has no command of its own
(`the_app_has_no_command_beside_the_registry`):
- Every command but a `session` one (below) has an `#[instrument]` span, its `AppContext` and its `Call` skipped. An
  argument that holds a collection (a `Vec`, a map, through nested structs) is skipped too, with a field or two in its place
  (`skip_all, fields(repository_path = %params.repository_path, branches = params.branches.len())`), because every line
  of the log repeats the fields of the spans it is in: a push of a stack with the remote heads of its branches, or a
  list of robots, would write tens of KB per call.
- The body of an async command runs in `operation(async move { … }).await`, of a synchronous one (on the main thread) in
  `operation_now(|| { … })` (`crates/app-api/src/operation.rs`): the span `operation{operation_id}`, a child of the command's
  span, so a line reads `close_pull_request{…}:operation{operation_id=…}: message`. A command of a session (the
  `session` kind of the registry, `crates/app-api/src/registry.rs`) gets both from its frame: the span of the command
  with its repository and the fields its entry names, as `#[instrument]` would (`session(reason = ?params.reason)
  sync(…)`: why a sync ran, which family a refresh read and for which subject, whether a window gained the focus, which
  target the statistics read; `window` alone, first, is the label of the window that called, `session(window)
  subscribe_view(…)`, since the entry's own tokens can't name the call), then
  its operation, in which the frame resolves the key of the session before the body runs, so a line reads
  `sync{repository_path=… reason=Focus}:operation{operation_id=…}: message` and a refusal of the key names the
  operation too; its body opens neither
  (`the_body_of_a_session_command_opens_no_span_and_no_operation_of_its_own`,
  `the_span_of_a_session_command_records_the_fields_its_entry_names` of the e2e server). A blocking step of the body, git or
  the file system, runs through `run_blocking` on the pool, inside the caller's span; a command whose body is that one
  step needs no `operation`: `run_blocking` alone is the operation then (a task-local tells it whether one is open).
  Opening the object cache is such a step: its first open runs `rev-parse --git-common-dir` and opens LMDB, so an async
  function of `app-api` (a body of the registry, a helper of one, a method) opens it inside `run_blocking` or in a
  `move ||` closure a core runs off the workers (`get_robot_stats` opened it on the worker), and reads the other parts
  of `RepositoryStateCache` there too, `git_common_dir` (a `rev-parse` on the first call for a repository) and
  `github_repository` (up to 3 git processes); the services of a session read them off the workers themselves
  (`an_async_function_makes_the_blocking_reads_off_the_async_workers`).
- An error leaves with the id: `ApiError.operation_id` (an error that names one keeps it), which the page records
  with its Activity entry (`operationId`) and in its log line of the error. An error raised outside a command has none.
- An operation of the remote that a session runs (`operations::engine::run`, the `execute` command) opens a root span
  of its own inside the command's: `operation{op=safe_push operation_id=… tool=app subject=auth}`, the id of its
  record in the operations registry, its outcome and its entry in the journal ([Journal](git-operations.md#journal)),
  around its admission, its body and its end; its error leaves with that id, so the error, the journal and the lines
  of the run name one operation (`operations/src/engine_log_test.rs`). The same `in_current_span` carries the tally of
  what the operation costs (`sync_utils::operation_tally`) to the threads its git runs on.
- A thread starts without a span: `spawn_blocking`, a `JoinSet`, a scoped thread and `tokio::spawn` would log their
  lines outside the operation. A closure handed to another thread goes through `sync_utils::span::in_current_span(…)`,
  a future ends with `.in_current_span()` (`tracing::Instrument`); `crates/git-executor/src/thread_span_scan_test.rs`
  scans every call named `spawn` or `spawn_blocking` with an argument in the production sources, whichever receiver or
  path it has (`tokio::spawn`, `thread::spawn`, `tauri::async_runtime::spawn`, a `JoinSet`, a scope, a `Builder`), the
  argument read across lines as rustfmt lays a long future out, and exempts a file only with its reason and its number
  of hits (the pipe threads of a git process, `SyncTask::spawn`, which wraps the task itself, the mock server). So the
  branch builds of a sync, the integration detection, the file diff workers and the requests of a robot's progress log
  inside the operation of the command or the `brd` run. Two roots of their own outlive what started them and serve every
  window: the actor of a session (`repository_model::runtime::spawn_actor`) logs in `session{worktree prefix}` with no
  parent, and the checks and syncs it starts carry that span; the app's timer that sweeps the idle sessions
  (`Sessions::sweep_every`) logs in `session_sweep` with no parent.
- `tracing_log` (`src-tauri/src/tracing_log.rs`) makes the spans reach the log at all: without a subscriber the `log`
  feature of `tracing` hands an event to `log` without its spans. The subscriber formats each event with its spans,
  plus a line when a span starts (`FmtSpan::NEW`, as `tracing` wrote one per span before), and gives the line to `log`
  with the event's level and target, which `tauri_plugin_log` writes. A span open a second or longer writes one more
  line when it closes, `…:landing_needs: closed elapsed_ms=12034` (`SlowSpans`), so a slow step shows where its time
  went, not as a gap between the starts of its parts. The parsers of rust-analyzer (`ra_ap_syntax`, `ra_ap_parser`) log
  only their warnings: they open a span for each step of each file, and one landing check of a large repository wrote
  17 000 lines. The plugin rotates the file at a write past
  10 MB and keeps the three before it (the comment of `LOG_FILE_BYTES` in `src-tauri/src/lib.rs` is the one description
  of the retention, pinned to the plugin's version by `log_rotation_test.rs`), so the lines an `operation_id` of
  Activity names are still there days later. The devtools build keeps the subscriber of its plugin.
- `brd` opens the root span `operation{op, operation_id}` in `bd_cli::run` before the dispatch, `op` the words of the
  command (`lease get`); every `-v` line carries it, the lines of the sync's threads too
  (`crates/bd-cli/src/operation_test.rs`, under a global subscriber that sees every thread).

### Single flights, no async mutex

A read that other callers wait for (a token source, the search of a tool, the renewal of a sign-in, a read of
Patronus that two windows ask at once) is a single flight, never the guard of an async mutex held across it: the caller
that comes first leads and runs the read, the callers that ask meanwhile wait for its answer on a `watch`, and nothing
the read does (a process, a request, a file) holds a caller that asks for something else. `sync_utils::single_flight`
is the one form of it: its map of flights is a `std` mutex held only to join or to register; a leader that goes away
(its caller dropped) ends the flight, and the first of its joiners leads again. What should outlive the flight (a kept
token, a list in the object cache) is kept by the read before it answers, so a caller after it reads nothing again;
a long read keeps each part as it comes (the weeks of the Safe Push statistics, two at a time), so a canceled one
loses none of it. A joiner waits for nothing it could show meanwhile: the statistics publish the leader's progress on a
`watch` beside the flight, which a joiner shows while it waits, and what the leader read during the wait counts as
fresh for the joiner, so its Refresh asks for none of it again. A read whose callers each want an answer read after
they asked (the statuses of the CLIs: a window asks after an action ended or an install in a terminal) is a
`sync_utils::single_flight::NextFlight`: a caller while none runs leads at once, and the callers that come while one
runs share one follow-up that starts once it ended (one polled only after the follow-up ended takes the answer it
kept, which was read after it asked), the follow-up of the scheduler's reads
(`review_requests_follows_up`) for a read outside a session.
Where joining must be one step with reading a state (the renewal of `youtrack::service`: a lookup reads the token and
joins the renewal of its generation under the one lock of the state), the flight lives in that state. A `std` mutex is
held across no `.await` at all; one that a blocking write needs is taken on the thread of the write
(`spawn_blocking`). The concurrency scan (`crates/git-executor/src/concurrency_scan_test.rs`) fails on the guard of an
async mutex or read-write lock that lives across another `.await` of its scope, with no exemption
([Rust as the Domain Authority](rust-domain-authority.md), «Инварианты», 2), and on the guard of a `std` mutex held
across or handed to a call of git: a memo is locked to look up and to keep, never while git answers what it lacks
(`ContentMemo`), so a caller that wants something kept does not wait for another caller's git.

### A watch is a hint

A watch of the file system is a hint that something changed, never the guarantee that a change is told: on 2026-11-15,
with fseventsd at 100 % CPU for days, a watch of the operations registry told no change of the file for 28 s and more,
four of eight E2E sessions heard the stamp of a new lease only in one late batch, and every wait for an event hung until
the timeout of its runner. Three rules hold for every watch (`sync_utils::dir_watch`, the one helper of the `notify`
watches):

1. **Anything that may be a change is a wake.** An event names what may have changed, not all of it: `FSEvents` drops
   and coalesces events under load and tells it as `MUST_SCAN_SUBDIRS` (`need_rescan`) or as an event of the directory
   itself, and a rename over a file (`write_atomically`) may come as an event of its temporary name only. Such an
   event, an event of any name of the directory the waiter does not know, and an error of the watcher wake for every
   file the waiter looks at (`WatchedDir::wake_of`, `Wake::Any`); an event below the directory wakes none, and so does
   an open, a read or a close without a write: inotify tells every open of a file of the directory (`IN_OPEN`), the
   read of the waiter itself too, so a waiter that reads a file at a look would look again at its own read, for ever.
   For the same reason a waiter whose look takes a lock of the directory names the lock: the events of the lock, its
   holder record and the temporary file of the record wake it not (`WatchedDir::wake_of_except`, `TableWake`), as
   each take writes, renames and deletes the record, and the take of its own look would wake it again.
2. **Every wait on a watch has a bounded look of its own.** The waiter takes its first look before the watcher starts
   (`dir_watch::watch_from`, whose test holds the order, and the only source of `Fingerprints`, so no waiter can take a
   first look after its watcher):
   `FSEvents` registers a stream after `FSEventStreamStart` returned and from "now", so it drops a change of the first
   moments without telling it (a write 25 ms after the start, 3 of 40 rounds on notify 8.2.1), which the next look then
   finds. It looks again at least every `dir_watch::RECHECK` (2 s) without an event, and at once at a focus of a
   window, and acts on what a stat says changed since its last look (`Fingerprints`), whatever woke it:
   a look of the registry with its stamp and journal is four stats, with a read of `operations.json` when its stat
   changed or its last read is 2 s old (0.14 ms with the read at a load of 64), so a window of each watched repository
   shows an operation of another process or syncs for a stamp of `brd` within 2 s with no event at all, and an event
   of another file of the directory reads nothing.
3. **No caller waits for the start or the stop of a watcher.** `FSEvents` starts and stops a stream through
   fseventsd: on the loaded Studio (2026-11-25) a start took up to 1.4 s and a stop up to 5.2 s (median 157 ms and
   262 ms, under a millisecond on a quiet machine), and at the peak of a run of the whole workspace every test that
   opened a settings writer took 17 to 113 s, and a window that followed a prefix waited more than 20 s: the move of
   its channel stopped the watch of the session it left and started the one of the new session under the lock of the
   watches. A `dir_watch::Watch` starts its watcher on a thread of its own and stops it there once dropped; as an
   event is a hint, a watcher that starts late loses nothing that the looks do not find. A watch dropped before its
   thread ran starts none, and a watcher whose directory went before it started (the app data of a repository the
   test server deleted, ahead of a thread a load of 100 started late) is a debug line, not a warning: nothing is there
   to watch.

A test of a watch says which path it tests: the guarantee with a watch that tells nothing (`WatchConfig { events:
false }`, looks every 50 ms), the reaction to an event with events it gives itself (no look, no event of the system),
and one test of the events of the system, which writes what it waits for only once the stream told a write of its own
(a probe, written again until it is told) and fails with "no watch event" instead of hanging
([Fast Rust Tests](../contributing/rust-tests.md), "No test waits for FSEvents").

| Watch | Rule 1 | Rule 2 | Since 2026-11-15 |
|---|---|---|---|
| `operations::registry_watch`: `operations.json`, the stamp, the journal | a lost event yes, an event of another name or of the directory no | none: a focus or an admission read the registry alone, a stamp waited for a focus, a journal for its next change | both rules: a look every 2 s and at a focus, the first before the watcher, any event a look; since 2026-11-17 a look reads the registry only when its stat changed, a session joined, a focus asked, a read failed or its last read is 2 s old, and the next look comes when that read is due at the latest |
| `app_settings::watch`: `settings.json`, `repository-state.json` | a lost event yes, another name no | none: the next save of the writer | both rules: the writer looks every 2 s while nothing is due; no window at the start, as it reads both files once its watch started |
| `lease_pool::host_slots::TableWake`: the table of the host slots, the heavy turn | an error yes, a lost event and another name no (the rename of `heavy.json` came as its temporary file only) | yes: a look every 5 s (`WAIT_RECHECK`, `host_turn::RECHECK`) | rule 1; no window at the start, as each look reads the table; since 2026-12-01 a take of the lock of the table (the lock, its holder record and the temporary file of the record, `WatchedDir::wake_of_except`) wakes none: the take of the look of the head of the heavy queue woke it again, about 60 looks a second |
| `host-agent` `watch::Watch`: `events.log` and the directory of a run (kqueue) | a vnode event of a named file: no rescan, no fseventsd | yes: each wait ends at its timeout, then the follow reads the files | none |
| `fs_walk::changes::changed_since`: the history of a disk report | `MUST_SCAN_SUBDIRS` (with the drop that caused it) is that subtree to walk again; wrapped ids or a drop without a subtree refuse every measure (`Dropped`: a full walk) | the replays of every measure at once, by a deadline of 10 s; a late one keeps the saved bytes (`Late`) and walks them in the budget the other walks leave | since 2026-11-21: a reader that routes an event by the ancestors of its path keeps up with a replay of an overloaded `fseventsd` (a scan of the roots lost events, `UserDropped`) |
| the lease state, the companions, the epoch of a worktree | no watch: read by each command, look or stamp | | |
| the fixtures of the E2E server that write the registry or the stamp (`set_foreign_operation`, `stamp`) | | waited for the watch | each asks the watching sessions for a look at once (`Registry::look`) |

## Alternatives Considered

- **Async Process Spawning (tokio::process::Command)**:
  - Why not: While tokio::process::Command provides async process spawning, git operations themselves are still blocking I/O. Using async process adds complexity without performance benefit over std::process::Command with spawn_blocking

- **Blocking in Async Functions**:
  - Why not: Blocks async worker threads, ruins performance

- **Separate Thread Pool Management**:
  - Why not: Tokio's blocking pool is well-tuned and sufficient

- **Actor Model with Channels**:
  - Why not: Adds complexity without performance benefit

## Performance Considerations

- **Constraint**: Limited async worker threads (typically CPU cores * 2)
- **Solution**: Never block async threads, use blocking pool (max 512 threads)
- **Measurement**: Git operations move off async threads in <1μs

Thread pool characteristics:
- Async workers: Must never block, handle coordination only
- Blocking pool: Grows on demand up to 512 threads
- spawn_blocking overhead: ~1-5μs per call
- Parallel speedup: Near-linear for independent git operations

## References

- Implementation: `crates/app-api/src/commands.rs` - every command of the app, its body in a family of app-api
- Core functions: Synchronous functions called from commands
- GitCommandExecutor: `crates/git-executor/src/git_command_executor.rs`
- Tests: Much simpler without async - see any `#[test]` vs `#[tokio::test]`
- Related: [Tokio spawn_blocking docs](https://docs.rs/tokio/latest/tokio/task/fn.spawn_blocking.html)