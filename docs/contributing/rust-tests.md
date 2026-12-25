# Fast Rust Tests

**Status:** Active  
**Updated:** 2026-11-15  
**Tags:** [tests, nextest, fixtures, performance]

## Summary

The time of the Rust suite is the time of its git processes. A full run starts about 88,000 of them (3,851 tests, a
process each under nextest), and a test's time follows its count: a git process costs about 5 ms on a quiet Mac, 40 to
70 ms in a parallel run on the Studio (kernel time: one run spent 3,270 s in the kernel against 499 s in user code;
on 2026-10-29 the tests' time, 4,633 s, was 49 ms for each of their 93,839 processes) and about 80 ms on the Windows
runner of CI. The 20 slots of a run on the Studio stay full to its last seconds, so the suite takes the sum of its
tests' time divided by the slots: a class of tests counts by its sum ([Classes](#classes)), not by its slowest test.
So a fixture spends no process it can do without, a test waits for a state and never for time, and a change that adds
processes to many tests is measured with `pnpm perf:test-processes`, whose counts do not depend on the load of the
machine.

## Fixtures

- **A repository is one process**: `TestRepo::new()` is a `git init` (no template: the sample hooks were 17 files per
  repository) and its config appended to `.git/config` at once (`append_config`: the test user, `zdiff3`, no signing,
  no `core.autocrlf`, no background maintenance). Never a `git config <key> <value>` per key in a fixture: append them
  with `append_config` right after the init or the clone, while no git uses the repository. A bare repository of a
  test is `git init --bare --template=` and `disable_background_maintenance` (an append too); so are the repositories
  of the templates of `test_utils::repo_template` (`receive_hook` makes the `hooks` directory a test needs).
- **A clone is one process**: `clone_from` passes its config as `git clone -c`.
- **A commit is two**: `create_commit*` and `commit_with` run `add` and `commit`, and the id comes from the summary line
  `git commit` prints with `core.abbrev=no`. Never a `rev-parse HEAD` after a commit of your own; `commit_with(args,
  env)` commits what a test staged itself.
- **A history is two**: `TestRepo::with_history` (a new repository) and `commit_history` (on top of a branch) write
  any number of commits with one `git fast-import` and check HEAD out with one `read-tree` (`test_utils::history`):
  the commits `add` and `commit` would write, the same ids at the same times. Its objects stay in the pack of the
  `fast-import` (`fastimport.unpackLimit=0`): below git's limit of 100 objects, which no fixture reaches, git started
  an `unpack-objects` to write them loose, a third process of every history (the code under test keeps git's limit,
  [Git Operations](../design/git-operations.md)). `with_commits` and `commits_on` take an
  array and give the ids back as one (`let (repo, [base, fix]) = TestRepo::with_commits(&[…])`), `one_file_each`
  writes the array of commits of one file each; a `HistoryCommit` is `by` another author and `deleting` paths, as a
  `git rm` before it. `RepoTemplate::build` writes a template so: its
  commits, its stores and `origin/master` in one stream; another ref at the root, as `main` of `setup_test_repos`, is a
  `reset_to_root` of the stream, a ref at a later commit (a baseline moved between two commits) a `reset_at`. Its
  remote (`add_bare_origin_at` of `test_utils::remote_git`) is an `init`, a `pack-objects` of what a push of
  `origin/master` sends into the pack directory of the remote and an `update-ref` there: a push was six processes
  (itself, `receive-pack`, the client's `pack-objects`, `unpack-objects`, the connectivity `rev-list` and its
  `for-each-ref`), a template 12 → 6. A test of 100 commits went 203 → 5 processes. A commit between two steps of a
  test (a peer's commit during a resolve session, the commit after a sync) stays a commit.
- **A rename in case only is a tree in full**: under `core.ignoreCase` (macOS, Windows) `fast-import` takes a path of
  another case for the one of the parent, so `D dir/Foo.kt` and `M dir/foo.kt` keep the old name; such a commit starts
  with `deleteall` and lists every path (`repo_with_case_renames` of `crates/git-ops/src/worktree_update_test.rs`), or
  renames in the index (`git rm --cached`, `update-index --add --cacheinfo`).
- **The repository of a `brd` test is one history** (`crates/bd-cli/src/fixture_test.rs`): `repo_with_baseline`,
  `repo_on_baseline`, `repo_with_commits` and `repo_with_subjects` write the initial commit, `origin/master` at it and
  the commits a test makes before its first command in one stream, `origin` appended to the config: three processes
  for any number of commits. `repo_with_remote` and `Space::with_history` add one `git init --bare` (the URL of Space
  and `core.sshCommand` appended too), a case of the scenario table is one `Space::with_history` (`space_of`), and the
  Safe Push failures of `commit_dangling_reference` and its siblings are one stream on top of master
  (`on_a_new_baseline`). A `Space` of one commit went 11 → 4 processes.
- **The accio of the machine indexes without its model**: a test of the real accio (`indexed_by_accio` of
  `crates/file-diffs/src/accio_test.rs` and `crates/review-plan/src/test_support.rs`) builds its index in an
  `ACCIO_HOME` of its own, where accio found no embedding model and fetched it from the network: 6 of the 6.3 s of an
  index of two files (the `dense` stage of `ACCIO_TIMING=1`), each of the seven tests 13–24 s in a loaded run.
  `test_utils::accio_home` names no model and forbids the fetch, as accio's own fixtures do: the reads of a review ask
  no semantic search, and the index takes 0.1 s. It also gives accio empty homes to look for libraries in, not
  `ACCIO_NO_LIBS`: with that one accio calls an answer incomplete when the machine has a library, so the tests
  depended on the caches of the machine.
- **A git answers its version once per process**, whoever asks (`checked` of `git_executor::git_info`: `DISCOVERED` of
  the executor, `discover_for_cli` of `brd`, with or without `BD_GIT`), and the environment of the `brd` tests runs the
  git the fixtures discovered (`Environment::git`, Homebrew's first on macOS): one `git version` per test process,
  where a `brd` test asked two, three when `PATH` names an older git first. A new `GitCommandExecutor::new()` costs
  nothing.
- **The guard**: `a_fixture_starts_one_git_process_per_step` (`crates/test-utils/src/git_test_utils_test.rs`) pins the
  processes of a repository, two commits and a clone. `test_utils::process_budget::git_processes_of(|| …)` lists the
  git processes of any closure by subcommand, a fixture's and the code's alike (trace2 of the whole test process); the
  budget tests of an operation count its own executor (`counting()`, `assert_processes`).

## Time

- **No wall-clock limit decides an assertion.** A limit of the code under test (the 1 s of a line comparison,
  `DIFF_LIMITS`) runs out on a loaded machine and turns the answer into another one; the test gives the code a limit
  that no run reaches (`unhurried()` of `crates/file-diffs/src/service_test.rs`) and tests the limit itself with a zero
  budget. So do the deadlines of the host tests: `UNHURRIED` of `crates/host-client/src/testkit.rs` (a read of 2 s of
  the old timing turned a fake's reply that the load held back into a lost link), `DEADLINE` of
  `crates/host-link/src/channel_test.rs`, the handshake of `PROCESS_TEST_ENV`; a test whose subject is a deadline sets
  its own (a silent agent, the end of an upgrade, the cut of a slow handshake).
- **No assertion reads a measured time.** A line that says how long something took or waited ("exited with 3 after
  3.1s on the host", "waited 0 s for the heavy turn") says another number on a loaded machine. The code takes the time
  from a seam that the test sets where it can (`Client::with_step_time`, the `STEP_TIME` of
  `crates/host-client/src/testkit.rs`: the steps and the total of a run), and the test asserts the exact line; where it
  cannot, as in the lines of another process, the test compares its shape, `<time>` standing for any duration
  (`is_shape`, `starts_with_shape`, `contains_shape` of `test_utils::time_shape`). An exact time stays where the test
  gives it (a fake's steps, an injected `now`, the zero wait of the first line). A deadline test races no sleep.
- **Async code waits on tokio time, and its tests pause it** (`#[tokio::test(start_paused = true)]`): a sleep, a
  deadline and a poll of the code take the time of the test, which passes only when nothing else can go on, so a
  deadline passes exactly (`a_read_of_a_silent_agent_ends_at_its_deadline` of `crates/host-link/src/channel_test.rs`,
  `heartbeats_keep_a_waiting_request_alive` of `crates/host-client/src/run_test.rs`) and a load holds nothing back. A
  test on paused time talks over pipes in memory (`tokio::io::duplex`, `MemoryNet` of
  `crates/host-client/src/testkit.rs`), never over a socket: a loopback connect completes in the kernel, and the paused
  clock ran past a deadline of 60 s meanwhile (1 run in 3 of the channel tests). Whatever the fake waits for runs on the
  same runtime: a task of the test, never a thread. git on the blocking pool holds the clock still. A test whose real
  process or system call takes real time (`nc`, the resolver, the process tests of the agent) does not pause it.
- **A shell under SIGINT**: bash 3.2 of macOS can exit 130 without its `INT` trap when the SIGINT comes at the start
  of a foreground command (1 run in 300 under load, a plain `sh -c` too), and a command that the shell starts as the
  SIGINT comes never sees it (the agent of `brd-host` sends it SIGINT again a second later, and once more when its
  fork starts the program late). A test that needs the trap waits in `wait` (`trap '…' INT; sleep 600 & echo ready;
  wait`), which the SIGINT ends at once; a test of the code `130` alone runs no trap at all and becomes its program
  (`echo started; exec sleep 60`), which a SIGINT ends whenever it comes. `trap 'exit 130' INT; echo started; sleep
  60` lost its SIGINT under a load of 150 (`bd-host::cli`): the fork for `sleep` took it as the trap before its `exec`.
  A trap never `exec`s the program a test waits on: bash 3.2 may run a trap with SIGINT blocked, the program keeps the
  mask through the `exec`, and no SIGINT ever reaches it (`trap "exec sleep 600" INT`: 3 runs in 50 under a load of
  140, ended only by the SIGKILL of the grace time); the trap notes the SIGINT and the loop `exec`s after it.
- **The end that a test asserts is the only one that can come**: a test that X ends Y (a kill at a timeout, a cancel,
  a close, a deletion beside a stream) makes Y unable to end by itself before the limit of the test, and asserts the
  outcome: a fake that sleeps two minutes against a limit of one (`HANG` of `crates/sync-utils/src/child_process_test.rs`,
  the fakes of `claude`, `ssh` and `teamcity`), a fake agent that answers when the test ends or the client closes (the
  base sync and the `--head` refusal of `crates/host-client/src/run_test.rs`), a trickle that goes on until the agent
  cuts it (`a_slow_handshake_is_cut_at_the_deadline_…`). Where
  the old test asserted an end within 2–10 s, a loaded run took longer and failed.
- **A fake answers at a look of the code**, not on a clock of its own: the chunks of a pack come at the looks of
  `wait_for_pack` (its `stop`), a commit lands at its first look; a call that must wait shows its look by the gone user
  it lets go (`a_host_object_call_waits_for_an_upgrade_of_git_…`), a Refresh its join by its subscription to the progress
  of the read in flight (`a_read_with_nothing_to_ask_does_not_wait_for_a_running_read`); a watch tells by
  `is_pushed` after a wait that its kqueue ended it, not by a latency of 50 ms.
- **No sleep to wait**: wait for the state (a file a fake writes, a channel, `held`/`go` marks of a wrapped git as in
  `update_held_in_its_replay`, the exit of a process by its pid and start, `process_scan::is_running`). A wait of the code under test is a value of the test's environment
  (`Environment::lock_timeout` of the brd tests is 200 ms, the app's 10 s).
- **A held fake ends with its test**: a git, an upload-pack or an accio that waits for the `go` of its test waits in
  `test_utils::fake_executable::wait_for_file`, which also ends once the directory of `go` is gone and after ten
  minutes at most. A fake that waited for `go` alone looped on after a failed test that never wrote it, its temporary
  directory deleted (an `accio index` of `file-diffs`). A file that a fake writes for the test to read once it exists
  comes whole under its name (`> name.part; mv name.part name`): the shell creates the file of a redirection before
  its command writes, and a test read the niceness of `ps` empty (9 runs in 120 under load).
- **No silence is a state**: a test or a fixture that needs a session at rest asks it (`Sessions::quiet`: two asks in a
  row find nothing of the actor and no read of a fact in flight, and the actor handled nothing else between them;
  `Fixture::settled` of `crates/backend-host/src/corpus_test.rs`), never "500 ms without a patch": under `taskpolicy
  -b` a read of a fact came after such a silence in 3 of 6 runs of `page_test`, which then saw the view move between
  two subscribes.
- **Wait for the answer, not for a count before it**: a fake counts a call before the code under test has its answer, so a test that goes on at the count races the code (`counted` of `crates/repository-model/src/session_test.rs` saw the read of the inputs, and the next open joined the check that had not answered). The test waits for the outcome of its request, and a fake that answers late after its count (`late_answer`) makes the race happen in every run.
- **A FIFO releases a waiting reader only while its writer stays**: on macOS a reader that waits in its `open` of a FIFO
  misses a writer that opens and closes before the reader runs again, and waits for the next writer (about 1 in 200
  such releases on a loaded machine; the test hangs until nextest kills it). A test that holds a read on a FIFO, as a
  disk that hangs, keeps the writer open until the reader took a part of what it writes: `answer_hung_read` of
  `crates/operations/src/journal_test.rs` writes past what a pipe holds, and `during_fast_import` of a wrapped git
  keeps its writer until git read the stream.
- **A paused clock runs ahead of a socket**: the clock of `#[tokio::test(start_paused = true)]` jumps to the next
  timer whenever the runtime waits, for the socket of a request on its way too. A test of the timeout of a request to
  a fake over HTTP that starts paused times the request out before it reaches the fake when the machine is loaded
  (the wait for its arrival then hangs until nextest kills the test, or its count of arrivals is 0). Such a test
  starts with the real clock, drives its request until it reached the gate of the fake (`FakeGate::reached_by`),
  and only then calls `tokio::time::pause()` and `advance`s past the timeout:
  `a_get_that_timed_out_is_not_asked_again` (`crates/github/src/client_test.rs`), the same of YouTrack and Patronus.
- **No test waits for `FSEvents`**: the event log of the file system and a watch of it run behind the writes, far
  behind on a loaded machine (fseventsd at 100 % CPU: a watch of the operations registry told no change in 28 s, and
  the replay of a history that `changed_since` waited 0.5 s for came late every time). A wait for either hung
  until nextest killed the test at 300 s. A test gives the history instead of asking it (`disk_usage_core_with_history`
  of `crates/pool-disk`: the history since a measurement names nothing, then the changed file; a test through `brd`
  passes `--fresh` where it needs a walk), and a wait for what
  another process wrote into a watched file ends at a look of the watch, which a harness takes at the pace of the test
  (`Registry::watched_as` with a look every 50 ms: the app of `crates/bd-cli/src/cross_process_test.rs`). A test of a
  watch names the path it tests
  ([A watch is a hint](../design/async-patterns.md#a-watch-is-a-hint)): the guarantee with a watch that tells nothing
  (`WatchConfig { events: false }`, a look every 50 ms), the reaction to an event with the events it gives (`woken`,
  `TableWake::of_events`), and one test of the events of the system per watch, whose wait ends at a deadline with "no
  watch event" (`the_watch_of_the_system_tells_that_a_record_left_the_registry_with_no_look`). That test writes what it
  waits for only once the stream told a write of its own (a probe, written again until it is told): the watcher starts
  on a thread of its own (`dir_watch::Watch`), and `FSEvents` drops the changes of a stream's first moments, so a
  write right after the watch began may never be told (the settings writer of `two_processes_test.rs`, 80 s on the
  loaded Studio).
- **A runtime goes before the directories its work runs in**: a fixture drops its tokio runtime before its temporary
  repository (`Space` of `crates/bd-cli/src/remote_fixture_test.rs` declares it first), so the drop waits for the blocking
  work (a sync of the app, its git) while the repository is there. A git whose directory goes away under it scans the
  parent for it on macOS before it fails, 7 to 22 s in a temporary directory of 122 000 entries: the teardown of
  `cross_process_test` took 25 to 66 s where it takes 1.
- **A detached process goes before the directories it works in**: the supervisor of a run of the host agent runs in a
  session of its own and gives the slot back after `exit.json`, so neither the end of a follow nor the kill of `serve`
  ends it. In a run at load 30–45, 26 of the 50 tests with a `World` in `crates/host-agent/tests/serve.rs` and
  `crates/bd-host/tests/cli.rs` ended while a supervisor still gave back, and a run left going looped on in the slot of
  the removed home for its 60 s. Their `World` drops through `host_agent::teardown::settle_runs`: a cancel to each run
  that goes on, then a wait until no process outside the test's session names the home in an argument or works in the
  home or the repository; at 1 min (`SETTLE`) it kills what is left and fails the test
  (`the_end_of_a_test_leaves_no_process_of_its_runs`). A cancel must end a command within that minute: the agent of a
  process test has a grace of 20 s before its SIGKILL (`PROCESS_TEST_ENV`, 120 s on a host), so the longest way of a
  cancelled command to its end, with the end of its group and the drain of its pipes, is about 41 s; and the gate loop of
  the tests (`wait_for`, 60 s, as long as the waits of the tests that read its holder) traps SIGINT, as bash drops a
  SIGINT that comes as its `sleep` ends by itself. With no trap and the grace of a host, a dropped SIGINT let the command
  run to its end at the teardown's deadline, and the test failed at 63 s.
- **Commit times are the fixture's**: commits that must fall into different seconds, or a rewrite that must have a
  later committer time, get their dates (`create_commit_with_timestamp`, `GIT_COMMITTER_DATE` of the rewrite's git)
  instead of a wait for the clock. Two commits of one author with one subject share a `CommitKey` only within one
  second, so a fixture gives them subjects of their own unless the pairing is what it tests
- **A remote failure is asked again at once**: the clients of GitHub and Patronus wait a second before they ask again
  after a transient failure, and brd's environment of the tests sets no wait (`Environment::remote_retry_delay`); a test
  that fakes a 5xx still sees the retry.
- **The order of a run**: `.config/nextest.toml` starts the binaries whose tests take longest first, so the end of a
  run is short tests.

## Measuring

```bash
pnpm perf:test-processes measure --out notes.local/tp-before                 # the whole suite, a trace2 directory per test
pnpm perf:test-processes measure --out notes.local/tp-after -- -p sync-core  # nextest arguments after --
pnpm perf:test-processes summarize notes.local/tp-after --top 40             # by subcommand, by binary, the costliest tests
pnpm perf:test-processes compare notes.local/tp-before notes.local/tp-after
```

`measure` runs the suite with `scripts/perf/test-git-runner.sh` as the cargo target runner, which gives each test
process its own `GIT_TRACE2_EVENT` directory (macOS and Linux). It also splits the time of each test (JUnit) into its
time in git and beside git: a git process lasts from its `start` event to its first `atexit` by git's own clock
(`t_abs`), the time in git of a test is the union of those spans (several at once count once), and what is left beside
it is the test's own: its code, the start of the test process, the start of each git before git's clock runs (exec and
the loader) and its reap, and the test's waits. `summarize` prints both by subcommand and by binary, the tests with the
most processes and those with the most time beside git; `compare` the same of two runs. `pnpm test:perf` tests the script on trace lines of its own. On the Studio, a
`--fetch` of the output directory brings back `summary.json`, `junit.xml` and `run.log` (the trace files, named by the
test, do not come: `rm -rf <out>/traces` after the measure). The times of its run mean little: a time is measured on
the Studio (`brd-host run studio -- cargo nextest run --workspace`, [Studio Runs](studio-runs.md)) when nothing else runs there,
best as an A/B of two checkouts in turns. CI writes the 30 slowest tests of each platform and the time per binary into
the job summary (`scripts/slowest-tests.mjs`).

## Numbers

| Run | Git processes | Time | Where |
|---|---:|---|---|
| master `2e503b03` | 93,905 | 253 s (sum of the tests 4,908 s; user 499 s, sys 3,270 s) | the Studio, 20 slots, before monorepo lease checkouts loaded it |
| the fixtures of `50a26f0f` | 73,704 (−21.5%) | | traced on the developer Mac |
| A/B `09c39559` against `50a26f0f`…`6606cac4` | | CPU 1,048 / 1,024 s → 960 / 933 s (−9%); wall 302 / 244 s → 265 / 430 s | the developer Mac at load 60–190, two rounds in turns |
| a fetch and an update read the baseline once (`c4748d00`) | 75,265 → 74,157 | | traced |
| an operation reads its directories once (`650e296d`) | 74,299 → 71,600 | `brd sync` on the monorepo: full 157 → 156, unchanged 14 → 13 | traced; `pnpm perf:monorepo` |
| master `15bcb360` against `2e503b03` | 93,914 → 70,293 (−25%) | 232 / 279 s → 208 / 220 s, user CPU 482 / 479 s → 390 / 394 s | the Studio, two rounds in turns, the new runs at the higher load (11–14 / 41–65 against 17–24 / 41–79) |
| s16-4: `6d4194fa`, 3,740 tests (the tree of `s0a`, `66938306`, there: 227.7 s, 2,241 tests, load 3.7) | 93,839 | 234.9 s, the tests' time 4,633 s (bd-remote 954, sync-core 897, bd-update 427, bd-rewrite 284, git-ops 284, operations 280, bd-lease 246, update-core 228); again 268.4 s, 5,303 s (user 590 s, sys 3,227 s); beside the clippy of another checkout 465.1 s, 9,235 s | the Studio, `--profile ci --retries 0`; load at the start 13 (the `pnpm lint:backend` of another checkout from the first minute), 8 (31 over five minutes, no other run), 32; traced at load 27–122 |
| s16-6: the six binaries of `brd` and update-core (`-p bd-remote -p bd-update -p update-core -p bd-rewrite -p bd-lease -p bd-cli`), 637 tests, on `f431ca76` and with the fixtures of s16-6 | 48,962 → 44,688 (−8.7 %): bd-remote 21,246 → 19,050, bd-update 8,730 → 8,537, bd-lease 5,428 → 4,889, bd-rewrite 5,395 → 4,612, bd-cli 4,551 → 3,991, update-core 3,612 → 3,609; the fixtures' own processes before the first command of a test 7,611 → 3,833, `version` 1,242 → 753 | | the Studio, traced (`GIT_TRACE2_ENV_VARS=GIT_CONFIG_GLOBAL` tells the git of `brd` from the fixtures'), load 13–32 |
| s16-8: A/B of `abc5b20a` (3,799 tests) against the tree of `s0a` (`66938306`, 2,241 tests) | 88,459 → 88,897 (23.4 a test against 39.5); from s16-4 93,839 → 88,897 (−5.3 %): `add` 6,953 → 4,227, `commit` 6,058 → 4,297, `remote` 5,378 → 4,383, `config` 5,737 → 5,153, `version` 2,682 → 2,181, `fast-import` 3,745 → 4,560 | 219.3 / 231.8 s → 255.8 / 257.4 / 255.5 s (+10–17 %); the tests' time 4,003 / 4,263 s → 5,107 / 5,138 / 5,101 s, user 461 s → 568 s, sys 2,318 / 2,504 s → 3,215–3,287 s; traced, 48 → 60 ms of the tests' time per git process | the Studio, `--profile ci --retries 0`, the trees in turns (A B B A A B), load at the start 21–31 with no other run; two runs of `s0a` beside the full e2e of another checkout (293.8, 288.4 s) left out; traced at load 6.5 / 3.7 with the script of `abc5b20a` |
| s17-9: A/B of `a063a0d7` (3,851 tests) against the tree of `s0a` (`66938306`, 2,241 tests) | 88,459 → 87,911 (from s16-8 88,897 → 87,911); the binaries of the code of `s0a` (trial-check and update-core, split out of sync-core, with them) 88,459 → 77,022 for 2,241 → 2,645 tests; the repeated reads of the six binaries of `brd` 11,520 → 10,815 (16.1 processes a command against 17.0) | 229.3 / 229.2 / 229.1 s → 258.0 / 254.7 s (+11–13 %); the tests' time 4,199 / 4,215 / 4,193 s → 5,150 / 5,085 s, user 458–460 s → 569–574 s, sys 2,788–2,821 s → 3,574–3,615 s; traced, in git 26.2 → 27.4 ms a process, beside git 23.6 → 31.3 ms; the code of `s0a` 4,411 → 4,506 s of the tests' time (+2 %), 17 new crates 661 s (operations 304 s) | the Studio, `--profile ci --retries 0`, the trees in turns, load at the start 10.6–29.8 (the owner's LoginItems held a core); a run of each tree left out (beside another's lint; the first after a build in a new slot); traced at load 24.1 / 24.6 |
| 2026-11-02 census (`eb02aa68`, 4,124 tests; `pnpm perf:test-processes measure` on the Studio) | 91,802 (22.3 a test, s17-9 22.8) | the tests' time 3,088 s (in git 1,815 s); the suite 118 s wall on the Studio (`cargo nextest run --workspace`, beside a build of 1 min and clippy) | no class grew: the costliest subcommands by time are `fast-import` (4,693, 432 s) and `push` (707, 225 s), but a process of them costs 36 / 136 ms in sync-core and 232 / 532 ms in bd-remote and 286 / 459 ms in test-server, `init` 15 against 158 and 272 ms: the threads of the scenario table and of `every_template_builds` beside the 20 slots ([Classes](#classes), the scenario table), not the processes. A push to a local bare remote is six processes (itself, receive-pack, pack-objects, unpack-objects, the connectivity `rev-list`, `for-each-ref`; `maintenance.auto=false` already keeps `maintenance --auto` from starting); the shared bare inits went without their template (43.5 → 26.2 ms an init alone, `every_template_builds` 1.91 → 1.80 s alone) |
| 2026-12-02: the test threads (`6ba465b5`, 5,934 tests; `f4159770`, 5,944) | 141,991 traced (`pnpm perf:test-processes`, a test spends beside git mostly the start of its git processes: `sample` of bd-lease, bd-remote, bd-update and `serve` shows the test process waiting on the pipes of git) | `branchdeck.hostJobs` 6 of the Studio gave every command `NEXTEST_TEST_THREADS=6`: 330–333 s (the tests' time 1,989 s, user 738 s, sys 961–970 s) against 183–185 s at 20 threads (3,625 s, user 850 s, sys 1,653 s); 16 threads 187–188 s, 28 threads 177–178 s (load 35); the rebuild after a touch of `git-executor` (37 units) 31 s at 6 jobs, 21 s at 20. Since then `hostJobs` is 16, below the 20 cores the heavy turn counts. `every_template_builds` (14–15 s) ends a run at 20 threads, as test-server sorts last; a priority of its own moved the end to two tests of sync-core and did not shorten it (182.7 / 182.8 → 183.4 / 184.9 s) | the Studio, `--exclusive`, `--profile ci --retries 0`, in turns (6 20 20 6; then 20 20-without 16 28 28 16 20-without 20) |
| 2026-12-02: the series of `pnpm rust:affected` (`eb65e880`…`7f00c46e`, 27 commits, 5,944 tests) against its base (`8dec4b7f`, 5,763) | | at 16 threads 198.2 / 197.7 s → 201.9 / 209.2 s with 181 more tests; the 5,755 tests of both 3,055 / 3,048 s → 2,965 / 3,074 s of the tests' time, bd-remote 332 / 324 s → 217 / 225 s (a test per case of the scenario table), the rest within the noise. What a landing waits for fell by the 16 threads (332 → 188 s of a whole run) and by `pnpm rust:affected`, which runs only what a change reaches | the Studio, `--exclusive`, `--profile ci --retries 0`, in turns (new base base new) |
| 2026-12-02: the environment | | `TMPDIR` on a RAM disk (APFS, `nobrowse`): 200.0 / 195.7 s → 176.5 / 175.9 s (−10 %), the tests' time 3,178 / 3,110 s → 2,814 / 2,805 s, sys 1,619 / 1,601 s → 1,432 / 1,425 s, user unchanged (841 / 833 → 826 / 826 s), every large binary alike; a run left 12–23 MB on it. Since then a host gives its runs one by `branchdeck.hostRamDisk` ([Host runs](../guide/host-runs.md#the-temporary-files-of-the-runs-in-memory)). `debug = "line-tables-only"` for the crates of the workspace: the tests 195.8 / 196.4 s, the rebuild after a touch of `git-executor` (37 units) 22 / 21 s against 25 / 21 s: no gain, so the crates keep their full debug info | the Studio, `--exclusive`, 16 threads, in turns (D R L L R D) |

The wall times of a loaded machine say little: the load of the other sessions changed by a factor of three between
the runs of the first A/B. The process counts do not depend on it. What is left is mostly the code under test: about
three quarters of the processes are the operations' own git, of which the sync reads the facts of its fetch again (the
session of s7 of the rework is to own them). The last A/B shows where the count stops telling the time: the suite of
s16 starts as many git processes as the tree of `s0a` for 70 % more tests and still takes 10–17 % longer, because its
tests spend 60 ms of their time per process against 48 ms: in the kernel and the unoptimized code beside git (the
engine of `operations`, the scenario table, the crates of `brd-host`). s17 measured each of those classes
([Classes](#classes), [Beyond the processes](#beyond-the-processes)) and fixed the reads of a `brd` command, the
flushes and the waits of the host tests; the A/B of s17-9 places what is left: the binaries of the code that the tree
of `s0a` has cost what they cost there (+2 % of the tests' time for 18 % more tests and 13 % fewer processes), and the
run is longer by the tests of the 17 crates `s0a` does not have (1,206 tests, 661 s, about 33 s on 20 slots).

## Classes

What the suite spends, by class (B16 of [Rust as the Domain Authority](../design/rust-domain-authority.md): a full
run on a machine takes no longer than the tree of `s0a` there). Measured on `6d4194fa` (s16-4): the junit of the
first Studio run of the last row of [Numbers](#numbers) (234.9 s), `pnpm perf:test-processes` of the whole suite and
the argv of ten tests traced alone; the raw outputs are in `notes.local/s16-rust-budgets/` of the lease. The slots of
each run were full until its last 5 s, so a class costs what its processes cost, wherever its tests run; a fix is
made for a whole class and measured by `compare` before and after, never by weakening what a test checks.

| Class | Tests | Cost | Fix |
|---|---|---|---|
| **Commits one by one**: `create_commit*` and `commit_with` write a commit with two processes, `add` and `commit` | `each_restack_a_stack_problem_offers_removes_it` (`crates/sync-core/src/stack_operations_test.rs:136`, 30 commits, 223 processes); `a_free_call_in_another_crate_without_a_use_is_no_use` (`crates/trial-check/src/dangling_references_test.rs:511`, 18); `one_walk_tells_what_is_behind_and_the_fast_forward` (`crates/sync-core/src/detection_remote_status_test.rs:1009`, 15). The candidates are confirmed: commits in `detection_remote_status_test` 135 (24 tests), `update_project_test` 196 (52), `resolve_test` of bd-update 181 (44), `pick_test` of git-ops 96 (27), `dangling_references_test` 92 (23), `stack_sync_test` 81 (16), `sync_test` 72 (24), `branch_processor_test` 52 (15) | 13,011 processes (13.9 %): 6,058 commits; 1,138 tests write three or more (5,275 commits), 8,274 processes fewer at most if each wrote one history | s16-5: `with_commits` or `commits_on` for the commits a test writes before its operation, a commit between two steps stays. Traced before → after (`pnpm perf:test-processes`, the processes of a file): `dangling_references_test` 925 → 794, `detection_remote_status_test` 1,105 → 948, `stack_sync_test` 941 → 828, `sync_test` 665 → 610, `branch_processor_test` 813 → 752, `pick_test` 1,252 → 1,232 (and no `rev-parse HEAD` after a commit of `commit_at`), `resolve_test` 4,761 → 4,737; `setup_test_repos` writes `main` in its stream, one process fewer in each test of the seven other `detection_*_test` files (1,798 → 1,759) |
| **A process per file or per key** | `UpdateTemplate::build` adds each file alone (`crates/test-utils/src/repo_template.rs:1340`): 517 `add` of 770 processes in `e2e_templates_have_the_expected_update_states` (`crates/update-core/src/update_project_test.rs`, since 2026-12-01 a test per template, `the_e2e_template_…`); `configure_author` (`detection_remote_status_test.rs:74`) sets `user.email` and `user.name` per repository, 14 of the 115 processes of `one_walk…`; `Space::new` (`crates/bd-cli/src/remote_fixture_test.rs:38`) sets `core.sshCommand` and the URL of `origin` twice after its init | `config` 5,737 processes (6.1 %), with the one read of each operation among them | s16-5: one `add` per commit and the config, the remote and the upstream of `UpdateTemplate` appended: `update_project_test` 2,867 → 2,316, `templates_test` of test-server 871 → 356; the authors of `detection_remote_status_test` and the settings a test writes before its operation appended (`branchdeck.resolveByWords`, `branchdeck.symbols` of a new repository, branch descriptions) |
| **Several repositories in one test** | `every_template_builds` (`crates/test-server/src/templates_test.rs:38`): 90 `init`, 861 processes, 18.5 s; `e2e_templates_have_the_expected_update_states`: 10, 770, 33.9 s; `the_rules_are_read_only_for_a_push_into_an_approved_pull_request` (`crates/bd-remote/src/safe_push_test.rs:779`): five `Space`s, 248, 36.9 s, the slowest test; `a_head_moved_between_two_reads_of_a_rewrite_computes_it_once_more_under_the_lock` (`crates/sync-core/src/repository_lock_test.rs:331`): six in a loop, 341, 18.0 s | 36 tests with four `init` or `clone` or more beside the scenario table: 5,835 processes (6.2 %), 319 s | s16-5: each repository from one stream (a history, a template); a case of a loop becomes a test of its own only where it shares nothing with the others: a split alone moves the time to another slot |
| **The scenario table** | `crates/bd-remote/src/scenario_test.rs`: 9 tests over the cases of `crates/domain-policy/cases/` (120 at the measure, 130 on 2026-11-16), the cases of a test in at most one thread per core, each taking the next case (`answers`; each case in a thread of its own until 2026-11-16) with its own `Space` and the commands of `brd` beside the session of the app; `the_next_step_row_cases_answer_alike_in_the_app_and_bd`: 35 cases then (38 now), 3,270 processes, 28.8 s | 10,347 processes (11.0 %), 181 s. bd-remote starts first (a priority binary), and its 120 threads beside the 20 slots made a git process cost 70–159 ms in the 20–60 s of the run against 41–57 ms in the rest: the 22 tests of `status_test.rs` (19–38 processes each; `brief_status`, :407, 11.2 s) ran then | s16-6: the repository of a case is one history (`space_of`: its commits in the stream of its `Space`, its settings appended), the fixtures' processes of the six tests 1,636 → 631, `the_next_step_row…` 3,271 → 2,975. The rest is what the table compares: the sync and the reads of the app's session and of `brd` over one repository, and the commands that put the case's branch on its remote or its robots on the built tips. s17-6 measured the width ([Beyond the processes](#beyond-the-processes), the five priority binaries on the Studio): the table costs its neighbours 265 s of junit and the five 21 s of wall (s17-2, load 17–29), after s17-3…s17-5 233 s and 20 s (1,912 s of the others with it against 1,679 s without, 106 / 86 s wall, sys 1,457 / 1,195 s, load 6–34); its nine tests take 164 s in that run against 100 s alone, `the_next_step_row…` 37.5 against 17.9 s, far under the slow-timeout of 60 s. 4 cases at once give the neighbours 70 s back and the table takes them (the sum −1.4 %, the wall the same), and `worker_threads(2)` of `RepoContext::runtime()` changes nothing, with the bound or alone: the threads of a group stay, and so does the runtime. The priorities of `.config/nextest.toml` stay too: a full run keeps its 20 slots full to its last second, and its last test takes 4.4 s. 2026-11-16 (#237): `the_next_step_row…` failed 1 of 30 runs beside eight suites of bd-remote on the Studio (`row-1-syncing` answered row 11): the sync sends `BaselineStatus` from its blocking pool beside the grouping, and `UntilGrouped` tested and cleared its mark outside the lock of the table, so an event beside the grouping cleared it and the table took the rest of the sync; it folds an event only while the table, under its lock, still says `Grouping` (0 of 30 after). A failed case names its `given`. The bound by the cores: 3,024 → 3,006 processes (the same), 52.8 → 31.5 s of git summed, 4.2–5.6 → 4.1–5.2 s alone, one Studio run of the measure, three runs alone and the 30 under load 16m59s → 11m06s. 2026-12-01: a test per case (`scenario_cases/<group>.rs`, the groups modules of their old names, `the_case_tests_are_the_cases`), so nextest is the one scheduler of the cases, a filter runs one case and a failure names it; not for the sum, which the bound above already took: 145 tests of 1.3–6.6 s on the Studio at load 29, the group of 45 s gone |
| **The reads of a `brd` command before its operation** | each command resolves the repository (`rev-parse --show-toplevel`), reads `config -z --show-scope --get-regexp`, `symbolic-ref HEAD`, `remote -v`, the upstreams (`for-each-ref`), the commit list, `remote get-url --push origin` and `.space/repository-settings.json`, and a command of the remote syncs first: `another_remote_is_compared_with_as_origin_is` (`crates/bd-remote/src/push_test.rs:565`) runs six commands in 150 processes, five or six of each read. Some read one fact more than once: `symbolic-ref HEAD` 17 times of 194 processes in `a_rename_and_a_delete_resolve_with_a_take` (`crates/bd-update/src/resolve_test.rs:1178`), 19 of 171 in `a_lease_pick_lands_the_commits_on_the_home_branch_and_the_lease_follows` (`crates/bd-lease/src/lease_pick_test.rs:50`) | the tests of bd-remote, bd-update, bd-rewrite, bd-lease and bd-cli beside the scenario table: 555 tests, 35,021 processes (37.3 %), 1,927 s of the 4,633 | s16-6, traced with the git of `brd` told apart (`GIT_TRACE2_ENV_VARS=GIT_CONFIG_GLOBAL`: only the environment of `brd` sets it): of the 48,962 processes of the six binaries 35,374 were `brd`'s, 2,074 commands in 564 tests, 17 a command; 13,588 the fixtures' and the tests' own checks. The fixtures' part went to 9,332, `brd`'s stayed (35,356): the repositories as one history (the previous rows) and one `git version` (the next row). What a command reads more than once is the code under test and stays the measured floor: 11,180 of its processes repeat a read of the same command, mostly the guard before the lock, the witness under it and the check before each ref move of a pick or an update (`HeadRef::ensure`, `files_follow`: `symbolic-ref HEAD` 1,066 of 2,129), which [Lock spans](../design/git-operations.md#lock-spans) require, and a second sync where the scenario table runs the app's session beside `brd` on one context. No test spends a wait of its environment: a lock waits its 200 ms only where a test holds it, a retry of GitHub or Patronus waits none, the fakes start no process. s17-3 (the six binaries traced as above on this tree, before and after, 650 and 651 tests; counts only, on the MacBook beside other agents' runs): a command reads HEAD's branch, the remotes with their push URLs and the baseline once (`RepoContext::command_facts`, `baseline`, forgotten after a wait for the lock) and passes them to its sync (`SyncOptions::facts`), its grouping and the fetch of the target; the push URL of `origin` comes from the same `remote -v`. The git processes of the six binaries 45,369 → 44,028, `brd`'s 35,882 → 34,545 (16.9 → 16.3 a command); the repeated reads 11,570 → 10,632: `remote get-url --push origin` 208 → 1, `remote -v` 639 → 326, `symbolic-ref HEAD` 1,113 → 816. Of the repeats 5,998 (5,327 after) are the scenario table's, where the cases of one test run in threads of one process and the segments of their commands interleave in its trace: no command repeats them; the rest, 5,572 → 5,305, is the guard, the witness and the check before each ref move of a pick or an update (s17-4), a transaction per step and the `fast-import` per branch. s17-4 (traced the same way, 651 tests, the MacBook at load 22–28 beside other agents' runs, counts only): a move of HEAD reads it only under git's locks (`symbolic-ref` inside `RefTransaction::commit_while`, once more only when `prepare` fails) and refreshes the index only before it (`read-tree -u` records the stat data of what it writes), and `brd fold` hands the range of its plan to its core (`FoldRange`). The git processes of the six binaries 44,028 → 43,607, `brd`'s 34,545 → 34,196 (16.3 → 16.1 a command), the repeated reads 10,632 → 10,350: `symbolic-ref HEAD` 1,842 → 1,709 in all, `update-index --refresh` 416 → 294. What is left is the floor by design, not a second listing: the `rev-list` walks of the remote status are one per branch and range (`sync_core::remote_status`), the marks of interrupted moves one `rev-parse` per worktree, the guard of the check after the fetch of an update reads HEAD again across the network, the witness under the lock and the `symbolic-ref` under git's locks are what [Lock spans](../design/git-operations.md#lock-spans) require, then a transaction per step, the `fast-import` per branch and a `cat-file --batch` per phase; `log -1 --format=%T %ct` repeats only in the scenario table, whose cases interleave in one trace |
| **Waits for time** | `a_pick_waits_for_the_index_lock_of_another_process_and_then_lands_with_its_files` (`crates/git-ops/src/pick_test.rs:604`: the lock goes after 500 ms); the real timers of nine host tests in `crates/host-client/src/run_test.rs` and `crates/host-agent/tests/serve/{pack,signals,upgrade,link}.rs`, 3.3–9.3 s each (`heartbeats_keep_a_waiting_request_alive`: four heartbeats a second apart, 4.5 s; `a_silent_agent_times_out_after_the_reconnect_window`: 4.7 s; the four host crates 152.4 s of junit, 10.9 s wall on the Studio at load 4.5); the windows of a negative in `crates/host-agent/tests/serve.rs:533` (0.5 s) and `serve/lend.rs:144` and `:207` (1 and 0.5 s); `a_stopped_git_ends_every_process_it_started` (`crates/git-executor/src/git_command_executor_test.rs:378-382`, 0.7 s, Windows only). The 10 ms polls of `crates/bd-lease/src/clones_lock_test.rs` wait for a state and stay | with the next class, the 48 tests of 20 processes or fewer that took 2 s or more: 179 s (3.9 %) | s16-5: the wait for a mark of the fake or for the state (`held` / `go`); a window of the code under test a value of the test's environment. Done: the lock of `a_pick_waits…` is held open, so the wait never takes it for one that no process owns, however late its holder lets go (the old lock nobody had open went after 500 ms; a thread late by 2 s under load let the wait remove it, and the test's own removal failed), and it goes 100 ms after the wait starts; `a_stopped_git_ends_every_process_it_started` waits for the exit of the alias's shell, whose Windows pid and start it reads at its first line (`/proc/$$/winpid`, `process_scan::is_running`), with a limit of 60 s that no run reaches, where it slept 0.7 s and counted beats (a stop that ends the launcher alone fails it, checked in the Windows VM). s17-7: each wait of the code under test that a host test reaches is a value of its environment, the agent's in `crates/host-agent/src/tuning.rs` (`BD_HOST_TEST_*`), the client's in `Timing` (`crates/host-client/src/lib.rs`, now with the interrupt poll and the window and grace of a cancel that were constants of `run.rs`); the fakes wait for a state (the third heartbeat, the run's word, a flag the test sets at the end of the run). After, on the Studio at load 11.8 (the four crates 133.2 s of junit, 9.3 s wall): `a_silent_agent…` 4.69 → 1.31 s, `heartbeats_keep…` 4.53 → 1.23 (a heartbeat every 100 ms, twice the read deadline of 300 ms), `an_agent_that_ends_during_the_follow…` 3.71 → 1.16, `a_slow_agent_reader…` 3.33 → 2.17, `a_process_that_the_command_leaves_in_its_group…` 6.62 → 1.94, `a_slow_handshake…` 4.05 → 2.15, `a_new_event_reaches_the_follow_in_less_than_50_ms` 3.89 → `a_new_event_is_pushed_to_the_follow_on_macos_and_polled_elsewhere` 1.13, `the_chunks_of_a_pack…` 9.32 → 5.03; `an_upgrade_swaps_the_binary…` 5.68 → 5.84 waits for no time (no drain, polls of 200 ms): its 4.1 s alone go with its binary of 35 MB, sent twice and hashed by the debug build. Floors: the pack test keeps a stall of 1 s and the word of the run at twice it (4.3 s alone; 780 of 780 under 16 `yes`); the read deadlines of a request (10 s) and of a pack (60 s) and the drain poll of `crates/host-agent/src/serve.rs` stay constants, no test waits for them. host-client `--stress-count 10` beside 16 `yes`: 710 of 710. 2026-11-10: the windows of a negative went, each test waits for the state that says nothing more comes: the third run's ticket in the queue of the lend table with both slots lent (`two_runs_of_one_affinity_run_in_parallel_and_a_third_waits_for_a_slot`), the round of the keeper that holds the relief or the failed fill back (a line per round with `BD_HOST_TEST_KEEPER_ROUNDS`; a broken backoff fails both keeper tests at their wait, where the old window of 1 s passed under load before a second relief or fill came), and the fourth look of a lock wait past its bound of 100 ms (`a_rewrite_of_the_app_waits_while_a_live_holder_holds_the_lock_and_runs_after` of sync-core, where it slept 300 ms); `heartbeats_go_on_while_the_follow_thread_is_held_in_a_file_read` counts five heartbeats of the held follow, not the ones of a second (three stress loops of host-agent at once at background QoS: 21 of 24 iterations got 4 before, 24 of 24 passed after). The 0.5 s of `a_run_waits_while_homebrew_upgrades_git_and_its_command_gets_the_git_of_the_host` is the length its phase `git` must reach, no negative |
| **CPU of the unoptimized build** | `test_large_stdin_and_stdout_do_not_deadlock` (`crates/git-ops/src/git_command_test.rs:60`): 5 processes, 12.5 s; `a_diff_costs_one_list_and_one_cat_file_then_nothing` (`crates/file-diffs/src/service_test.rs:160`): 13, 12.3 s; `fetch_reports_progress_until_the_last_stage_ends` (`crates/update-core/src/update_project_test.rs:716`, 150 files of 64 KiB of noise): 32, 12.5 s; `the_patches_of_a_large_table_cost_less_than_its_events` (`crates/repository-model/src/state_test.rs:252`): 9.1 s | in the 179 s above | s17-8 measured `opt-level` for the dependencies (`[profile.dev.package."*"]` of `Cargo.toml`, the crates of the workspace at 0) on the Studio: a cold `cargo nextest run --workspace --profile ci --retries 0` in a new `CARGO_TARGET_DIR` (the build and the run under `/usr/bin/time -p`), then the warm run alone, the two profiles in turns (A B B A, load 7.7–33, nothing else on the Studio): today 321.5 / 325.3 s cold (the build 86 / 102 s), 232.2 / 229.4 s warm; `opt-level = 2` (574 units) 356.5 / 366.6 s cold (the build 128 / 129 s), 232.7 / 227.9 s warm. It shortens what spends its CPU in a dependency: `an_upgrade_swaps_the_binary…` (`crates/host-agent/tests/serve/upgrade.rs`, `sha2` over the 35 MB binary) 6.1–6.3 → 4.4–4.6 s, trial-check (tree-sitter) 233–240 → 221–223 s of junit, host-agent 79–82 → 70–75 s; not the four tests here (8.6–12.8 s either way), whose CPU is the workspace's own code and git's. `opt-level = 1` builds as long (127 s at load 28–40) and ran only beside the user's video apps on the Studio (warm 215–482 s, left out); its best warm run and its build are still longer than today's cold run. The profile stays: neither the cold run nor the warm one is faster. 2026-11-10: every client command of `brd-host` hashed its own executable at its start (`this_build`), 40 MB of the debug build: 80 of the 88 ms of a `brd-host runs` alone, 3–9 s of each command of 30 copies of a test at once at background QoS; `follow_cancel_fetch_forget_and_runs_answer_the_runs_of_the_agent` (`crates/bd-host/tests/cli.rs`, ten commands) took 130 s in a full run on the Studio at load 208. Only a run (the line that names another build of the host) and a hello (`same_build`) read the SHA-256, so only they hash: the test 2.3 → 1.4 s alone, 62.8–64.4 s → 11.4–17.0 s for the 30 copies (two rounds in turns); its cancelled command is one `sleep` until SIGINT instead of a loop that started a `sleep 0.05` every 50 ms 2026-12-02: `serve` still hashes its own binary at its start (the listening file and the hello name it), so `sha2` alone builds at `opt-level = 3` (`Cargo.toml`, 5 s of a build): `-p host-agent -p bd-host` on the Studio, the two in turns (A B B A, load 7–10), the tests of `serve` 127.3 / 130.2 → 119.4 / 120.4 s, of `bd-host::cli` 39.5 / 39.9 → 36.2 / 36.7 s, the run 37.3 / 37.4 → 33.1 / 34.5 s. 2026-12-04 (alone, before and after in turns, B A A B B A, this MacBook at load 57–170 beside other agents' runs, so user CPU is the measure): `test_large_stdin_and_stdout_do_not_deadlock` spent its time not in its pipes but in git, which opened a loose object for each of its 50,000 lines of `cat-file --batch-check` and wrote each answer unbuffered; it asks for the empty tree with `--buffer`, the same 50,000 lines both ways, sys 1.65–1.75 → 0.02 s, 9–16 → 0.05 s; the export of the TypeScript bindings (`src-tauri/src/bindings_test.rs`) spent 1.08 s of CPU in `specta_serde::validate`, so `specta`, `specta-serde`, `specta-typescript` and `tauri-specta` build at `opt-level = 3` (`Cargo.toml`, a rebuild of the crates that use specta once after the change): 0.18 s, and `every_command_of_the_bindings_answers_a_result` reads the committed bindings, which the other test holds to the export, instead of a second export |
| **Races under load** | the traced run at load 27–122 (three suites on the Studio at once) failed four: `a_lock_that_a_process_has_open_stays_and_the_answer_names_the_process` (`crates/git-ops/src/index_lock_test.rs:106`: no holder named within the `retry` of 1 s), the two other lock tests of that file (24 and 46 s), `the_chunks_of_a_pack_keep_its_run_waiting_and_a_start_without_them_ends_at_the_stall` (`crates/host-agent/tests/serve/pack.rs:82`); in s16-3 at load 42.7, `a_window_that_watches_a_kept_session_anew_syncs_it_when_the_inputs_changed` (`crates/repository-model/src/session_test.rs:1526`: 2000 polls of 5 ms) | a failed run (in CI a pass on a retry fails it too) | Done (the review of s16): no limit of the clock decides them ([Time](#time)). The lock tests failed on a limit of the code: the `lsof` that names who has the lock open took more than its 10 s at that load (160 ms alone), so no holder was named and no ownerless lock removed; the holders are the file descriptors of each process, read through libproc in the process (`processes_with_open_file` of `crates/sync-utils/src/process_scan.rs`, 35 ms for 1000 processes), with no limit. The waits of the tests end by their state, at a limit no run reaches (`UNHURRIED`), and the holder of `a_step_blocked_…` lets go after the log line of the wait: before it, the refused step finds no lock and stands refused. The pack test sends its chunks until the run says that it waits, which a run says only after twice the stall time (`BD_HOST_TEST_PACK_SAY_MS`), so its line is the agent's word that the chunks kept the wait alive, however late the wait started (s17-7: chunks for the stall time after a line said at the start still lost to a late start of the wait in a full run); the end at the stall is told by its message, not by 20 s. `a_have_sends_heartbeats_while_it_waits_for_an_upgrade_of_git` ends the upgrade of git at the third heartbeat of its `Have`, where a thread of the test ended it after 600 ms and the test counted at least three heartbeats of 100 ms: under load the reply came before the third one. `counted` of the model saw the count of a check before the session had its answer, so the next open joined that check with the inputs before the commit: the test waits for the answer of an open, its host answers 50 ms after the count (`late_answer`), so a wait for the count fails every run, and the polls end at 1 min, not after 2000 of 5 ms. Beside 40 `yes` on the Studio (load 7 → 38), these tests, the lock tests of `pick_test` and the holders of `process_scan_test`, `--stress-count 20`: 220 of 220, the slowest lock test 2.6 s (it failed at 46 s before). 2026-11-10: `the_keeper_keeps_the_minimum_free_space_once_per_volume_and_waits_after_a_relief_that_left_it_low` (`crates/host-agent/tests/serve/lend.rs`) failed a full run on the Studio at load 435 at its 60 s: it wrote the minimum of its two repositories one after the other while the keeper ran a round every 100 ms, a relief round that read the first before its write and the second after it relieved only the second and held the next relief back 15 min, so the line of the first never came. Under load the window was wide: the fill of the slots took 12–17 s, the keeper's rounds beside it 10 git processes each, the start of `serve` 5–6 s, the relief 5–7 s (30 copies at once at background QoS on the MacBook, 14 and 22 of 30 passed; alone it failed once with the timing lines of a measurement). The test fills the slots in process before `serve` (`World::fill`, with the git config of the agent's home), writes both minimums, and `serve` relieves both in its first round: 115 → 64 git processes, 1.9 → 0.8 s alone, 60 of 60 under the same load in 6.4–11.0 s (the copies that passed before: 10.2–19.9 s). The same day the 3 s deadline of a handshake of the agent cut the handshakes of the `brd-host` processes of the tests of `crates/bd-host/tests/cli.rs` that the load held back ("the connection … failed: the other end did not answer in time" in the log of `serve`, "unreachable" or a reset at the client): six stress loops of bd-host at once at background QoS failed 10 of 36 iterations (26 tests). `PROCESS_TEST_ENV` gives the process tests a deadline of 60 s, and `a_slow_handshake_is_cut_at_the_deadline_…` sets its own 1.5 s: 36 of 36. Then `a_cancel_in_the_queue_of_the_host_slots_ends_the_run_before_its_command` failed 1 of 4 iterations of a stress on the Studio: the supervisor of the cancelled run writes its `exit.json` and only then gives its ticket back, so the queue read after the follow of the other run could still hold it (a delay of 2 s before the give-back fails it every run); it waits for the empty queue. The chunks test of `supervise_test.rs` failed 2 of 100 iterations there (a thread that noted a chunk every 100 ms against a stall of 500 ms): its client answers at the looks of the wait. The upgrade test ran out of the 10 s of the check of a staged binary under 4 throttled loops (`BD_HOST_TEST_SELF_CHECK_MS`, 60 s in `PROCESS_TEST_ENV`) |
| **The discovery of git in each test process** | every test process that runs git asks `git version` once (`DISCOVERED` of the executor) | 2,682 processes (2.9 %); a `brd` test asked two (the executor's `DISCOVERED`, then `discover_for_cli` of `brd`) | s16-6: each git answers its version once per process (`checked`, `a_git_answers_its_version_once_per_process_and_a_failure_is_asked_again` in `crates/git-executor/src/git_info.rs`) and `brd` of a test runs the fixtures' git: `version` of the six binaries 1,242 → 753 |

## Beyond the processes

The tree of s16 starts as many git processes as the tree of `s0a` and still takes longer (B16 of [Rust as the Domain
Authority](../design/rust-domain-authority.md)), so s17-2 split the time of every test into its time in git and beside
it ([Measuring](#measuring)) and measured each suspect on the Studio with throwaway builds (empty tests, switches read
from the environment; never committed). The raw outputs are in `notes.local/s17-test-suite/s17-2/` of the lease.

**Both trees traced** on 2026-10-30, one after the other with no other run on the Studio (`--profile ci --retries 0`;
the load at the start 24.8 for this tree, after the E2E of another checkout, and 17.3 for `s0a`, after this tree):

| | `s0a` (`66938306`) | s17-2 (`a81a9835`) |
|---|---:|---:|
| tests; git processes | 2,241; 88,459 | 3,800; 88,918 |
| wall, user, sys | 239.2 s, 474 s, 2,481 s | 278.1 s, 584 s, 3,048 s |
| the tests' time | 4,233 s | 5,452 s |
| in git (while one of its processes ran) | 2,214 s, 25.0 ms a process | 2,654 s, 29.8 ms a process |
| beside git | 2,019 s, 22.8 ms a process | 2,798 s, 31.5 ms a process |
| beside git: the tests without git | 1,035 tests, 142 s (137 ms a test) | 1,966 tests, 236 s (120 ms a test) |
| beside git: the tests of 1 to 19 processes | 146 tests, 69 s (34 ms a process) | 587 tests, 322 s (51 ms a process) |
| beside git: the tests of 20 processes or more | 1,060 tests, 1,809 s (20.9 ms a process) | 1,247 tests, 2,241 s (27.1 ms a process) |

Both halves grew: git itself runs slower in the run of this tree (by git's own clock `rev-parse` 6.9 → 10.9 ms,
`symbolic-ref` 7.0 → 13.9, `for-each-ref` 14.0 → 25.0, `log` 14.4 → 27.7, `version` 1.3 → 2.7), and every test spends
more beside its processes. Neither is a burst at the start: a git process costs 48–67 ms of test time in every 30 s of
this tree's run, 40–53 ms in the run of `s0a`. The binaries of `brd`, in git and beside it per process:

| Binary | Tests | Processes | Test s | In git, ms a process | Beside git, ms a process |
|---|---:|---:|---:|---:|---:|
| bd-remote | 99 → 141 | 10,150 → 19,037 | 462 → 1,089 | 21.8 → 33.7 | 23.7 → 23.5 |
| bd-update | 72 → 100 | 9,387 → 8,537 | 369 → 504 | 15.9 → 28.5 | 23.3 → 30.6 |
| bd-rewrite | 98 → 116 | 7,023 → 4,935 | 285 → 364 | 17.6 → 39.4 | 22.9 → 34.3 |
| bd-lease | 37 → 106 | 2,170 → 4,876 | 107 → 282 | 16.8 → 21.2 | 32.6 → 36.7 |
| bd-cli | 56 → 113 | 2,954 → 4,182 | 116 → 251 | 16.1 → 30.0 | 23.3 → 29.9 |
| operations (new) | 146 | 6,535 | 335 | 26.0 | 25.2 |
| sync-core | 813 → 513 | 29,403 → 18,596 | 1,452 → 1,005 | 24.5 → 27.1 | 24.9 → 27.0 |
| git-ops | 270 → 322 | 7,467 → 6,032 | 320 → 334 | 19.1 → 26.4 | 23.8 → 28.9 |

Inside a test its git processes run one after another (the sum of their spans over their union is 1.0–1.2 in every
binary but bd-remote 2.7, repository-model 2.9 and test-server 2.4; in `s0a` test-server ran 13,688 processes 26 at
once), so a git that runs longer by its own clock is not a test that runs several at once: it is the machine. Each
suspect, measured on its own (the Studio, `--profile ci --retries 0`, the load at the start named; nothing else ran
through `brd-host` unless said):

| Hypothesis | Measurement | Verdict | Step |
|---|---|---|---|
| The start of a git process costs more from a large test binary, from one with many threads or much memory | a test spawns `git --version` 200 times: bd-remote (190.8 MB) 5.5 ms, sync-utils (7.9 MB) 6.0 ms; beside 120 parked threads 5.3 / 6.2 ms; with 256 MiB touched 5.6 / 6.0 ms; the same test inside a full run 12.5–31.4 ms (load 22–41) | no: the binary, its threads and its memory do not change a spawn, the load of the run triples it. The kernel time per process is the contention of 20 full slots, which grows with all that the tests do | none of its own: every class below lowers it |
| A test process costs more without git | 50 empty tests: bd-remote 22 ms a test, sync-utils 16 ms (junit); beside a run of sync-core 60 and 40 ms | the floor of a process per test; 1,559 tests more than `s0a` are 25–95 s of the tests' time | none: nextest runs a process per test |
| The scenario table's threads slow the binaries that start with it | the five priority binaries (load 17–29): as they are 2,177 / 2,155 s of junit (the others 2,005 / 1,997 s), 112 / 111 s wall, sys 1,296 / 1,311 s; without the table the others 1,736 s, 90 s wall, sys 1,114 s; with 4 cases at once 2,135 s (others 1,930), 110 s; with 4 and `worker_threads(2)` 2,153 s (1,945), 111 s; with `worker_threads(2)` alone 2,146 s (1,984), 110 s | the table costs its neighbours 265 s and the five 21 s of wall; a bound gives the neighbours 70 s back and the table takes them: the sum −1.4 %, the wall the same; the workers of the runtime change nothing | s17-6 records the numbers in [the class](#classes) and changes nothing |
| LMDB flushes the drive at each commit (`F_FULLFSYNC`), and so does each durable write (`sync_all`) | a full run with both and without (throwaway `NO_SYNC \| NO_META_SYNC` and no `sync_all`), in turns, load 22–41: 257.3 / 256.8 s against 240.2 / 243.5 s; 2,915 / 2,920 commits of the cache took 66 / 67 s of the tests' time (23 ms each, p90 50 ms) against 1.2 / 1.5 s; 2,836 durable writes 28.8 / 28.2 s against 0.3 / 0.4 s, of them 1,904 of `operations.json` (21.4 s), 310 `repository-state.json`, 226 `studio.json`, 205 `settings.json`. object-cache and the sync tests of sync-core: 193 / 179 s of junit against 135 / 133 s, 10.9 / 10.3 s wall against 8.0 / 7.9 s | yes: 95 s of the tests' time and 13–17 s of a run, at the device, where the 20 slots' flushes queue. For the user a command writes at most 7 transactions (~30 ms, [Object cache](../design/git-operations.md#object-cache)) | the product keeps both: the sync of the cache is what keeps a power loss from leaving a wrong tree id (`an_environment_syncs_every_commit`), the durable write of the registry its state across a crash ([Operations registry](../design/git-operations.md#operations-registry)). s17-5 took both out of the tests only, by a value the product never has: `CacheConfig::sync_commits` off (`lmdb-env`'s `the_default_config_syncs_every_commit_and_a_tests_does_not`) and `ProcessRegistry::unflushed` (`the_registry_flushes_each_write_but_in_a_test`), set by `brd` of the fixtures (`Environment::flush_to_drive`), `empty_cache`, the tests of the crates and the E2E server. The other 932 durable writes, 7 s (`settings.json` and `repository-state.json` of `SettingsService`, `studio.json` of a host), stay flushed |
| `ProcessScan::scan()` of `brd lease` walks every process of a loaded machine | 23–24 ms a scan alone and in a full run; 339 scans in bd-lease (8.1 s of its 253 s), 468 in a full run (10.9 s) | no: the scan does not grow with the load. bd-lease takes 2.4 s a test against 2.3 s in `s0a`: its time is its 69 new tests | none |
| A priority binary costs the kernel more per test than in `s0a`, or git runs slower in it | each binary alone under `/usr/bin/time -l`, `s0a` (load 30–43) against this tree (load 12–22 beside the `pnpm lint:backend` of another checkout; again at 32–40 beside a full run of another, the same numbers): bd-remote 21.7 → 46.7 s wall, sys 230 → 395 s, involuntary context switches 0.65 M → 5.6 M, page reclaims 7.8 M → 15.2 M; bd-update 22.5 → 25.0 s, sys 224 → 250 s; bd-rewrite 13.2 → 13.6 s, 113 → 110 s; bd-lease 6.5 → 13.3 s, 57 → 127 s. Traced alone, git per process: bd-update 14.8 → 21.4 ms, bd-rewrite 17.0 → 27.2 ms; the same subcommand `rev-parse` 4.8 → 7.3, `cat-file` 9.0 → 11.0, `update-ref` 32 → 33, `commit` 46 → 52 ms, while `config` 1,074 → 281 and `version` 570 → 0 processes left and `fast-import` of bd-rewrite 317 → 506 processes, 52 → 93 ms (longer streams) | no: the mean per process is the mix (the cheap processes went, the streams that replaced them stay), a subcommand alone costs about what it cost. bd-remote doubles with its processes (10,150 → 19,037) and the threads of the table (above); bd-lease with its tests. Debug logging costs nothing: the five with `RUST_LOG=off` 100.0 s against 100.4 s, sys 917 against 963 s | none of its own: s17-3 and s17-4 lower the processes |

## Paths of the checkout

A test reads the paths of its checkout and its binaries from the environment of the run:
`std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_else(|| env!("CARGO_MANIFEST_DIR").into())`, and
`NEXTEST_BIN_EXE_<name>` before `env!("CARGO_BIN_EXE_<name>")`. Cargo and nextest set both for every run. nextest
remaps them when a build of one checkout runs in another (`--workspace-remap`, `--target-dir-remap`). In that case a
compiled `env!` would read the files of the build, or nothing. On 2026-12-07, 199 of 1622 tests of a moved build
failed that way. A compiled path stays only where the compiler reads it: `build.rs` and
`include_str!`/`include_bytes!`. A file of `test-utils` itself is found from the workspace of the run
(`TestRepo::enable_ssh_signing`), since the `CARGO_MANIFEST_DIR` of the run is the crate under test. A search above
the executable (`std::env::current_exe()`) finds no checkout there: the binaries lie in `$BD_HOST_ARTIFACTS/target`.
Such a search falls back to the `CARGO_MANIFEST_DIR` of the run (`test_server::static_files::workspace_root`).
`code_reads_the_paths_of_the_checkout_from_the_run` (`crates/test-utils/src/compiled_paths_test.rs`) holds every
`.rs` file to this rule.

## Temporary files on a RAM disk (macOS)

The repositories of the tests live in the temporary directory, and their files cost on the APFS of the disk: with
`TMPDIR` on a RAM disk the full suite took 142 s instead of 164 s on the developer Mac (load about 100), `-p sync-core
-p git-ops` 38 and 42 s instead of 45 and 56 s; a run never held more than 75 MB there.

```bash
device=$(diskutil image attach --noMount ram://1048576)   # 512 MB
diskutil erasevolume APFS bd-tests "$device"
TMPDIR=/Volumes/bd-tests/ cargo nextest run --workspace
diskutil eject "$device"
```

Neither CI nor `brd-host run studio` does it: on a RAM disk the temporary directory of a test is no symlink, and the tests of
the macOS symlink of `/var` (`git_canonical_path`) would pass without one.

Of the 73,704, about three quarters are the code under test itself: each brd or sync operation reads the same
repository facts again (`git remote` three times per operation, `symbolic-ref HEAD` twice, three variants of
`rev-parse --git-dir`), which a session that reads them once per operation would cut (the rework of
[Rust as the Domain Authority](../design/rust-domain-authority.md)).
