# Host Runs

**Status:** Draft
**Updated:** 2026-12-25
**Tags:** [host, remote-run, lease, brd-host, yonder]

## Problem

A heavy check (the full `cargo nextest run --workspace`, `pnpm e2e`, a test suite of the IntelliJ monorepo) runs on
another Mac of the user, the host. Until 2026-10-28 yonder did this. yonder lived in `community/tools/yonder` of the
IntelliJ monorepo: a client, the agent `yonderd` and the link that they shared. It called Branch Deck as child
processes: `brd lease host lend|give-back|have|ingest|show|snapshot|changes|git` on the host and `brd host
snapshot|pack|apply` on the client.

That seam was the cost. Each git step of a run was a `brd` process with a JSON answer. The tests of yonderd faked brd in
a shell script (`FAKE_BD`). The host needed a brd of the same features as the agent, and the two shipped in two release
cycles of two repositories. The slot policy and the git rules lived in Branch Deck already (`lease_pool::host_slots`,
the scan tests), so yonder kept only the transport and the processes.

## Solution Overview

The remote runs move into this workspace as one binary, `brd-host`. It is the client and the agent. It calls
`lease-pool`, `git-ops` and `git-executor` in process, so no `brd` child runs and no JSON crosses a process boundary.
The protocol is new (host-link, schema 1, port 7742).

`brd-host` is a binary of its own. Neither `brd` nor the app links it, so the app binary does not grow. The app carries
it as a file beside the app binary: `BranchDeck.app/Contents/MacOS/brd-host` on macOS, `/usr/bin/brd-host` in the deb
and rpm packages on Linux (Tauri puts an `externalBin` into `/usr/bin` without its target triple). `brd install` links
`~/.local/bin/brd-host` to it. The AppImage carries one in its mount, which goes when the app quits, so it gets no link.
The release build gets it through its own Tauri config, `tauri.macos-bd-host.conf.json` and
`tauri.linux-bd-host.conf.json`, as the Windows build gets `brd.exe`: Tauri merges `tauri.macos.conf.json` and
`tauri.linux.conf.json` into every build of their platform, and a plain `cargo build` of the app would then need the
binary first. The contract of the CLI, the refusal codes and the report of a run are in
[brd-host](../../openspec/specs/cli/host/spec.md), the setup of a host for a person in
[Runs on Another Mac](../guide/host-runs.md).

## Design

### Architecture

```mermaid
flowchart LR
  subgraph Client["This Mac"]
    BT["bt --host, a shell"] --> RUN["brd-host run"]
    RUN --> HC["host-client"]
    HC --> GO["git-ops: snapshot, pack, apply"]
  end
  subgraph Host["The host"]
    SERVE["brd-host serve (launchd or systemd)"] --> SUP["brd-host supervise, one per run"]
    SERVE --> KEEP["keeper thread"]
    SUP --> HS["lease_pool::host_slots: lend, checkout, give-back"]
    KEEP --> HS
    SERVE --> HO["lease_pool::host_refs, git_ops::host_objects: have, ingest, show"]
  end
  HC -- "host-link: TLS 1.3, pinned certificates" --> SERVE
```

| Crate | Content | Depends on |
|---|---|---|
| `host-link` | The identity files, TLS 1.3 with pinned certificates, the frames, the protocol, the allow list, the relay through `/usr/bin/nc` and `ssh -W`, the refusal codes, `[host]` of `.branchdeck.toml` | rustls, rcgen, tokio, tokio-rustls, tokio-util, `sync-utils` |
| `host-client` | The run, the commit of the working tree, the thin pack, the artifact set and its objects, the follow, the cancel, the fetch, the base sync, the host files, the sets of hosts and the choice of a member, the upgrade | `host-link`, `git-ops`, `git-executor`, tokio, zstd |
| `host-agent` | `serve`, the supervisor, the run directories, the object store of the artifact sets, the login environment, the prepare steps, the keeper, the power assertions, the upgrade | `host-link`, `lease-pool`, `git-ops`, `git-executor`, zstd |
| `brd-host` | The CLI of both ends | `host-agent`, `host-client`, `host-link` |

The direction rules are in [Crates](rust-domain-authority.md#crates-и-направление-зависимостей), and
`crates/bd-cli/src/architecture_test.rs` checks them.

### The link

Both ends run the link on tokio (`host_link::channel`). TLS 1.3 is tokio-rustls on the rustls of the app, and the
frames are a `Framed` whose codec is `LengthDelimitedCodec`: a kind byte, then the big-endian u32 length and the
payload that the codec reads and writes. Each read and each write of a channel runs under `tokio::time::timeout`, a
deadline of the channel and not of the socket, so it holds through the relay, whose pipes have no socket timeout. The
`Framed` collects the frames in its buffer and writes it to TLS when it holds 64 KiB, at a flush, before a read and at
the close, so the many small files of a fetch go in few TLS records. A frame is the one of the blocking link before
it, byte for byte, so the schema stayed 1 and an agent of an older build took the next binary over the link.

- **The relay** (`host_link::relay`) is the stdin and the stdout of `/usr/bin/nc` as one stream under TLS; the drop of
  the connection kills `nc`.
- **The link through ssh**: the same stream carries `ssh -W 127.0.0.1:<port> <alias>` for a host file of `"via":
  "ssh"`, with the ssh options of `setup`. ssh says nothing when it has connected, so the handshake shows that it did,
  and a failed handshake reads the stderr of ssh into the `unreachable` refusal. Such a connection tries no cached
  address and no lookup, so it leaves the host file as it is.
- **Heartbeats** stay messages of the protocol (`Reply::Heartbeat` every 15 s, an empty chunk of a pack): `nc` carries
  no keepalive of TCP, and a run that says nothing for an hour must differ from a dead link.
- **The client** (`host-client`) is async; `brd-host` runs each request on a current-thread runtime. The steps that go
  on beside each other, the follow and the pack of a run, the base sync, the cancel of a Ctrl+C, the `Have` beside
  the status of the checkout, are futures of one task (`tokio::join!`). A step stops another by a `CancellationToken`,
  and the stopped future drops its connection with it. The git of a step that goes on beside a connection, the status
  and the build of a pack, runs on the blocking pool.
- **The agent** (`serve`) runs a multi-thread runtime: a task per connection, the TLS accept under the deadline of the
  handshake, the blocking work (git, the walks of the disk, the reads of a follow) on the blocking pool while the task
  sends the heartbeats. A follow reads the run files on a blocking task, which hands each batch of replies to the
  task of the connection through a channel. Every request that reads or writes the disk answers on the blocking pool
  too, with heartbeats meanwhile (`Agent::off_worker`): `Runs`, `Slots`, `Cancel`, `Forget`, `Withdraw`, the start of
  a run, the open of the log of a follow, and the stage and each read of a fetch, whose chunks go out as they come (`Channel::send_bytes`). On 2026-12-01 the
  follows of the clients of a loaded Studio went 120 s without a heartbeat, beside the `Runs` that each `brd-host
  wait` asks every 5 s and that read every kept run on a worker; a read of the disk on a worker holds each task of that
  worker, a heartbeat among them. A heartbeat that goes out more than 30 s after it was due counts in the line
  `late heartbeats` of the log of the agent, once a minute, with the request or the follow and its client
  (`serve::note_heartbeat`): a client cuts its link after 120 s without a reply, and the line tells an agent that held
  its heartbeats from a link or a client that lost them. The keeper, the cleanup and the other loops of `serve` stay threads.
- **The tests** of the channel and of the client run on paused time (`#[tokio::test(start_paused = true)]`) over pipes in
  memory (`tokio::io::duplex`; `MemoryNet` of the fake agent of `host-client`): a deadline passes exactly when
  nothing else can go on, and no test waits for the clock. The process tests of the agent run a real `serve` in real
  time.

### The slot model in short

A remote slot holds no state of its own. The commit comes from the client, and `--fetch`, the outputs and `--apply`
bring back the rest. So a slot is lent to one run for the time of that run only. The host keeps a fixed set of warm
slots per repository (`branchdeck.hostSlots`, 4 by default) as plain `ready` leases of the holders `brd-host/<n>`.

- **A limit of 0**: a fill keeps the smaller of `branchdeck.hostSlots` and the limit of the last shrink (`brd-host
  slots --local --shrink N`, `HostSlots::limit`). At 0 no slot ever comes, so the agent refuses the start of a run with
  `no_slots` (`host_slots::SlotLimit`), naming each limit at 0 and the command that raises it, before the run exists;
  a supervisor checks again before its heavy turn and when a wait for a slot finds the host without one. On 2026-11-25
  a laptop of `branchdeck.hostSlots 0` took runs of `run any`, and a run of a shrink limit of 0 took the heavy turn and
  waited 1 h for `0 of 0 lent …; the host prepares its slots`, which it never would. The estimate tells the limit
  (`Estimate::slots`), and a set chooses no member of 0, the first one neither.

- A run gets the idle slot that its affinity (`checkout-<12 hex>` of the local checkout path) used last, else the idle
  slot used longest ago, else it waits in a first-come queue. A waiting run gives back a slot that a gone run left
  itself, without waiting for the keeper. The lend says which it chose and whether the run waited
  ([The slot of a run](#the-history-of-the-runs)).
- The give-back at the end of each run stops the processes that the run left in the slot
  ([The processes of a run](#the-processes-of-a-run)), keeps the Bazel servers of the slot,
  and discards the changes. The ignored files stay as the warm cache until the slot has waited idle
  `branchdeck.hostSlotIdleClean` (6 hours by default): then the keeper applies the repository's clean rules. A process
  older than the lend quarantines the slot.
- **A pin of a lease** (`[host] pin = true`, opt-in per repository; `RunSpec::pin`): the first run of a lease pins an
  idle slot to its checkout, and each later run of the lease waits for that slot alone and says which of its runs holds
  it, so a series keeps one warm tree for its edit-loop tests and its gate. On the Studio, 7 days to 2026-12-01, 236 of
  534 accio runs found the slot of their checkout taken by another one, and only 47.8 % ran warm.
- **A pin is a preference, not a reserve**: a run without a pin of its own takes an idle unpinned slot as before (the
  one of its affinity, else the one used longest ago), and when none is left the idle pinned slot whose pin was used
  longest ago (`SlotChoice::Yielded`), unless a queued run of that pin waits for it (`pin_waits`) or it is the pin of
  the run's own checkout (a `--no-pin` run of the lease). The old pin goes before the run pins the slot, so a pinning run
  pins it to its own lease and the give-back of a run that pins nothing refreshes no pin; a lent slot never yields. The
  first rule, of 2026-12-01, let no run of another checkout take a pinned slot: the night of 2026-12-04 an accio smoke
  of a checkout without a pin took the heavy turn, waited 1 h for a slot and ended `slot_timeout: … 0 of 8 lent (), 0
  run(s) ahead`, all 8 accio slots idle under the pins of 8 other leases, and no heavy run was admitted while it held
  the turn; the week to 2026-12-03 had 3 more (3 h of a held turn). A pin lives 6 h after its last run, and the accio
  checkouts with a run in the last 6 h were 10 (p50), 18 (p90) and 21 (max) against 8 slots, above 8 in 93 of 168
  hours; a fill could not add a slot (129 GiB free, it needed 220). So the pins are the warm trees of the leases used
  most recently: with more live series than slots the one idle longest loses its tree, and its next run pins another
  slot, cold. No minimal age of a pin before it yields: the gaps between the runs of one accio checkout have no
  threshold (34 % within 5 min, 49 % within 20 min, 64 % within 1 h, 84 % within 6 h), and the order by the last run
  keeps the most active series; `brd-host stats` gives the median idle time of the pins taken, and a median of minutes
  would say that they thrash. Two costs are taken on purpose: a run of the pin that waits for the heavy turn or a
  measurement has not asked for its slot yet, so its pin may yield meanwhile, as reserving it would bring back the wait
  of 12-04, a holder of the turn waiting for a slot kept for a run that waits for the turn; and `position` counts the
  runs ahead as if each could take the same slots, so a `--no-pin` run of the lease of the only idle pin, ahead in the
  queue, holds back the run behind it until a slot is given back, as before. A waiting run names the idle pinned slots
  it cannot take and why (`Queued::held`), so its line no longer says only `0 of 8 lent`.
- **The turn comes before the lend, still**: one admission of the cores and the slot together was not built. In the
  week to 2026-12-03 the heavy accio runs waited 3.6 h for a slot in 14 runs, 3 h of it the three `slot_timeout` that
  the preference ends, the heavy idea-1 runs 0.1 h, and in the last 140 runs the only heavy run that waited a minute for
  a slot was the timeout; the lend is a pure function of the table, which its unit tests cover. A pin lives while its slot is lent and 6 h after its last run, and the end of its lease unpins
  it (`cancel-unfinished`, `Request::Unpin`). The slot of a live pin is hot: the idle clean leaves it, and a relief
  takes it only below half of `branchdeck.leaseMinFree`. A fill keeps the live pins and one slot beside them, up to
  `branchdeck.hostSlotsMax` and never past the limit of a shrink, while the volume keeps `branchdeck.hostSlotReserve` (60 GiB) beside the minimum for each
  new slot. `--no-pin` runs in another slot, cold, never in the pin of its own lease. A run of a pin waits behind its
  own gate, as a focused test of a newer commit in that tree would undo the warm state of the gate.
- The keeper fills, cleans and shrinks the slots. Nothing on the client keeps or returns a slot.

The lend table, the give-back, the clean and the shrink are in "Host slots" of
[Git Operations](git-operations.md#host-slots) and of [brd lease](../../openspec/specs/cli/lease/spec.md).

### Heavy runs

A full `cargo nextest run --workspace`, a full `pnpm e2e` or a long `bt` uses every core of the host. Two of them at
once run 3 to 4 times slower, and the tests of both fail on their timeouts: on 2026-11-14 the E2E suite ran 3.6 times
slower beside a `cargo nextest run --workspace` of another agent, and 4 tests failed at 30 s. Both of those were large.
So the heavy runs of a host share its cores by what their commands used before. They wait in one queue, whatever their
repository, and the other runs go as before. Until 2026-11-18 they ran one at a time: a queue waited 45 to 50 min,
mostly behind runs that did not fill the host. `pnpm lint:backend` measured 5 to 17 of the 20 cores of the Studio
while it ran, and `bt --lane fast` alone held a load of 77 to 122, as Bazel counts twice the cores of the host.

- **What is heavy** is the repository's to say: `heavy` of `[host]` lists the patterns of its heavy commands
  (`cargo nextest run*--workspace*`, `pnpm e2e*`), `*` any characters, matched against the words of the command after
  a leading `env` and its assignments. `brd-host run --heavy` marks a command that no pattern names. No flag marks a
  run light: an agent that forgets a flag still waits, and a single E2E spec waits too, since it is the run that a
  heavy neighbour fails. `bt --host` passes no flag, so a bt run is heavy only once its repository names it in
  `heavy`; the IntelliJ monorepo decides that on its own, since every bt there is a Bazel build of every core.
- **The client decides**, from `[host]` of the commit it ships, which it reads for the outputs anyway, and sends
  `RunSpec::heavy`. The agent reads `[host]` only after the lend and the pack, so a decision there would move the pack
  before the lend, and a run would wait for a pack without a slot while a Homebrew upgrade of git holds its
  host-object calls.
- **An older agent** refuses every run of a commit with `heavy`, a light one too, as an unknown key of `[host]`. The
  client knows both the table and the features of the agent, so it refuses before the start with `bad_config` and
  names `brd-host upgrade`; a `--heavy` run of a commit without the key runs on such an agent beside the others.
- **The heavy turn** (`lease_pool::host_turn`) is `~/.cache/brd-host/heavy/turn.json`: the holders, the tickets of
  the waiting runs, the runs that are not heavy with their live cores, each with the pid of its supervisor, the cores
  of the host and the schema of the table, which a supervisor of another build refuses rather than misread. A heavy
  run takes its cores before its lend, in the phase `heavy`, so it holds no slot while it waits and the runs that are
  not heavy keep every slot.
- **The admission**: the head of the queue is admitted while what the holders and it use together (`host_turn::joint`,
  below, of what each counts, `TurnEntry::need`: in its grace the larger of its expectation and its live use, past its
  grace the use of its last 5 min) and the busy cores outside the heavy runs fit the cores of the host (`branchdeck.hostCores` of the global
  git config of the host, else what the system counts). Only the head: a run of the queue never overtakes one that
  waits for more, so a host that frees cores gives them to the run at the head; the one exception is an exclusive head
  whose drain ended (below). The place in the queue takes turns between groups, first come first inside one, but for a
  short run (below). A run whose command measured the whole host takes the whole host: it waits for every holder and
  for a quiet host, and no heavy run joins it. A run whose command has no measure takes the measure of its program,
  else the cores the host assumes of a run without one (below). The samples of the runs miss what no run counts (on 2026-11-19 the Studio ran at a
  load of 61 to 84, `top` saying 0 % idle, while the turn counted 8.9 of its 20 cores held), so `serve` samples the busy
  cores of the whole host every 2 s (`sync_utils::host_cpu`, `host.json` beside the turn), and an admission counts the
  larger of the live cores of the runs that are not heavy and the busy cores of the host less the live use of the
  holders. A quiet host is busy with at most a fifth of its cores outside the heavy runs. A run that is not heavy waits for nothing; its live cores only keep a heavy run
  from joining a host they already load.
- **One joint burst** (`host_turn::joint`): each run counts two numbers, its need as its level and the mean of its last
  runs (`TurnEntry::mean`; past its grace the mean of the most of each half minute of its last 5 min), and runs side by
  side count `sum(mean) + sqrt(sum((level - mean)²))`. One run alone counts its level, as before, and so do runs without
  a mean: a run without a measure, one of the whole host, and an entry whose `mean` an older build dropped. Until
  2026-12-25 the levels added up, as if every run burst at once, for the whole grace, which most runs end in. On a host
  of 128 cores the holders counted 140 to 148 cores and used 54 to 57 while about 11 runs waited. By the samples of 66
  runs of three classes a run is at its level or above 12 % of its time, and the standard deviation of its use is about
  0.65 of its level above its mean, so the joint burst is about 1.5 of the deviation of the sum. On a host of few cores
  one burst is most of the host and the rule stays near the old one: two gates of a mean of 1 and a level of 16 count
  23.3 of 20 and take turns.
  A replay of the history of that host, with the samples of the runs where they were kept and the lane of that day (96
  cores past the host), waits a mean of 16 min a run with the levels (the history: 12.6 min) and 3 min with the joint
  burst from 09:15 to 12:04 of 2026-12-25, 3.3 and 0.6 min over the day before; the minutes above the cores of the host
  grow from 38 to 51 of about 180, and 496 to 518 of about 1450. On the Studio (20 cores, 6 windows of 2026-11-28 to
  12-25) no window waits longer (39 and 30 min, 44 and 26, 32 and 29, 11 and 9, 14 and 14, 5 and 5), and its minutes
  above 20 cores grow by at most 5 %. The replay leaves the arrivals and the load outside the runs as they were, so it
  is an upper bound of what a rule can save: the host was busy with about 100 of its 128 cores, and shorter waits bring
  more work.
  Not taken: the sum of the means alone, which lets gates of a low mean build at once (a pile of five on the Studio,
  below), and the sum of the means with the largest single burst, which admits two gates of 16 as 18 of 20.
- **The load outside is one sample** (`host_turn::outside`): the last 2 s of the host less the last 10 s of each holder
  are of two moments, so the difference is wrong by 21 cores (standard deviation) on the host of 128, once 98.8 for
  30.9, but by 0 on average. A mean of both over one window of 60 s is closer (the load of the next 3 min within 17
  cores instead of 26) and was measured and not taken: a waiting run looks every few seconds, so a sample that is too
  high costs it seconds, and one that is too low starts it in a lull. With the window the replay waited longer: 28 to 31
  min instead of 16 on the host of 128 with the levels, 6 instead of 3 with the joint burst, 18 instead of 11 and 100
  instead of 44 on the Studio. A window needs a rule that admits more by itself, not this one.
- **A holder past its grace**: a holder counts its expectation only until its use is known. On 2026-11-24 the first
  run of the class `accio-typing-gate` held the whole Studio for over 2 h at 0.6 of its 20 cores on average (18.3 at
  its peak, its late phases on one core), and the heavy runs behind it ended with `heavy_timeout`. So from 10 min after
  its admission (`HOLD_GRACE`) a holder that is not exclusive counts the most of its live use of the last 5 min
  (`USE_WINDOW`), its own supervisor noting each sample into `recent` of its entry, the most of each half minute,
  instead of the larger of its expectation and its live use; without a measure, or with one of the whole host, it held
  the whole host until then. A burst counts at its next sample. Not its peak since its start: that is the burst of
  its build, 18.3 of 20, and frees nothing. The window is 5 min, longer than the lull between two bursts of a test run
  (a link, the start of the next binary), short enough that a tail on one core frees the cores within minutes. The
  samples of the runs of 2026-11-24 (`cores.json` of each run on the Studio) bear it out: past a grace of 10 min, the
  gates held 1.5 to 5.2 cores on average with a window of 5 min, 2.5 to 7.5 with one of 10 min and 1.0 to 4.0 with one
  of 3 min, and a burst of 8 cores or more after a window under 4 came 0 to 2 times a run with either window; a test
  suite, an E2E run and a fast lane of idea-1 end within the grace or about it, and count as before. The grace is
  twice the window, so the window begins after the first 5 min, which a build or the start of the servers of a gate
  fill. A window that spans less than 5 min, whose last sample is more than a minute old, or that leaves less than a
  fifth of the host beside it (the background of a quiet host) counts as in the grace, but past the grace never below
  the most of the samples of the last 5 min that its window holds: such a holder counted its measure or its last
  sample before, and of 39 holder-minutes past the grace on 2026-11-25, 13 counted so, 7.8 cores (p50) below that most;
  a fast lane of a peak of 17.3 counted its measure of 12.6. A holder without a measure, or with one of the whole host,
  still holds the whole host then. A supervisor of an older build
  rewrites the table without `recent`: the window begins again at the next sample of the holder, so the loss costs the
  queue 5 min of what the holder counted in its grace, never an admission beside a run whose use is unknown. A run of
  the queue without a measure still needs the whole host: only a holder has samples. The risk taken: a holder quiet for
  longer than the window that bursts then runs over the runs admitted beside it while the burst lasts; the window
  holds back the next admission for 5 min after it, and a gate's bursts last minutes against hours of its tail.
- **A busy free turn**: as the runs that are not heavy wait for no heavy run, a host of steady light runs is never
  quiet. On 2026-11-21 a UI lane of idea-1 without a measure waited 2 h at a free turn of the Studio, busy with 20 of
  its 20 cores outside the heavy runs, and ended with `heavy_timeout`; the runs behind it waited too. So the head of the
  queue that has waited 15 min since it joined the queue (`LOAD_BOUND`) takes a free turn whatever that load. The bound
  counts from the join, not from the free turn: the field is one that a supervisor of the build before keeps, and a
  run that waited long behind holders has waited its share. A reservation that also holds the runs that are not heavy
  back, as the drain of an exclusive run does, was not taken: it stops every agent of the host, and the processes of
  no run never drain. The bound costs the head a slower run on a loaded host, never a wait of hours, and an exclusive
  run, a measurement, still waits for its quiet host.
- **A run without a measure** (`host_cores::expected_of`, `host_link::heavy::program_key`, `Expectation`): the runs
  without a measure of their command took the whole host, and an agent was told to give a command whose text changes
  `--measure-as`, which agents do not do by default. So a run without a measure of its own command takes the measure of
  its program: its first word and subcommand (`cargo nextest`, `scripts/bench gate`), the command of a script of a
  shell past its setup (`zsh -c "T=$1; ./tools/bt.cmd //x:$T"` is of `./tools/bt.cmd`). Each measure goes under the
  key of its program too, the last 5 of them, and walls never: a short wall is of a command. A run of no measure of
  either takes the cores the host assumes of one, half of its cores by default (`branchdeck.hostUnmeasuredCores`): as a
  build service runs an action it never ran on its smallest size and learns, and HTCondor gives a job that names no
  cores one. The assumed cores are the `expected` of its entry, marked `assumed`, so every reader of the turn counts
  them alike, and an older build that drops the mark counts them as a measure. A holder of them holds the most of its
  live use of the last 5 min when that is more, also in its grace, so a run that the default misjudged keeps the next
  runs out within a sample; past its grace it counts its use as any holder. The holder of a build before the assumed
  cores, without a measure, still holds the whole host. A replay of the 492 heavy runs of 66 h of the Studio before
  2026-11-26 (`pnpm perf:host-admission`, its model of the turn before within 15 % of the real wait) waits 328 h with
  the turn before, 291 h with the program alone, 263 h with both, at the same stretch; of the 112 runs without a measure
  of their command, the program gave 51 % one, a key without the commits of a run 5 %, so no such key was taken.
  The rig also replays the order of the queue (first come first, or the turns of `turn_place` with a flat budget or one
  by the depth of a run in its group), checks the places it gives against the recorded `queue.place`, and its `report`
  reads the raw history and series of a host for the minutes a holder count by real use would free, the widths of the
  commands before and after a change of `branchdeck.hostJobs`, the waits by group, the exclusive minutes and the turn
  time of the failed runs.
  Overcommit of the measures was not taken here: the runs of the history that ran beside others ran up to 3 times
  slower than the cores they shared tell (a lint 0.6 min alone, 1.8 min beside 11 cores of others, at 3.4 of its own),
  and two E2E suites ran 3.6 times slower, so the measures stay the bound.
- **A short run** (`host_turn::place`): first come first ran one heavy run at a time on the Studio, as nextest and
  E2E take about 12 of its 20 cores and a lint about 9. In 22.6 h before 2026-11-24 the heavy runs waited 3189
  min and ran 346, and `pnpm lint:backend` (30 to 58 s) waited 50 to 70 min behind runs of 10 min. So a run that is
  not exclusive, whose command has a measure below the whole host, and whose last passed runs took at most 2 min
  (`SHORT_WALL`; the 80th percentile of the walls of the last 5 runs of the command whose exit was 0, of 3 at least)
  joins the queue before the first entry from which every entry to the end may be passed: a run that is not short,
  that short runs passed fewer than 4 times (`PASS_BUDGET`), and no exclusive head whose drain began, the one window
  of its measurement. A long run so waits at most 4 short runs longer, about 8 min. The walls are of passed runs only
  (`walls.json` beside `cores.json`): a lint that fails by its purpose in seconds would push its passing runs out of
  the last 5, as the measures of the cores count every run. The rule of the admission does not change, only the place
  of a new run in `turn.json`: a supervisor of the build before admits its head and reads the new order right, as no
  field of the table is new. The classes and the passes are in `passes.json` beside the table, by the id of the run
  (a supervisor of the build before rewrites `turn.json` and `cores.json` without the fields it does not know, as it
  did to `exclusive`), and a run that supersedes a waiting one takes its passes, so a run of a checkout that an agent
  starts again is not passed 4 more times. A short run counts the earliest join of the runs it went ahead of for its
  15 min in the queue: a head that it passed on a busy free turn would else wait a new bound behind it. A run without
  a measure is never short: an accio measurement of a new command takes the whole host, and nothing goes beside it. A
  measure of the whole host is never short either: it waits for every holder and would hold back a run behind it that
  fits beside them. Two other ways were not taken: a core kept back for the light runs, which wait for no heavy run
  (above), and a command guessed short without passed runs of its own, which would put a run of unknown wall ahead of
  the queue.
- **The turns of the groups** (`host_turn::place`, `host_turn::turn_place`): first come first could not tell who sent
  a run. On one day of 2026-11 a 20-core host ran 579 runs, 297 heavy, which waited 248 h against 37 h of work; 87 of
  them, of one class (`--measure-as`, command p50 10 min), came from the 5 to 6 agents of one orchestrating session,
  each in a checkout of its own, and the heavy runs of the other sessions waited p50 25 to 60 min behind them. Its
  agents took a hand-made `mkdir` lock instead, which leaked with a dead agent and kept the session to one run on an
  idle host. So a run names its group (`brd-host run --group`, `BRD_HOST_GROUP`, `RunSpec::group`), without one
  `brd-host run` names the session that holds the lease of the checkout while it lives (`session-<12 hex>` of the
  holder of its `brd lease` slot, `lease::live_holder_of`, the coding agent whose subagents all take their leases so),
  else the group is its affinity. The affinity alone made 6 leases of one session 6 groups unless the session set the
  variable, which agents drop after a few rounds; the home checkout would make the sessions of one repository one group;
  the session of the client outside a lease would make each `bt` run a group alone, as the runner scan does not know
  it. The affinity could not be the group either way: it also picks the slot and the base of the packs. The round of a run
  of the queue is the count of the runs of its group before it, read from the queue at each join, never stamped. A new
  run may not pass the head (index 0), a run of its own group, or a run that 8 runs of the turns got ahead of; behind
  the last of those it joins before the first run whose round is above the count of its own group's waiting runs, else
  at the end, and passes every run from there to the end. So it goes ahead of the later runs of a group with more runs
  waiting, also when a short run waits at the end: a first rule kept every round-0 run, a short one included, and a
  short run that waited at the end, as one whose backlog had used up its short passes, then put every later run of
  another group behind the whole backlog. With one waiting run per group and no low run (below) every round is 0, and
  the queue is first come first exactly as before, also for an agent that waits for each of its runs. Rounds stamped at the join, with the
  round each group was served at, were tried and not taken: with them a checkout whose run just took the turn waited
  behind every new checkout, and a head that could not start kept every new group ahead of every served one. The order
  still changes only at the join, in `turn.json` itself, so a supervisor of the build before admits its head right.
  The bound is a budget, as the short lane's: at most 8 runs of the turns get ahead of a run (`TURN_PASS_BUDGET`),
  counting those that wait ahead of it and those that took the turn ahead of it, whatever the count of the groups and
  whether the head can start. Rounds alone bound the passes per other group, not the groups: a stream of new groups,
  each of round 0, would pass a backlog for as long as it came. The price: once 8 runs of other groups got ahead of a
  backlog, the next ones wait behind it again; and with the short lane's 4 a run waits up to 12 runs longer than first
  come first, which behind runs of an hour is hours, through which its client waits ([The patience of a waiting
  run](#heavy-runs)). `groups.json` beside the table, a file no older build reads or writes (builds 1.24 to 1.27
  rewrite `passes.json` without the fields they do not know, so it could not hold the turns), names the group of each
  run, the runs it went ahead of and whether it took the turn, with a schema of its own. No file of any build makes
  the turn refuse, as only a join rewrites the file and a refusal would keep the heavy turn of the host down: the file
  of the first build of the groups (no `schema`, a number of `passes` per run), which the Studio had and the
  supervisors of that build write again after an upgrade, keeps its groups and the runs each went ahead of, which mean
  the same, and only the passes of the runs that took the turn are lost: each live supervisor of that build rewrites
  the file in its shape at its leave, so the loss repeats through the window of the upgrade, until the last of them
  ends; a file of a later schema, after a
  downgrade, and one that does not parse name no group and no pass and give every waiting run its whole budget again,
  which the log of the agent and the line of the run say. The count of the passes of a run is derived from it and the queue, never kept as a number: a run that leaves
  without the turn, by a cancel, a start of `admit_now` refused `busy`, the end of its process or a failed write of the
  table, counts no pass, and the file is written before the table under its lock, so no failure counts a pass for a
  run that is not in the queue. The turns touch none of the short lane: no pass of `passes.json`, no earliest join, so
  a short run still passes a backlog that other groups went ahead of and a run of the turns counts its load bound from
  its own join. A run that supersedes one of its group takes its place, the runs it went ahead of and
  the passes made of it, as a run of the short lane takes its passes, so a gate that an agent starts again on each
  commit does not move back by the budget each time; one of another
  group takes its own turn, so it never waits ahead of the earlier runs of its new group. The join is one function
  (`host_turn::join_queue`) of the table and its files in memory: the join writes what it changed, and the estimate of a
  start applies it to a copy, so the two place a run alike by construction, which a test over generated queues checks.
  A run that `groups.json` does not name is of the group of its entry, its `--group`, else its affinity, else alone. No cap of holders or cores per group was taken: the admission by cores decides how many runs of
  a group hold cores at once, as for any run, and a cap idles the host when one group alone waits, the defect of the
  lock it replaces. An agent without the feature `group` gets no `group` and queues the run first come first, which
  its client says for a heavy run; the estimate places a run by the same place function, and an older agent ignores
  `group` and estimates the end of its queue, where it puts the run. `brd-host runs`, the line of a wait, the history
  line and `brd-host stats` (`groups`: the runs, the waits, the wait for the heavy turn and the work by group, 30 at
  most and the rest in one entry) name the group.
- **A priority inside a group** (`brd-host run --priority high|normal|low`, `brd-host prioritize <host> <run>
  <level>`, `host_turn::order_by_priority`): an orchestrator marks the gate that unblocks its other agents. After its
  turn places a run, the runs of its group and its class (short, exclusive or neither) are ordered by priority over
  their own places, first come first within one priority; `prioritize` does the same for a run that waits. So this
  order moves no run of another group, never moves the head, which the turns never pass either, and never puts a
  long run in the place of a short one; it counts no pass, and a run keeps its own join, as a run of the turns does.
  `high` and `normal` do nothing more; `low` also yields to the runs of other groups (next item).
  The order still changes only at a join and at a `prioritize`, so a supervisor of the build before admits right. The
  priority is in `groups.json`; a run that supersedes keeps the priority of the run it replaces unless it names one.
  `brd-host runs` names a priority that is not normal, and an explicit `--priority` on an agent without the feature
  `priority` refuses with `bad_config`, as it would be lost.
- **A low run yields to the runs of other groups** (`host_turn::turn_place`, decision 19): a group that gives way to
  the lanes of other sessions ran everything at `low`, which ordered nothing, as a group of one priority has no order.
  A new run that is not low takes its place of today (the floors, the rounds and the count of its group over every
  entry, unchanged), then steps back while the entry directly before that place is a low run of another group that is
  not spent and stands at or behind the last floor; each run it steps over is named in its `passed` with the rest, one
  pass each, so the budget of 8 bounds the yield and a low run passed 8 times is a floor. A new low run gets one more
  floor, every entry that is not low: it joins behind all of them, and the low runs of several groups take turns among
  themselves. The step back never crosses a run that is not low: a first rule put the new run ahead of the first low
  run behind the floors, so behind a low short run that the short lane had put ahead of `B0` and `C0` it passed those
  two as well (`[H, S(low), B0, C0]` + `D0` lands at the end now). With no low run in the queue a run that is not low
  takes its place as before, and a low newcomer goes behind every run. A run that supersedes a low one of its group
  keeps its place and its passes and stays low unless it names a priority; `prioritize` to `low` makes a waiting run
  yield to the runs that join from then on. No field of the protocol changed: an older agent orders `low` inside the
  group only. The join says `priority low: the runs of other groups that join go ahead of it, at most 8 times`,
  `brd-host runs` says `, priority low: yields to the runs of other groups`, and the history keeps the priority a run
  waited with (`queue.priority`, none for normal), which the replay of the rig reads. Known and not fixed here:
  `order_by_priority` moves a spent run of a group back when a run of a higher priority of that group joins, at most
  to the place of that newcomer, and there it is a floor for the other groups, as before.
- **The lane of the host** (`branchdeck.hostLaneClasses`, `branchdeck.hostLaneCores`, `host_turn::lane_place`,
  decision 21): a merge queue whose next ticket waits for this one waited behind the gates of other groups, as a
  priority orders inside a group only. On 2026-12-09 a landing of accio at `high` waited for 11.7 cores while a gate of
  another group held 16.5 of the 20 of the Studio. So a host names the classes of measures of its lane, patterns
  apart by spaces or commas (`accio-land*`, `host_link::heavy::is_lane_class`), in its global config (a
  repository's own config cannot put its runs ahead of the queue of the machine), and the agent decides from it whether
  a run is of the lane (`supervise::HostShares::lane_of`): a client of any version gets it. A run of the lane joins
  ahead of every waiting run that is not of the lane, the head too, behind the runs of the lane, an exclusive head
  whose drain began, and a run that runs of the lane and of the turns passed `TURN_PASS_BUDGET` (8) times: it counts a
  pass of each run it goes ahead of in `groups.json`, with the turns, so a stream of lands passes a waiting gate at
  most 8 times and then lands behind it. No run of the turns or of the short lane joins ahead of it, as each run of the
  lane is a floor for both. Its entry carries `lane`, the cores past the host that it may take beside the holders
  (`branchdeck.hostLaneCores`, 0 by default, at most the cores of the host less one), so a landing starts beside a
  gate's tail rather than after it; no core is held back for the lane, and the other runs keep their budget of the
  host. A run of the lane still waits for a holder of the whole host and for a measurement, which no overcommit may
  slow, and one measured at the whole host or more counts as the whole host, so the cores past it do not help it. While
  a run of the lane waits at the head no other run starts, as only the head starts, but a run that passes an exclusive
  head whose drain ended. A rewrite of the table by an older build drops `lane` and places its joins by the old rules,
  which may put a run ahead of a run of the lane; the next look of the run puts `lane` back, not its place, and the
  next run of the lane joins behind the last run of the lane. The other heavy runs count its cores as any holder's, so
  they never go past the host because of it. `branchdeck.hostLaneCores` is a second overcommit on top of the joint burst:
  a value chosen while the levels added up is too high with it. The replay of the host of 128 above, with its type runs
  in the lane too, was run with a penalty of overload from none (the rate of each run stays) over a fair share of the
  cores to its square, as the runs of a full host took twice the wall of those of one busy with 80 to 100 cores for 1.2
  of their CPU time. Of 0, 32, 48, 64 and 96 cores only 48 keeps the 90th percentile of the wait and the run of a verify
  at or below the levels with 96 in each of the three windows and under each penalty; 0 and 32 wait longer in the queue,
  and 64 and 96 run longer once a full host slows its runs. The join line says `a run of the lane
  of the host …`, and `brd-host runs` says `, of the lane: ahead of the other runs, up to N past the host`.
- **An exclusive run** (`brd-host run --exclusive`): a measurement such as the A/B pair of a fast lane needs a quiet
  host, and a run of the whole host gives none, as the runs that are not heavy go beside it. An exclusive run is heavy,
  is admitted only without a holder, with no run that is not heavy in its command (a run is in `light` of the turn for
  the time of its command), and when every sample of the host of the last 30 s is quiet: one sample let it in during a
  lull of a bursty `scripts/bench ab-run` twice on 2026-11-19 (0 to 1.8 cores in its lulls, 10 to 11 at its peaks), and
  the load median of the measured lane doubled. While it holds no heavy run is admitted and each new run that is not
  heavy waits for its end before its lend, in the step `exclusive`. The Studio has steady light traffic all day (the narrow bt runs of many
  sessions), so a drain alone would often reach the 2 h of the wait: while an exclusive run is at the head of the queue
  and no heavy run holds, the new runs that are not heavy wait for it too, for at most 5 min from the start of the
  drain (`drain.json`), after which they start again and the exclusive run waits on. The bar is 5 min: on 2026-11-25
  the commands of the runs that are not heavy took 0.9 min (p50) and 5.0 min (p95) over 272 runs, so a drain that is not
  quiet after 5 min was not quiet after 15 either, and the drain of 15 min at 10:27 kept the Studio about 16 cores idle
  while 11 heavy runs waited. It is an explicit flag, never a pattern of
  `[host]`: a check that took the host this way would stop every agent of the host for its whole run. The holder is also in
  `exclusive.json` beside the table: a supervisor of the build before, of a run that began before an upgrade, rewrites
  `turn.json` at each sample of its run and drops the fields it does not know (on 2026-11-19 the first exclusive run
  lost its mark that way, and runs of idea-1 and accio started beside it).
- **A heavy run past an exclusive run**: the runs that are not heavy wait for no heavy run, and a run of hours (an accio
  benchmark on 8 cores) outlives a drain. On 2026-11-21 an exclusive run of idea-1 waited at the head of the queue of
  the Studio while such runs kept 20 of its 20 cores busy, and the 8 heavy runs behind it ended with `heavy_timeout`
  after 2 h, though no heavy run held cores. So once the drain of an exclusive head has ended without a quiet host, the
  first heavy run behind it that is not exclusive starts past it while the head cannot start and the admission above
  admits that run: beside the holders and the load, or on a free turn after its own 15 min in the queue. The others
  follow in their order, and each such holder names the exclusive run that it passed (`passed` of its entry). No run
  passes an exclusive head before its drain ends. Behind a heavy holder its drain has not begun, and a run beside that
  holder would keep the host from the drain. While it drains, the drain is the one window of the host for the
  measurement, and the new runs that are not heavy wait for it too. The exclusive run keeps its place at the head, its
  drain never starts again, and it starts once a look finds no holder, no run in its command and a quiet window. A run
  passes only while the head cannot start, so a quiet moment goes to the head first. The rule reads `drain.json`, which
  a supervisor of the build before writes too, and the entries of the queue: no field of `turn.json` is new to it. A
  waiting supervisor of the build before never passes, and the runs behind it wait behind it. The line of each waiting
  run names the drain of an exclusive head, and `brd-host runs` reads it from `head_drain` beside the table of
  `Reply::Runs`.
- **The measure** (`host_agent::cores`, `lease_pool::host_cores`): the supervisor of every run samples the CPU of its
  command every 10 s: the processes of its command group, the Bazel servers of its slot (a server leaves the group, and
  its CPU is the work of the run) and every descendant of either (a test of nextest in a group of its own, an action of
  a Bazel server), each with the CPU of its reaped children (`process_scan::cpu_times`). So a process that starts and
  ends between two samples, a rustc or a test, counts in the process that waited for it, in the live cores too. A
  process that a sample saw alive counts once: its parent counts it again when it reaps it, and its time at that sample
  is a credit that the next growth pays off. At the end the measure takes the larger of the sampled CPU and the CPU of
  the reaped children of the supervisor (`RUSAGE_CHILDREN`) over the wall time. Neither alone was enough: on 2026-11-19 a
  cold `cargo build -p git-ops` used 221 s of CPU in 108 s (2.0 cores) and the run measured 0.8, as the samples missed
  each rustc between two of them and `RUSAGE_CHILDREN` lost the build, since `zsh -c` execs its last command and macOS
  drops the reaped children of a process at its exec. Each run of 10 s or more adds its measure to the last 5 of its
  repository and command, in `cores.json` beside the turn, and a command is expected to use the 80th percentile of
  their levels of work (`host_cores::work_level`): the live cores at or above which 30 % of the core seconds of its
  samples ran, at least its mean. Not the mean: a gate of `accio-typing-gate` builds, tests and lints on 16 to 18
  cores for 1 to 3 min a few times and runs on one core for the rest, a mean of 0.4 to 1.4 of 20 in 1 to 3 h, and five
  gates admitted at 1.0 built at once, 4 to 5 times the cores of the host, the E2E runs beside them took 39 min
  instead of 5 at a mean of 1.5, and the timing tests of nextest failed. The share is 30 %, not a half: by the samples
  of 2026-11-24, a half of the work of the one gate that ran alone ran on 7.5 cores or more and 30 % on 15.9 or more,
  of the gates that ran beside each other 2.9 to 6.5 and 5.8 to 10.5; a test suite of Branch Deck has 12.6 to 13.0
  against its mean of 12.0 to 12.2, an E2E run 14.3 to 14.9 against 12.5, a fast lane of idea-1 16.0 to 17.4 against
  12.7 to 13.9, and a peak (a sample of 10 s) would cost them 15.6 to 17.8. The 80th percentile of the means goes beside
  it (`host_cores::Expected`), for the joint burst of runs side by side. Once its grace ended a holder counts its
  live use (above), so a high expectation keeps the next gate out only for the first 10 min of a gate, never for its
  hours. A run that ran beside others measures less than it needs, the level as the mean: its bursts get fewer cores
  for longer. A measure of a build before the level, or that a supervisor of such a build rewrote, has none, and its
  mean counts. The
  key (`host_link::heavy::measure_key`) is the key of the supersede with each path of a directory that the run fetches
  as one word: an agent writes the outputs of each run to a directory of its own (`--fetch out/air/light1` and `mkdir
  -p out/air/light1 && … > out/air/light1/run.json`, then `light5`), and on 2026-11-21 the measure of one lane did not
  count for the next. Only the fetched directories go: no word of a command tells an output from an input, and a path
  that the run does not fetch may name what it checks. A command whose text changes every run still has a new key each
  time: an accio gate runs as `bash -c "$(cat gate.sh)" … <base> <tip>` with its commits and paths in its words, so it
  never got a measure and waited for an empty Studio, 26 min for a run of 35 min that used 3.6 to 7.7 of its 20 cores;
  over 7 days such commands waited 7.7 h. `brd-host run --measure-as <class>` (`RunSpec::measure_as`, feature
  `measure_as`, heavy too) names the class instead: the key is the SHA-256 of `<measure-as>` and the class, whatever the
  command, its environment and its fetch, and the same function gives it to the admission, the record, the estimate,
  the queue record and the history, so they never disagree. Its first run takes the whole host and is measured, as any
  new command. The client names the class, not the agent: no rule of the words tells two runs of one work from two
  works, and a guess that joins them would let a heavy run in beside others on a light one's measure. The line of a wait
  without a measure names the flag, and `brd-host runs` and `brd-host stats` name the class (`TurnEntry::measure_as`,
  `HistoryLine::measure_as`). A run that waits reads the measures again at each look, so a
  run of its command that ends meanwhile counts. So the stats follow the changes, never a calibration of once: a command that got heavier is
  expected heavier at its next run, one that got lighter (a faster fast lane) frees its cores within a few runs, and a
  cancelled run counts by its own measure. A holder holds the larger of its expectation and its live use in its grace,
  so a run that grows past its expectation holds more at once, for the admissions that follow, not only at its end.
- **A starved run adds no measure** (`lease_pool::host_cores::starved`): beside each sample the supervisor notes the busy
  cores of the whole host by the sample of `serve` (`host.json`), less the run's own, and at the end it keeps no measure
  and no wall when their mean and the run's mean exceed the cores of the host (`branchdeck.hostCores`), the room that
  an admission counts. Its log says so in one line. On 2026-11-24 the first runs of a laptop host under a load of 40 to
  140 of agent sessions measured `pnpm lint:backend` at 0.5 cores in 13 min 45 s (58 s and 6.7 cores on the Studio)
  and `cargo nextest run --workspace` at 1.1 cores in 46 min 37 s: a starved measure tells the admission that the
  command needs almost nothing, so the laptop takes it beside the next load and starves it again, while its estimate
  says the wall of the load. A start by the load bound (15 min) is no reason of its own: the load may end after the
  start, and the measure is right then. A host that is never quiet so keeps a command without a measure, and its runs
  take the whole host, as the runs of a new command do; a member of a set takes no such run.
- **The upgrade**: `heavy.json`, the table of one holder of the build before, stays for its supervisors, which go on
  after an upgrade; its live holder holds the whole host for the runs of this build. A supervisor of the build before
  that waits in `heavy.json` takes its turn without seeing the holders of `turn.json`, so for the hours after an
  upgrade two heavy runs can run at once, as they do when one of them is not heavy. Its wait is the wait for a slot: looks of 2 s, so a cancel ends it, one watch of the
  directory of the table for the whole wait, which holds nothing else, a look every 5 s, and a line at once and once
  a minute with the holder, the runs ahead and the time left. A look waits 2 s for `turn.lock`; a lock that another
  process holds longer costs the look, not the run, which keeps its place in the queue, says so at once and once a
  minute, and looks again. On 2026-11-21 a wait of 60 s for the lock ended two runs with `agent_error`, one after 72 min
  in the queue, and the end of each took its ticket out. The lock is a polled `flock` with no order between processes,
  and each change of the table, a sample of every run among them, woke every run that waited, each of which took the
  lock. So a look of a run behind the head of the queue reads the table without the lock: only the head can be
  admitted, and such a look changes nothing. The head took the lock at each look still, and on 2026-12-01 each take
  woke it again: the lock writes its holder record into the directory of the table, renames it in and deletes it, the
  watch woke for every name of the directory but the table, and the head of the Studio looked about 60 times a second
  for 2 h (407 thousand writes of the record, 0.16 to 0.33 of a core of the system for each of the 10 runs that waited,
  as each take woke them all, with fseventsd at 67 to 84 %). Now a look of any run of the queue takes the lock only
  when the table read without it admits the run, starts its drain or changes its entry, and the take decides again
  under the lock; and a take of the lock of a table, its holder record and the temporary file of the record wake no
  wait of the table (`TableWake`), the wait of a lend too. A process that is gone holds no lock, as the system frees a `flock` with
  its process; a live holder that hangs is not broken, as the record of the lock names it in the line. It gives the turn back after its give-back, so the
  processes that it left are gone first. A killed supervisor holds nothing: the next run takes the turn of a gone
  holder at its next look. A wait lasts while a client is in contact with the run (below). A plain run of the command on the client is still
  the run under load that the turn keeps from failing; a run to a set of hosts goes to another member only by its
  estimate, and to a laptop only when its agent admits the run at once ([Sets of hosts](#sets-of-hosts)). The line of the wait says that it is a wait, not a hang,
  since an agent reads only the output and cancelled runs that only waited.
- **A later run supersedes a waiting one of its checkout and command.** On 2026-11-18 one session queued the same
  hour-long A/B batch of `pnpm e2e` on every new commit, and each queued run would have run in its turn. A heavy run new
  to the queue takes the place of the runs that wait there with its affinity (the checkout of its client) and its
  command by what it runs (`host_link::heavy::run_key`: the words without `nice`, `time` and the like before them, the
  environment kept, as it changes what a run checks), and they move to `superseded` with its id. The next look of each
  answers it, and its supervisor ends it with `superseded` (exit 75) before its lend: a run of the queue holds no slot
  and started no command, so nothing of it ran. The holder is never superseded, as its command may run. The later run
  says whom it replaces, and names the other runs of its checkout that wait with another command, so an agent sees a
  second batch that it queued. An entry of an older build has no affinity and no key, and supersedes nothing. On
  2026-11-26 one session cancelled and queued its gate again about 15 times after review amends, the same lease and
  class on another commit, as the old gate kept its place: so a run of another commit with the same key of its measures
  (`--measure-as`, else of its command) supersedes too, whatever its command (`host_turn::LaterRun::supersedes`, the
  commit and the key in `groups.json`); a run of the same commit keeps the rule of the command, so an A/B of two bases
  of one commit both run, and a waiting run of an older client, which names no commit, only by its command.
- **The checkout of a waiting run withdraws it** (`brd-host withdraw <host> <run> --reason <why>`,
  `host_turn::withdraw`). On 2026-11-30 every stale gate of the typing program had taken the turn before its
  replacement came: the agent knew that its head was stale 10 to 70 minutes before the fix had a new head, and the
  supersede needs that head. No rule of the queue can know a stale head before a later run exists, so the agent says
  it: the withdraw takes the run out of the queue under the lock of the table, the lock of every admission, so a holder
  is never withdrawn and a withdrawn run is never admitted, by construction; the run ends with `withdrawn` (exit 75) at
  its next look, before its lend, nothing of it ran. Only the checkout of the run (its affinity, as the request names
  it) withdraws it, as only it supersedes it; the certificate of the client is no submitter, every agent of a machine
  shares it. The entry moves to `superseded` with itself as the later run and who and why (`Withdrawal`), so a
  supervisor of an older build, which an upgrade keeps running, ends it as superseded and still runs nothing, and a
  rewrite of the table by such a build that drops the withdrawal leaves an entry superseded by its own run, which still
  ends `withdrawn`. A holder, a run of another checkout, of an older client without an affinity, or a kept run that does
  not wait refuse with `not_withdrawable` (exit 255) and change nothing. An automatic deprioritise of the older run of
  a lease was left out: it cannot fire before the new head either, and it would still run the stale gate on a free
  host.
- **The patience of a waiting run is the contact of its client** (`supervise::take_turn`, `RunDir::note_contact`):
  each loop of a follow and each `Runs` of the run, so each reply of the watch of `brd-host wait`, notes a contact in
  `contact` of the run directory, at most twice a minute, and the supervisor waits while the last contact, or the
  start, is within 2 h (`slots::wait_in_looks`). A run that no client was in contact with for 2 h ends with
  `abandoned` (exit 75) and runs nothing. Until 2026-12-01 a wait ended 2 h after the join with `heavy_timeout`,
  whoever waited: 17 runs of the Studio and the local host ended so in a day, reviewed gates of live agents among them,
  and each went to the back of the queue when started again. The bound protected against one thing, a waiting run
  whose client is gone; the end of a lease cancels those of a lease ([The end of a lease](#the-end-of-a-lease)), and
  the rest are clients killed outside a lease, which `abandoned` still ends. A supervisor of a build before keeps its
  `heavy_timeout` after an upgrade.
- **A client that a signal stops** cancels its run: SIGTERM and SIGHUP count as Ctrl+C, so a tool that kills an
  agent's call at its timeout leaves no run waiting for the turn and running for nobody. A SIGKILL cannot be caught;
  the run goes on until `brd-host cancel`.
- **`brd-host runs`** names the holder and each waiting run with their times, the first thing an agent reads before
  it starts a heavy run.
- **`brd-host slots`** marks a slot `(abandoned)` only as the agent judged it on the host and named it beside the table
  (`RepositorySlots::abandoned`): the pid of a lend is a process of the host. Until 2026-11-18 the client judged the
  pids of the host by its own processes and marked every lent slot of a live run abandoned; an agent of an older build
  names none, and its client marks none.

### The finished runs

A client forgets its run once it saw the end and every file came, so before 2026-11-16 a run left the host at its
end: `brd-host runs` showed only what ran now, and `brd-host follow` of a run a minute old answered `unknown_run`. A
forget now keeps the run without its files: the stage, the outputs and the changes go, the log keeps its last 1 MiB
from the start of an event (`KEPT_LOG`, after a line of the agent that says how many bytes went), and the spec, the end
and the phases stay. So `brd-host runs` lists the finished runs with their exit, start and duration
(`RunInfo::ended_ms`, `forgotten`), and a follow answers the tail of the output and the exit.
- **On disk, not in memory**: a run is its directory, and an upgrade or a restart of `serve` (several a day while
  the agent changes) must not lose the runs that a person looks for afterwards; the runs that go on live there already.
- **The bound**: the last 100 forgotten runs by their end (`KEPT_FORGOTTEN`), each for at most the day that an ended
  run has always had (`KEEP`), so at most 100 MiB of logs. A forget removes the runs past the count at once, and the
  hourly cleanup removes them by age. A run that ended and that nobody forgot keeps its files for its day, as before:
  its client may still fetch them, and its line says `its files kept`.
- **A forget cut short**: `forgotten` comes first, as the intent, so a run never looks unforgotten with half its files
  gone; the next forget or the hourly cleanup goes on from where it stopped, and the cut is recorded in `forgotten`
  before the cut log (`events.log.cut`) is renamed over `events.log`, so a retry cuts once. A forget holds the flock
  of `forget.lock` for its whole time, so a request and the cleanup never cut one log at once (the cleanup skips a run
  whose forget goes on), and a record of another inode than the log's is repaired.
- **The offsets of a cut log** stay those of the log before the cut: a follow reads the log that it opened, so one
  that began before the rename reads the old file to its end, and a follow of the cut log (told by the inode that
  `forgotten` records) maps the offset of a client into it and each end out of it. A client that follows again goes
  on where it was; from inside the part that went, at the note, so the reader learns that bytes are missing.
- **The end of a lost run** is the time the agent saw the loss, not the end of the run, so its `RunInfo` has no
  `ended_ms` and its line no `took`.

### The history of the runs

The series of the heavy turn by the minute is in [The series of the heavy turn](#the-series-of-the-heavy-turn).
On 2026-11-24 the heavy queue was the bottleneck of the Studio: in 22.6 h its 144 runs waited 3189 min for the heavy
turn against 346 min of commands, the median wait 37 min, and the checkout, the prepare, the slot and the pack took
about a minute in all. `brd-host runs` shows the runs of the last day, one at a time, and the rules of the queue that
come next (a lane for short runs, a choice of the host at the start) need the waits of several days, by command. So the
agent keeps a line of each ended run, and `brd-host stats` sums them on the host.

- **Where**: `~/.cache/brd-host/history/<YYYY-MM>.jsonl`, one `HistoryLine` (`lease_pool::host_history`) per run, in
  the month of its end by UTC, and `bases-<YYYY-MM>.jsonl`, one line per pack of a base, which belongs to no run. The
  hourly cleanup removes a month whose every line is more than 90 days old (`KEEP_DAYS`).
- **One writer, at one point**: `serve`, as the run directory goes, by its age (`Runs::remove_expired`) or past the
  kept forgotten runs (`Runs::remove_forgotten_past`). The line is read from the directory before the removal, when the
  bytes of every fetch of the run are final, and appended after it, so a removal that fails leaves no line for a run
  that stays. The removals of a process go one at a time, so a forget and the cleanup never write one run twice. There
  are no markers and no dedupe: until its directory goes the run is its directory, and after it its line; the summary
  reads both.
- **A line**: the run, the repository, the affinity, the commit, the command as the heavy turn names it (one line of
  200 characters: never the whole text, since a command can hold `env TOKEN=…`), the key of its measures
  (`measure_key`, with the repository the key of `cores.json`), the class of `--measure-as` (the summary names a
  command of a class by it), the group of `--group` (the summary sums by it, else by the affinity), `heavy`,
  `exclusive`, the start, the end (none for a
  lost run), the exit, the code of the refusal, `lost`, the phases, the cores (mean, peak, CPU and wall time of the
  command), the bytes, the queue and the slot.
- **The bytes**: nothing counted them before. A pack adds what came to `pack.json` of its run, a fetch what it sent to
  `fetched.json` (each fetch of the run, as each crossed the link), and the output is `events.log` with what a forget
  cut of it. They tell whether the output and the files or the packs hold the link, before anything of the link is
  compressed.
- **The queue of a heavy run** (`queue.json`, `QueueRecord`): its place as the rule of the queue gave it (a short run
  joins ahead of the long ones), the holders then, the cores of the host, what its measures led to expect and what it
  needed (`NeedKind`: the cores of its measure, or the whole host without one, past one or for a measurement), whether
  it was short and how often short runs passed it (its mark in `passes.json`, which leaves with the run, so the watch
  keeps the last one it read), and its wait split in two: behind the holders or the runs before it,
  and at the head of a free turn for the load of the host (a quiet host, or room beside the runs that are not heavy).
  Without the split a summary cannot tell a first-come queue from a wait for a quiet host. An exclusive run also names
  the part of the second in which it drained the host (`drain_ms`, from `head_drain` at each look), the part of the
  first in which it waited at the head for the holders before its drain (`pending_ms`), and when a look first found
  each (`drain_at_ms`, `pending_at_ms`). A run of a priority that is not normal names it (`priority`, from
  `groups.json` at its last look while it waited), so a replay can tell the low runs that yielded. The supervisor writes it
  after the phase `heavy`, whatever its end; a watch of the wait reads the table without its lock at most once a
  second, at the stop check of each look, so it holds no look back and changes nothing of the turn. The file is the
  run's own and not a field of `turn.json`: a supervisor of an older build rewrites the table without the fields that
  it does not know.
- **The slot of a run** (`slot.json`, `SlotRecord`): per repository 14, 11 and 32 local checkouts shared the 4 host
  slots of a host in November 2026, and whether a run finds the ignored files of its own checkout in its slot decides
  much of its build, so `branchdeck.hostSlots` needs, per command, the share of runs that got a warm slot of their
  checkout, what the others took, and why they missed it. The slot was named only by the line `running in <slot> (slot
  <n>)` of the log, which a forget cuts. The lend knows most of it as it chooses (`host_slots::Lend`): `choice` is
  `affinity` for the idle slot whose last lend had the affinity, else `idle`, the one used longest ago, else `yielded`,
  the idle slot of the pin of another lease used longest ago (with `yielded_idle_ms`), and `waited` says that the
  ticket of the run was in the queue of the slots before the call that lent, whatever kept it there (busy slots, runs
  before it, a fill, an upgrade of git; the phase `slot` has the time); a lend after a wait chooses by the same rule, so
  a waiting run can still get its own slot, and the two are kept apart. `pinned` says that the slot left the lend
  pinned, so the records tell the pins apart with no field of their own: `affinity` + `pinned` is a run in the slot of
  its pin, with `waited` one that waited for it (rarer, the first run of a pin that found the idle slot of its checkout
  and pinned it anew), and `idle` or `yielded` + `pinned` a new pin.
  - **Cleaned**: a clean keeps the affinity of a slot, so the choice says nothing of its files: the clean after a run,
    the idle clean of `branchdeck.hostSlotIdleClean` and a relief empty the slot and leave `affinity` as it was, and a
    relief may also stop its Bazel servers and drop its output bases. So the lend also says `cleaned`: the slot has no
    `returned` of a give-back since its last lend (a clean takes it away) and a `cleaned_at` after it, the second test
    for a give-back of a build before `returned`. The choice stays as it was, since a cleaned slot of the affinity still
    has the tree of its checkout. A last lend of the affinity that ended before its checkout (a refusal while it waited
    for its pack, a cancel) left the files of the checkout before it: the table does not tell it, so such a hit reads as
    warm.
  - **Why a miss**: at the lend the table shows whether a slot of the affinity is lent to another run of the checkout
    (`lent`), is not ready (`unavailable`), or whether no slot has the affinity (`no_slot`). The table keeps only the
    last affinity of a slot, so whether the checkout had a slot that another checkout took since is not known there; the
    summary tells it by the earlier lends of the window (`first` or `taken`), in the order of the end of their phase
    `slot`, not of their starts, as a heavy run waits for its turn before its lend. Only `taken` shrinks with more
    slots: `first` is the cost of a checkout new to the host, and `lent` of the concurrency of one checkout.
  - **Cancelled**: a cancel sends SIGINT to the command, and the command exits with what it chooses (Bazel 8, 137 after
    the SIGKILL of the grace), so the supervisor writes `cancelled` into `exit.json` when it sent the command group the
    SIGINT of a stop (`GroupEnd::interrupted`), and the line carries it: such a run is no failure, an outcome of its
    own, and in no spread. A cancel that comes after the command exited, while the supervisor ends what the command left
    in its group, interrupted nothing and leaves the run complete.
  - **The summary** gives per repository the runs whose line names their slot, the warm hits, the hits on a cleaned
    slot, the misses by cause and the runs that waited, and per command (`command_key`, the measure class of
    `--measure-as` where a run has one; the 10 with the most runs, the rest in one entry) a bucket of the warm hits, of
    the cleaned hits and of the misses: the runs whose command ran to its end, and the p50 and p90 of their `command`,
    `checkout` and `prepare`, as a switch to another tree costs in all three (`SlotStats`). A command of one repository
    compares like with like; across the commands of a repository the repeats that hit and the first heavy builds that
    miss would make a cost of a miss that no command had. The line prints a p50 only from 5 runs (`MIN_SPREAD_RUNS`) and
    names the runs of each bucket. Two spellings of one repository (a symlink, a trailing `/`) are two entries, as in
    the other parts of the summary.
  - The supervisor writes the record with the number of the slot after the lend, the run's own file, as `queue.json` is;
    `RunInfo` names it as `slot`, with the repository of the run, `~/` expanded as in the line and the summary, as
    `repo`, and the line as `slot`. A choice or a cause of a later build reads as `other` (`SlotChoice::Other`,
    `SlotMiss::Other`) and counts as no hit. An older agent or supervisor writes none of it, and its client shows
    nothing for it: the fields are optional, and `RunInfo` and the summary have no `deny_unknown_fields`, so an older
    client ignores them.
- **The summary on the host**: `Request::Stats` (feature `stats`: an older agent closes the connection on a request
  that it does not know, so the client checks the hello first) sums the lines of its window and the ended runs that the
  agent keeps, with the pure `host_history::aggregate`, and only the summary crosses the link: the waits against the
  work by phase, the queue, the slots by repository, the outcomes by exit and refusal (255 is any refusal), the waits
  of the runs that never ran their command, the cores, the 30 commands that waited longest and the rest in one entry,
  so the reply stays far below the 1 MiB of a message, and the bytes by day.
- **The cost of the exclusive runs**: on 2026-11-25 the exclusive rules caused 47.7 % of the wait of the Studio, and the
  8 runs of `bt --lane fast --no-cache --json` of the day ended with exit 3. A rule cannot tell a needed measurement
  from a routine one, so the summary shows the cost to the person who starts them (`ExclusiveCost`): per exclusive
  command, the time its runs held the turn (their phases after `heavy`), the time they drained the host, the other runs
  whose wait for the heavy turn or for a measurement overlapped either, with the time of the overlap, and its outcomes.
  The wait of an exclusive head for the holders counts apart, with the heavy runs that waited behind it then: no run
  behind the head starts in that time but a short one new to the queue, though such a run can wait for the cores too.
  A gate of an hour before the head makes that the larger part of the cost.
  The spans come from the start of each run and its phases in their order, so they are as exact as the phases; a line of
  a supervisor before the drain counts apart (`drain_unknown`). A need of a later build reads as `other`
  (`NeedKind::Other`), so its line still counts after a downgrade. A command fails when it ran and exited with a code other than 0
  and 130 (a cancel). The aggregate lives on the side of the agent: `host-link` and `host-client` reach no pool.

### The series of the heavy turn

The agent kept no series of the host: `host.json` holds the last sample only, and the line of a wait comes once a
minute into the log of each waiting run, which goes with the run. On 2026-11-25, 428 of the 949 waiting minutes of a
day had no line left, so a check of the admission rested on the 27 % that a script could rebuild. So `serve` writes one
`TurnMinute` (`lease_pool::host_series`) a minute while a heavy run holds cores or waits.

- **Who is outside**: a minute whose load outside the heavy runs reaches 4.0 cores names the processes outside every
  run that used the most since the minute before, at most 5, with their command, cores and working directory
  (`outsiders`, `host-agent::outsiders`: a snapshot of the CPU time of every process each minute; the supervisors of
  the runs, the Bazel servers of the lent slots, the processes whose environment names one of the runs and their
  descendants are left out, as a run counts them; a process of a run that ended carries its id), and
  `brd-host stats` sums them by command. A process counts its own CPU time and the time of its reaped children, which
  the system adds only at a child's end; so a process that reaped a process of a run since the snapshot before counts
  its own time alone for that minute. `serve` reaps the supervisor of each run, whose whole command came in with it:
  the week to 2026-12-03 named `brd-host serve` an outsider of 8.8 cores in 344 minutes. The series passes the
  supervisors every minute, so the snapshot before knows them; the Bazel servers, children of the init of the system,
  only in a minute that names. On 2026-12-01 the head of the queue waited 61 of 189 minutes for load outside
  the heavy runs, 12 cores at the median, and nothing told whose.
- **Where**: `~/.cache/brd-host/history/turn-<YYYY-MM-DD>.jsonl`, a file of each UTC day, beside the history of the
  runs. A day stops at 4 MiB (`DAY_BYTES`, about three busy days), and the hourly cleanup removes the days more than
  30 days old (`KEEP_DAYS`). A minute of a busy host is about 1 KiB.
- **A minute**: the mean and the most busy cores of the samples of the minute, the live cores of the runs that are not
  heavy, the busy cores outside the heavy runs as an admission counts them (one sample: its error is above), what the
  holders count together (`held`), each holder with what it counts alone, its mean and its last sample, the length of the queue, the head with its need and whether it fits, the drain of an exclusive head and
  the run that may pass it, and why no run started (`IdleCause`): an exclusive run holds, an exclusive head drains,
  waits for the holders or for a quiet host, the run needs the whole host, a holder whose command runs counts the whole
  host (no measure in its grace, or a measure of the whole host), the holders count cores before their command (their
  slot, checkout or prepare), or the cores. The cause is of the run that can start: the head, or the run
  that may pass an exclusive head whose drain ended, as the rule of the turn reads it (`admits`, `passer`).
- **No dry backfill**: a minute named, from 2026-11-25, the runs behind the head that a backfill would start now, a dry
  run that nothing acted on (`DryBackfill`, kept from minute to minute in `DryState`), to tell whether a backfill pays
  before any admission changed. In the 7 days to 2026-12-03 of the Studio it found 9 starts in 8050 waiting minutes,
  and 0 in the last day: every waiting run needs more than the room the holders leave, as the measures of the
  commands are 10 to 18 of the 20 cores. A real backfill would have nothing to start, so the dry one went with its
  fields; a minute of a past day that carries `backfills` and `dry_holders` still reads, as a minute ignores a field it
  does not know.
- **A thread of its own**: the minute reads `turn.json`, `host.json` and the drain, and takes a snapshot of the
  processes, which can take seconds on a slow volume, and the admissions count a sample of `host.json` only while it
  is 10 s old at most. So the sampler hands each sample to the writer of the series through a queue of 64 without a wait (`SeriesFeed`); a writer
  that lags loses samples, never the sampler. A panic of a minute is caught and ends that minute only, and a failure
  is said in the log once per state (a read, a write, a full day), again after a minute is written.
- **One reader of the turn**: the writer reads `turn.json` without its lock, as `brd-host runs` does, so it holds no
  look back and a supervisor of an older build never meets the series.
- **Later builds**: each enum of a minute (`IdleCause`, `MinuteDrain`) reads a value that it does not know as
  `other`, so a summary of a later agent reads in this client, and a line of a later agent counts after a downgrade.
- **The summary**: `brd-host stats` reads the days of its window and gives the minutes in which heavy runs waited, the
  idle cores of the host then (its cores less the mean busy cores of each minute), the same by cause, and the commands
  of the outsiders (`host_series::aggregate`). Its line names the days that it covers: at most the 30 that the
  series keeps, also for `--days 90`.

### Waiting in bounded calls

The tool of a coding agent ends a call after 10 min, and a SIGTERM or SIGHUP of `brd-host run` cancels its run, as
Ctrl+C does, so a run is never left to wait for its slot for nobody. An agent therefore started its heavy runs in the
background and waited by hand: on 2026-11-23, 93 follows in `timeout 59x`, 59 polls of a marker file, 82 `brd-host runs
| grep` and 92 `grep -v` of the lines of the heavy turn in one day (#258). `brd-host wait <alias> <run> [--max 9m]`
waits in calls that end before the tool does (`host_client::wait`), and `brd-host run … --max 9m` starts a run and
waits for it the same way, so a run of minutes takes one call and a longer one a few.

- **One watch, not polls**: a wait watches its run on one connection (`Request::Watch`): the agent answers
  `Reply::Runs` of the run at once, at each change of the files of the run and at least every 5 s, and once with its
  end; a lost link opens another watch. On 2026-12-01 the polls of `Request::Runs` every 5 s, each on a new
  connection, of some 20 agents of one Mac cost the Studio 4 handshakes a second from one address and passed its cap
  of handshakes of one peer; an agent without the feature `watch` still gets them. The agent writes the steps that have ended to `phases.json` at
  the end of each step, and `Reply::Runs` carries them and the heavy turn, so the state of a run (`state::RunState`:
  the heavy turn, a slot, the checkout and prepare, the command, the stage) comes from an agent of any build, and the
  feature needs no upgrade of a host. A wait says a line only when that state changes, with the local time.
- **The output once, at the end**: the offset of a follow counts the bytes of the event log of the agent, not of the
  output, so a client cannot resume it from the size of a local file. A wait takes the output from its first byte into
  `<run>.log` of the checkout by one `Follow` after the end and before the forget, which keeps only the last 1 MiB on
  the host. Its summary names the log and shows its last 30 lines, so an agent reads the end of a suite without the
  whole output in its context.
- **One finisher**: the `run` of the run, alive in the background, and a `wait` of the same run would both fetch and
  apply the changes. The process that finishes a run holds `<run>.lock` of the checkout from before its fetch to its
  end file `<run>.end.json`. This lock is no repository lock: it serializes only the clients of one run in one
  checkout, so it is held across the fetch, and a wait that finds it held finishes nothing. A wait after the end
  answers from the end file without the host.
- **Resumable**: `--max` bounds the wait for the end, not the fetch after it, so a large fetch can outlast a call. A
  fetch that fails writes no end, and the next wait fetches again; the end file says what came, and a later wait
  only forgets a run that the call before could not.
- **`run --max` follows no output**: after its pack, which it never leaves before, a bounded run polls as a wait does
  and finishes the run through the same finisher. A flag of its own (`--wait`) would only switch on what `--max` says
  already, so the bound is the switch.
- **124 only for a host that answered**: past `--max` a wait exits 124 (`still_running`) and the run goes on. A host
  that answered no poll in the whole call is `timed_out` (255), so a host that is down never keeps an agent waiting
  call after call, and nothing is kept between the calls.
- **The run id alone**: `run` notes where each run went, `~/.config/brd-host/runs/<run>.json` of the client (its
  host and the root of its checkout, 7 days), beside `<run>.host` of the checkout, so `wait <run>` needs neither the
  alias nor the working directory: a shell of a subagent goes back to the main checkout between calls, and a wait
  there found no record of the run of its lease and fetched nothing. The checkout of the working directory comes
  first when it knows the run, so a note never sends a wait to another checkout that a later lease reused; a note
  counts only when the checkout that it names still has the record or the host of the run. In the 14 days before
  2026-12-06 agents also typed `brd-host status` (9 times, clap suggested `stats`), `runs` without an alias (23) and
  `follow <alias>` without a run (5): `status` is `runs`, `runs` without an alias lists every host, and one word that
  names a host refuses with the runs of the checkout without an end. The note is the client's only, so the protocol
  is unchanged.
- **One wait in the background**: the bound serves a harness whose tool ends a call; a harness that runs a command in
  the background and wakes the agent at its exit (Claude Code `run_in_background`) needs none, and one `brd-host wait
  <alias> <run> --max 4h` there replaces the loop of calls. Until 2026-12-06 the skill asked for the loop in the
  foreground: in 14 days some 4 000 waits of 9 min held about 416 h of turns of the agents, beside 113 `until … 124`
  loops and 154 polls of `brd-host runs | grep finished` that the agents wrote themselves. The wait is the same
  command in both places: it reads no stdin and needs no terminal, its lines come only at a change of state (a few in an
  hour of a queue), and its end is the summary and the exit of the command, which is what the harness hands back at the
  wake-up. A wait that its harness stops (SIGTERM, SIGHUP) leaves 130 and the run goes on, as in the foreground. A wait
  of several runs in one call was not taken: two background waits cost nothing more, and each keeps one exit code.
- **Pi waits through an extension** (`crates/bd-host/pi/index.ts`): the bash tool of Pi has no command in the background, so
  its agents still waited in calls of 9 min. The extension reads the `still_running` line of a bash result, runs the
  same `brd-host wait --max 4h` with `--report-fd`, and gives the end to the session as a message that starts a turn.
  The runs it waits for are entries of the session, so `/reload` and a reopened session go on. It acts only in a
  session with a UI: `pi -p` and a subagent are over at the end of their turn, and an agent told to end it would lose
  its run. After a lost link it asks again, at most 10 min apart; any other refusal is an end that the agent must see.
  It ships with the skill, by the same install and marker, since both must match the lines of the binary. The extension of brd
  (`crates/bd-cli/pi/index.ts`) runs any command in the background but ends it with the session; a run on a host goes on,
  so this wait has to go on too.
- **Machine report (`wait --report-fd <n>`)**: `wait` accepts `--report-fd <n>` with the same `RunReport` (`schema: 1`)
  contract as `run --report-fd`, writing one JSON line on every exit path after argument parsing (live completion,
  cached `RunEnd`, `still_running` 124, `interrupted` 130, `unknown_run` 255, and failed fetch preserving `command_exit`
  and host phases). `RunRecord` stores optional `#[serde(default)]` fields (`head`, `working_tree`, `repository`,
  `alias`) so `wait` builds a full report from local files without extra host round-trips while remaining backward
  compatible with older `.json` records on disk; when no local `RunRecord` exists, `commit` and `repository` fall back
  to `RunInfo`.

### Artifacts

A run of a test suite built in its slot: the compile set the reserve of the run, and the runs of the Studio went one by
one. On 2026-12-07, in 472 of 561 minutes of waits, 11.5 of its 20 cores stood idle; a replay of the week by the model
of the queue gave 880 h of waits as it is and 409 h with the build on the client, and 30 to 45 % of the runs met a cold
slot, where the command took 1.3 to 2.6 times as long. So a client builds in its own lease, and the host only runs:
`brd-host run --artifacts <directory or manifest>` sends prebuilt files, and the command finds them under `$BD_HOST_ARTIFACTS`.
brd-host knows nothing of cargo; what the files are is the business of the caller, such as `cargo nextest run
--binaries-metadata … --target-dir-remap "$BD_HOST_ARTIFACTS/target" --workspace-remap .` over the test binaries of a
build here.

- **A directory or a manifest.** A directory is a set of its whole content, with its links as they are, its executable
  bits and its empty directories. A manifest is a JSON array of `{"path": "<path in the set>", "file": "<local file or
  directory>"}`, so a set is assembled straight from `target/` without a copy. The client hashes each file by its
  SHA-256 on threads of their own before the start.
- **The listing is an object too.** The set once travelled in `RunSpec::artifacts`, whose message of 1 MiB bounded it to
  4096 files, and an object had a limit of 2 GiB. Both were set for test binaries: a build of IntelliJ IDEA has 5024
  files and 222 links, so sessions packed it into archives, and cut those into parts. An agent of the feature
  `artifact_trees` gets the SHA-256 of the listing in the start and the listing as the first object. It comes before the
  others because a run that goes on keeps the objects of its listing (`in_use`): until then the store may evict them. An
  agent without the feature gets the set in the start while it fits, else the client refuses with `predates`.
- **Objects, not archives.** The store of the host, `~/.cache/brd-host/objects/<sha256>`, keeps one read-only file per
  content. After the start the client asks which objects the host lacks (`HaveObjects`) and sends each of them
  beside the pack and before the bounded wait of `--max`, in parcels of up to 64 MiB, four at a time, each on a
  connection of its own (`PutObjects`; `PutObject` for a parcel of one object). A connection per file costs more than the
  content of a small one, over ssh a process of ssh each.
  The measures of stage 1 on 2026-12-07: the link of the Mac to the Studio is Wi-Fi at some 18 MB/s (500 MB in
  27.6 s); the set of the tests of Branch Deck is 523 files, 2.46 GB; after a one-file edit of `bd-cli` 9 files,
  1.9 GB (77 %), change, as every dependent binary links again. So the dedupe by file saves the rest, and the bytes of
  the changed binaries need compression on the link.
  On 2026-12-30 a directory of two builds of an IDE of 4920 files each, 40 large jars apart, and a random file of 2.5 GiB
  went to the Studio as 4438 objects, 6.9 GiB of content and 3.8 GiB of zstd, in 53 s; the second run sent nothing and
  waited 2.5 s for its files. 5001 small files went to a Linux host over ssh in 9 s at a load of 518.
- **zstd on the link.** zstd -3 makes a test binary 5.5 to 6 times smaller (402 → 69 MB), flate2 level 1 only 4.3 times
  at 2.3 times the CPU, and `strip -S` only 10 %. The client compresses on the blocking pool; the agent decompresses
  into a staged file of its own and renames it into the store only with the size and the SHA-256 of the request,
  which are of the uncompressed content. The objects of a parcel go into the store together, after one flush of the disk:
  on a Mac a flush takes some 6 ms and an fsync(2) without it 0.2 ms, so a flush per file of a tree of 5000 took half a
  minute. A set after an edit is some 320 MB on the link, about 18 s over Wi-Fi.
- **The phase `artifacts`**, before the heavy turn and the lend: the upload holds no cores and no slot. The supervisor
  waits for the objects of its set, up to 30 min, and up to 2 min without a new object or a chunk of one
  (`artifacts_missing`), then copies each into `runs/<run>/artifacts/<path>` with `std::fs::copy`: a clone on APFS,
  so a run that writes its copy changes no object, which a hard link would. The links of the set come last and no path of
  a set leads through one, so no file is written outside of the tree. The tree goes at the end of the run, and
  the hourly cleanup removes the tree of a run whose supervisor did not live to.
- **No upload beside a measurement.** The files once went before the wait for an exclusive run, so on 2026-12-30 an
  upload of 7 GB ran beside the A/B pair of another session: the network, the SHA-256 and the disk of the host at full
  speed, and nothing in either run said so. Now the supervisor waits for the end of the measurement, or of its drain,
  first, in the step `exclusive`, and notes in the run directory that it takes the files; the client asks `TakesFiles`
  (feature `artifact_hold`) and sends none before. From then to the end of the phase `artifacts` the run is in `light` of
  the turn, so no measurement starts beside its upload. The upload needs its client: a call whose `--max` ends in that
  wait cancels the run (`slot_timeout`), as a run left behind would never get its files. An older client sends at once.
- **The slot is the usual one.** The run keeps its pin and its affinity: it checks out its commit, as the tests read
  the sources of the checkout (`--workspace-remap`), and builds nothing there.
- **The budget of the store**: `branchdeck.hostObjectCacheMaxSize` of the global git config of the host, 20 GiB by
  default. Before an object stages, past the budget, and while the volume would keep less than
  `branchdeck.leaseMinFree` with it, the objects used longest ago go: a hit of `HaveObjects` and a lay-out count as a
  use. The objects of a run that goes on stay, over the budget. `brd-host disk` counts the store, and `brd-host trim`
  deletes every object that no run that goes on names; the keeper leaves the store alone, as its budget bounds it.
- **The client checks the fit**: a new request closes the connection of an older agent, and an older agent would run
  the command without the files, so the client sends neither `HaveObjects`, `PutObject` nor a start with a set to an
  agent without the feature `artifacts` (`predates`), nor a set with native binaries of its own platform to a host of
  another one that has none of them (`platform`, by the headers of Mach-O and ELF); data and scripts go anywhere. In a
  set of hosts such a member takes no run of a set, the first one neither.
- **The tree of the build**: `brd-host snapshot` prints the commit that a run of the working tree would ship, the same
  for the same tree on the same HEAD; a caller takes it before the build and passes it as `run --expect-commit`, and a
  run whose snapshot is another commit refuses with `tree_changed` before it asks the host anything, so binaries of one
  tree never run with the sources of another.
- **The first caller** is `pnpm rust:affected --build here` of Branch Deck ([The affected
  tests](../contributing/checks.md#the-affected-tests)): a run of the middle or the large size builds both tiers here
  with `cargo nextest list --list-type binaries-only`, sends the test binaries, the other binaries of the list, the out
  directories of the build scripts and the linked paths, with the metadata of nextest and of cargo, and runs them on
  the host under `rust-affected-<size>-prebuilt`; a host that cannot take a set (`predates`, `platform`) gets the run
  as before. A rehearsal on 2026-12-07 without a host (the set copied as the agent lays it out, the command with
  `BD_HOST_ARTIFACTS`) ran 161 and 383 tests of a change of `host-link` from 545 files, 917 MB: the reuse of
  nextest takes no `-p`, so the packages of a tier go into its filter. The tests of Branch Deck read the paths of
  their checkout and binaries from the run, not the compiled ones ([Paths of the
  checkout](../contributing/rust-tests.md#paths-of-the-checkout)).

### The process model

- **`serve`** is the agent. Its service manager starts it (`host_agent::service`): launchd on macOS
  (`com.jetbrains.brd-host`, `KeepAlive`, `AbandonProcessGroup`), systemd on Linux (the user unit `brd-host.service`,
  `Restart=always`, `KillMode=process`, `Delegate=yes`, with the linger of the user, so it runs without a session). It listens on 7742, answers one request per connection, and keeps no run in memory: a run is its directory.
- **The supervisor** is `brd-host supervise <run dir>`, one process per run, in a session of its own. `serve` starts it
  for each `Start`. It lends the slot with its own pid, so the lend lasts as long as the process. It waits for the
  pack, checks out the commit, runs the prepare steps and the command, stages the outputs, writes `exit.json` and gives
  the slot back on every way out. A restart of `serve` does not stop it. A cancel sends SIGINT to the process group of
  the command, SIGINT again a second later to each process of the group that started as it came, SIGINT again at that
  look and at each look a second apart to each process that started a program after a SIGINT reached it (a fork of a
  shell takes the SIGINT before its `exec` as the shell's trap, which the `exec` drops), and SIGKILL after 120 s
  (decision 9). Its stderr is `supervisor.log` of the run, its stdout the log of `serve`. A client forgets a run
  once it ended and never reads `supervisor.log`, so the lines after `exit.json` (the give-back, a quarantine, the
  heavy turn, their failures) go to the log of the agent too, with the id of the run.
  Neither manager rotates that log: a run adds its start line and a few lines of its give-back, and a flood from a host
  of the network one line a minute (`tally`).
- **The keeper** is a thread of `serve`. It wakes once a minute and when a run names a repository. It brings the git
  of the host to its floor (`ensure_host_git`), takes up what a gone process left (`reclaim`, `reclaim_refs`), keeps
  the minimum free space (`keep_free`), and fills the missing slots (`fill`). A failed fill waits 1, 5, then 15
  minutes. Below `branchdeck.leaseMinFree` the relief takes the steps of a get (the trash, the trim of every pool of
  the host, the shrink, the eviction) without one, once per volume and tick (`ReliefRound`), since the repositories
  of a host share one. Those steps take free slots only, so below the minimum still each repository relieves its idle
  host slots, used longest ago first: their clean rules with keep 0, then their Bazel output bases
  (`relieve_host_slots`). A relief that leaves a volume below it waits 15 minutes, and its line names the pools and
  the slots that hold the most by `disk/`, without a walk, and what a person can do: return leases, `brd-host trim`,
  or move a pool with `branchdeck.leasePool`. On 2026-11-18 the Studio said "nothing to delete" for hours while the
  leased slots held 400 GiB, and nobody could tell from the log what held the space. The object store of the artifact
  sets is not the keeper's: its budget evicts at the staging of each object ([Artifacts](#artifacts)).
- **Ahead of the minimum.** Above `branchdeck.leaseMinFree` but below one and a half of it, the relief prunes ahead of
  the minimum, up to that threshold (`Relieved::ahead`). First it deletes the trash that earlier deletes left in the
  pools of the machine. A shrink stops its delete at the threshold and leaves the rest in the trash, so without this
  step each round would make one more slot cold. Below the threshold still, it runs the shrink alone: the leased slots
  by the cargo rules of their leases, the largest build output by `disk/` first, then the free slots but the one each
  pool's next get takes, which stays warm. It takes the lock of the shrink of the machine only when no get holds it; a
  get that shrinks frees the volume anyway. A prune ahead that ends below the minimum relieves no host slot and starts
  no wait: the next round, a minute later, runs the whole relief. Each
  leased slot is pruned at most once in the smallest `age` of its cargo rules. A prune ahead that freed nothing writes
  no line, and the next one waits 10 minutes (`AHEAD_BACKOFF`): it would mark every free slot `cleaning` again once a
  minute for nothing. On 2026-11-24 a dozen leases building on the user's Mac took it from 139 to 82 GiB free in an hour,
  below its `100G`: the relief at the minimum came too late, and each get shrank first. The line of a relief names
  each pruned leased slot with its holder and the leased slots where cargo builds, which the line before left out.
- **The jobserver of the machine** (`host_agent::jobserver`): the pool config of the leases capped every cargo at 6
  jobs, and the cap multiplied with the count of leases: a dozen leases building at once still ran 72 jobs on 18
  cores. With `branchdeck.hostJobserver` set to a count of tokens (at most 4096), `serve` keeps one pool of job tokens
  for the whole machine, a FIFO of GNU make's protocol: each generation is `~/.cache/brd-host/jobserver.<pid>.<n>`,
  which `serve` opens for reading and writing and keeps open while it is current, so its tokens stay while no build has
  it open, and `~/.cache/brd-host/jobserver` is a link to the current one, renamed into place once its tokens are in.
  A shell whose environment has `CARGO_MAKEFLAGS=--jobserver-auth=fifo:$HOME/.cache/brd-host/jobserver` (an absolute
  path) makes every cargo and rustc of it a client of that pool (cargo 1.100 under a pool of 1 token ran 2 rustc at
  most on 2026-12-09, its own implicit token and the pool's, against 5 without). A cargo keeps the generation it opened;
  a rustc or a nested cargo opens the path again and gets the current one.
  - A build killed by a signal (Ctrl+C, a cancel; cargo has no handler) never gives its tokens back: one cancelled
    build of 4 tokens left the pool empty, and every client then built one job at a time (12 s against 2 s, review of
    2026-12-09). So `serve` counts the tokens of its generation once a minute, read and written back at once: while
    tokens are out and the whole host was busy with fewer cores than the tokens out over its last 30 s (the samples of
    the heavy turn), those tokens cannot all be held by running jobs, and after 3 such checks in a row a new generation
    with all the tokens takes the link. A build of the short generation gives its tokens back there.
  - A restart of `serve` makes a new generation the same way. Each generation that a build still holds keeps up to N
    tokens, so the live total is N times those generations; a refill makes one only while the host is idle below the
    tokens out, which a holder that waits without CPU (a download of a build script, a full pipe, a stopped process)
    causes too. No count drifts, as no generation gets a token it did not give out. A cargo that opens the link between the exit of the old `serve` and the new rename gets
    a generation nobody keeps, and builds on its implicit token.
  - Without `serve` the link names a FIFO that nobody keeps open, and a build that opens it runs one job at a time on its
    implicit token, never waiting for a token that never comes; without the key, and when a start fails, the link goes,
    and cargo warns once and runs its own jobs.
  - The tokens do not bound the threads of a test runner: nextest has no jobserver, which `brd-host here` covers. A
    login profile that exports `CARGO_MAKEFLAGS` puts the supervised heavy runs in the pool of the agents' shells, so
    the cores their turn reserved are capped by it.
- **Sleep.** `serve` holds the power assertions of `caffeinate -i -s -w <pid>` while a client has a connection after
  its hello, and each supervisor holds them for its whole life. So a command runs to its end without its client.

### The processes of a run

Three ways lead to a process of a run: the process group of the command, the parents (a test in a group of its own, an
action of a Bazel server of the slot), and the environment. The agent gives each command `BD_HOST_RUN`, and a process
that detaches keeps only that: it leaves the group and the session, the init of the system becomes its parent, and a
well-behaved one works in `/`. `lease_pool::host_marks` reads it. Before it (until 2026-12-25), such a process
counted as load outside the runs, outlived a cancel and worked on in a slot that the next run got.

- **What reads it**: the samples of the supervisor (`cores`), the outsiders of the series, the end of a run, a cancel
  and the give-back of a slot.
- **The cost**: one `sysctl(KERN_PROCARGS2)` or one read of `/proc/<pid>/environ` per process, about 10 ms for the 1900
  processes of a Mac (2026-12-25). `Marks` keeps the answer by the pid and the start of the process, so a sample reads
  the new processes only, and a supervisor skips the ones older than itself. A process younger than 10 s is read again,
  as a fork has the environment of its parent until its `exec`; so is one whose program name changed.
- **The end of the command does not wait** for a detached process: an indexer that outlives a build must not hold the
  exit code of the build. The process stays the run's while it lives, but not its cores: the run gave its turn back, and
  an admission has to count them as load, so a minute of the series names the process with the run.
- **A cancel** gives the process group its SIGINT and the time of the grace as before, then ends the processes that the
  environment names: SIGTERM, and SIGKILL 5 s later. A run that has ended has no supervisor, so `serve` does it, before
  its answer. The environment is read again right before each signal, which goes to the pid with the start of that look.
- **What a run leaves on purpose stays**: a Bazel server, the background work of git and its fsmonitor daemon
  (`ProcessScan::endable`), whose environment names the run that happened to start them.
- **The slot**: the give-back ends a process of the run that works in the slot, by its directory or by a path of the
  slot in an argument, before the slot is cleaned. One that works elsewhere goes on. Ending all of them there would
  end the shared daemon of a tool with the first run that started it; a process that writes into the slot and tells it
  neither way is not seen.
- **The tests** of the agent run many agents at once with the same short run ids, so each gives its processes its home
  in `BD_HOST_TEST_WORLD`, and an agent with that variable takes only the processes with the same value.

### Background runs

The workers of an orchestrator (the autopilot of accio, 2026-12-30) are long commands that mostly wait for a model. They
ran in scopes of systemd beside the agent, so the host had two owners: under load `systemctl` took 10 to 19 s to say
which of them live, the orchestrator started nothing meanwhile, and the heavy turn counted their cores as busy, so a
check waited for a worker. `brd-host run --background` gives the host one owner (`host_agent::background`).

- **Alive is the flock of the supervisor**, as for every run: no question to systemd and no walk over `/sys/fs/cgroup`,
  whose reads stalled with it. A restart or an upgrade of `serve` touches no worker.
- **One run per key**: `Runs::hold_key` looks at the live runs under one lock and makes the new run before it drops it.
  The key is a field of the spec, not a file of its own, so nothing can disagree with the runs.
- **The processes are a group of the kernel**, `<unit>/run-<run>`. The environment (above) finds a detached
  process unless a program clears it, and 85 of 93 live processes of the workers had left the process group. The child
  enters the group before its `exec`, `cgroup.kill` ends the whole of it, and the kernel removes only an empty group, so
  the removal proves the end. Only background runs have one: every other run leaves a Bazel server on purpose.
- **A killed supervisor** leaves the processes alive and its flock free. So the agent ends the group before it calls the
  run lost, and one that outlives SIGKILL keeps the run going and its key taken. No second worker starts beside it.
- **The cores**: the admissions take the live cores of the background runs from the load of the host, by the class of the
  run and not by a guess from the weight of its group, whose read is one of those that stall. That is honest only as the
  kernel gives the cores back: a worker weighs 50 to 800 against the 10000 of `agent`. The live cores are up to 10 s old, so an
  admission can be wrong by what a worker did since; the weight covers it.
- **systemd** delegates the group of the unit (`Delegate=yes`), and `DelegateSubgroup=agent` starts `serve` in a
  subgroup, as a group with processes of its own gives its children no weight. Each restart of the unit takes `+cpu`
  back, so `serve` writes the weights again at its start and before each background run. The groups are one level deep for
  that restart: with a common group `background` that handed `+cpu` on to its runs, the kernel refused to take it back,
  and systemd 259 started `serve` no more (`Device or resource busy`, 2026-12-30). So the runs have no common bound of
  cores; their weights yield to every other run, and the orchestrator bounds their count. The runs that a build before the
  groups started live beside the subgroups; `serve` moves them into `agent`. An upgrade does not rewrite the unit:
  `brd-host setup --agent` on the host does, and until then the runs have no group.
- **Refused**: a queue of background runs, a restart of a failed one, and the outcome of the work. The orchestrator
  decides whom to start and what a run without an end means.
- **Looked at instead**: Nomad passed the same trials, but is a second owner of the host that knows no heavy turn;
  the runner of Forgejo Actions ended live work at its own restart, and Dagu started two workers of one task.

### A local host

`brd-host setup --local` makes the machine of the client its own host. A laptop then gets warm host slots and the
keeper: a run there builds in a slot whose Bazel server and ignored outputs stay between runs, not in the lease of a
session, which starts cold.

- **No ssh.** `brd-host` links the agent, so the setup runs the agent setup in process (`host_agent::setup`), then
  writes the host file and asks the hello as `setup <alias>` does (`Client::setup_local`). The client and the agent
  keep two identities (`~/.config/brd-host/` and its `agent/`), so both pins are the ones of a host over ssh: the
  client in the allow list, the fingerprint of the agent in the host file.
- **The loopback only.** The `LaunchAgent` runs `serve --bind 127.0.0.1`, and the host file names `127.0.0.1` alone.
  No other machine reaches the agent of a laptop. macOS Local Network privacy does not cover the loopback address, so
  a connect never gets `EHOSTUNREACH` there and no relay through `nc` starts.
- **No pack.** The repository of the host is a repository of this machine, and a lease shares the objects of its
  repository, so the `Have` finds the commit of the run.
- **The binary.** On a client `~/.local/bin/brd-host` is the client: `brd install` links it to the `brd-host` of the
  bundle of the app, so the client follows each update of the app, and launchd never runs a file of the bundle. So the
  `LaunchAgent` of a local host runs a copy of its own, `~/.local/share/brd-host/agent/brd-host`, outside the `PATH`
  and the bundle (`Home::local_binary_file`). The setup puts it there by a rename when another build is there
  (`put_binary`), as `setup <alias>` copies the binary to a host of another build, and leaves `~/.local/bin/brd-host`
  as it is. An upgrade replaces the binary that the `LaunchAgent` names, so `brd-host upgrade local` replaces the
  copy; after an update of the app, the hello of the new client names that upgrade.
  A copy at `~/.local/bin/brd-host`, the path of a host, would replace the link: the client of this machine would stay
  at the build of the setup for its runs to every host until a manual upgrade.
- **The keeper** is the keeper of every host. Below `branchdeck.leaseMinFree` it relieves every pool of this machine,
  the pools of the sessions too, by the steps of a get, which a `brd lease get` there takes anyway, and below one and
  a half of it it prunes ahead of the minimum, so a get meets it less often. It works only where an agent runs (`setup
  --local` or a host): a machine without one frees space only inside a get. Below the floor of
  the git of a host it runs `brew upgrade git`; a Mac whose git of Homebrew is current never meets the floor.
- **One agent per machine.** The `LaunchAgent` has one label. A later `setup --agent` of another client on the same
  machine writes the plist without the bind, and the agent then listens on every address again.

- **A heavy command here** (`brd-host here`, `host_agent::here`): the builds and the tests that agent sessions start
  in their own leases ran beside the heavy runs of the machine without a turn, so the reservation of a heavy run was
  exact against the other heavy runs and void against them; on 2026-12-09 a landing of accio took 1387 s on the Mac
  for record suites that the quiet Studio runs in 207 s. A run to `local` would queue such a command, but in a host
  slot, which builds the commit again. So `here` takes the heavy turn of the host of this machine itself, as a heavy
  run, then runs the command in the working directory of its caller: its process is the run to the turn, so its end,
  a kill too, takes it out of the table without a keeper, as the end of a supervisor does. It is no lane of its own and
  has no budget of its own: it waits in the one queue of the host, and its group, affinity and lane are those of a run
  of the checkout. Its command runs in a process group of its own, with the jobs of `branchdeck.hostJobs`, the `TMPDIR`
  of a run and the niceness of `--nice`: a stop signal of `here` goes to that group, a SIGKILL follows after the grace of
  a run, and what the command leaves in it is ended, as a supervisor ends the group of its run. The samples of that
  group go to the turn while it holds and to the measures of the command at its end, under the main repository of the
  checkout (the parent of its common `.git`) and under a key of their own (`here …`): it runs in the environment of its
  caller, not in a slot under the login environment, so its cores are not those of a run of the same command. It reads the table of the agent of this machine directly, as the agent and the client are one binary of
  one user: a table of another schema refuses, as for a supervisor of another build. Rejected: a run in the caller's
  checkout through the agent, as the agent would need a path of the client and a process that outlives it.
- **The jobserver of the machine** (`host_agent::jobserver`, `branchdeck.hostJobserver`): see the item in
  [The process model](#the-process-model).

### Sets of hosts

A run names one host, and on 2026-11-23 the heavy queue of the Studio held runs for a median of 37 min while a
laptop beside it was free. A set of hosts lets a run go to the member where it ends first, by what each member says of
it at the start; the run never moves after that.

- **The set.** `~/.config/brd-host/sets/<name>.json` names its members in the order of the fallback (`brd-host set any
  studio local --idle-only local`). A name of a host file is never the name of a set, and a host file comes first, so
  `run studio` is as before. `--exclusive` refuses with `usage` for a set: a measurement needs the quiet host that it
  measures. `idle_only` is a field of the set, not of the host file: `write_host` writes the host file whole, and a
  client of an older build in the same checkout would drop a field there.
- **The estimate is a hint.** `Request::Estimate` (feature `estimate`) answers `has_commit`, `warm`, `cores`,
  `expected_cores`, `expected_wall_ms`, `start_in_ms`, `unknown_ahead` and `os`, read without a lock
  (`lease_pool::host_estimate`). The run takes its place in the heavy queue as a new run would, by the one function of
  the place (`host_turn::place`: a short run ahead of the runs that it may pass); the holders end after the walls of
  their commands (of their passed runs, else of every measure), which the specs of their run directories name, and
  the queue before the run is admitted in its order by the rule of the turn (`host_turn::admits`). The load outside the
  heavy runs is the most of the last 30 s: one sample of 2 s had misled a choice. A run of an unknown wall takes no
  time there and counts in `unknown_ahead`. The client reads the feature from the hello of the connection of the
  estimate: `featured_host` costs two TLS handshakes, and a member gets 3 s.
- **The choice** (`host_client::choose`): every member is asked at once, 3 s each. The rank is `start_in_ms +
  unknown_ahead × 10 min + expected_wall_ms`, a tie by the order of the set, and one line says it: `brd-host: studio:
  starts in ~12 min, runs ~4 min; local: starts now, runs ~6 min, only at once; chose local`. The first member may
  take any run, but a member whose estimate tells a slot limit of 0 takes none. A heavy run goes to another member only
  with its own measure of the command there (of its class with
  `--measure-as`; a member whose agent lacks `measure_as` has no estimate of such a run), so a new command
  (the scripts of a measurement of accio) stays on the Studio, and what a laptop may take is what ran there once. A
  wall that a member does not know is the longest that another member knows; a member without an estimate ranks last.
- **A bound of the queue.** `run --max-queue <duration>` asks the estimate of one host before its start too, and
  refuses with `long_queue` (75) when its start, with the 10 min of the rank for each run of an unknown length, is
  past the bound; to a set the members past it leave the rank, and the start on the member asks no estimate again. In
  the 14 days before 2026-12-06, 149 heavy runs of agents ended with `heavy_timeout` after 2 h in the queue of the
  Studio, while the estimate of the same queue was there at their start. The estimate stays a hint: a run that the
  bound let in waits in the queue as any other, and no withdraw follows a queue that grows after the start. An agent
  without the feature `estimate` takes the run as without the bound, with a line, so the protocol is unchanged.
- **A laptop keeps no queue.** A member of `idle_only` gets the start with `RunSpec::admit_now`: its supervisor takes
  the heavy turn in one look under the lock of the table, or a run that is not heavy finds no measurement, and writes
  `admitted`; else its run ends with `busy` before its lend, its ticket out of the queue at once. The start answers
  once the supervisor decided (up to 30 s), so the client goes to the next member by the rank before any pack. The
  admission decides, not the estimate, so several clients never meet on one free laptop: one is admitted, the others
  get `busy` (exit 75 before the start) and stay on the Studio. A run that every member refused ends with the `busy` of
  the first member: nothing ran anywhere, and it goes to the set again later, never to the client as a plain command.
- **Cores of a laptop.** `branchdeck.hostCores` bounds only the admission. `branchdeck.hostJobs` of the host gives each
  command `CARGO_BUILD_JOBS`, `NEXTEST_TEST_THREADS` and `BRD_HOST_JOBS` (before `[host.env]`, which still decides). It
  stays below `hostCores`: a command that uses every core measures the whole host and waits for a quiet one.
- **The temporary files in memory.** `branchdeck.hostRamDisk` of the host gives each run `TMPDIR` on one RAM disk
  (`host_agent::ram_tmp`), before `[host.env]`. The host, not the repository, names it: `[host.env]` applies on every
  host, and the disk is one of a host. The agent makes the disk at the first run that finds none, not at the start of
  `serve`, so a restart of the Mac needs no job of its own, and no run waits for a disk it does not use; a flock keeps two
  runs from making two. The disk stays across the restarts of `serve` and the upgrades. The directory of a run is the
  id of the run, removed after the give-back and by the hourly cleanup once the run ended, so leftovers of tests never
  pile up as in `/var/folders` (100k `accio-test-*` there once cost 7–28 s of each `getcwd` of a deleted directory).
  `nobrowse` keeps Spotlight off it; `noowners` gives its files to the user, as the root of a new volume is root's. A
  disk that cannot be made or is nearly full leaves `TMPDIR`: a faster run is no reason to fail one.
- **The host of a run.** `RunReport.alias` is the member that ran it. `<run>.host` beside the run record names it,
  since `RunRecord`, `RunEnd` and `RunReport` refuse a field that they do not know, and a client of the build before in
  the same checkout would refuse a record with one. A `wait`, `cancel`, `follow`, `fetch` or `forget` to the name of a
  set goes to that member; without the file it refuses with `usage` and names the members. `Request::Runs` takes the
  run (`run`) a wait asks about, which an older agent ignores and answers with every run: the client finds its run in
  either list.
- **The risk** is the load of a laptop after the start: the sessions of its person come later, and a test can fail by a
  timeout. The statistics of the runs name the failures of a command by host; a command that fails there leaves the
  laptop by a new set without it.

### The output of a run

The supervisor reads the stdout and the stderr of the command and writes them to `events.log` of the run as pieces
(`host_link::proto::Piece`). A piece is a line without its line end, or a part of a line: a line longer than 64 KiB is
several pieces, cut between two characters. `partial` tells that no line end comes after a piece, so a cut and a last
line without a line end add no line end. A piece that is not UTF-8 has its bytes in `base64` beside its lossy `text`.
The reader keeps every byte, a carriage return included. A follow sends each piece as `Reply::Output`, and the client
writes its bytes and, unless it is partial, a line end. So the stdout of `brd-host run` and of `brd-host follow` is the
stdout of the command, byte for byte. A line comes when it ends, and a line longer than 64 KiB comes in parts.

The stderr of a run holds every byte of the stderr of the command in its order, and the lines of brd-host. A line of
brd-host starts a line of its own: the client ends a stderr line of the command that stopped inside a line before it
writes its own line. The log of the agent ends the open line of a stream before a line of the agent, and before a piece
of another pipe. Each pipe is a source of the log (`EventLog::source`); a prepare step writes both of its pipes to the
stderr.

### The end of a lease

A run of a lease of Branch Deck has no client after the end of the lease: no process of the slot follows it, and a
later holder of the slot has no use for it. A heavy run of it keeps its place in the queue of the host up to
`abandoned`, 2 h after the last contact of its client. So each end of a lease (`lease::finish_return`: the return, `pick --return`, the takeover of a get,
the reclaim of `brd lease reclaim`, of a get and of the keeper of a host) cancels the runs of the slot that have no
end, before it changes the slot.

- **Which runs.** A run whose record in the git directory of the slot has `<run>.host` and no `<run>.end.json`. A slot
  without such a record starts no process (`lease_pool::host_cancel::unfinished_runs`, a read of one directory). A
  directory or a `<run>.host` that cannot be read is no slot without runs: the answer names it with
  `records_unreadable`.
- **Through the binary.** brd links no client of the remote runs, and the pool reaches none
  (`crates/bd-cli/src/architecture_test.rs`). The end runs `brd-host cancel-unfinished --json --max 5s` in the slot:
  the running binary when it is `brd-host` (the keeper of the agent), else the `brd-host` beside the real path of the
  binary (the app bundle, which `~/.local/bin/brd` links to, or a build directory). The client sends `Cancel` to each
  host of the runs, the hosts in parallel, each for at most `--max`, and forgets the record of each cancelled run, so a
  later end of a lease of the slot does not cancel it again.
- **What stays.** The client writes `<run>.host` before it sends `Start`, so an agent that knows no such run may still
  get its start: such a run counts as cancelled only 120 s after its record, and stays before. The forget takes
  `<run>.lock` first and keeps the lock file: a process that holds it finishes the run and keeps its record, and no
  waiter ever locks a second file beside it.
- **A host that does not answer** holds the end for `--max` and the 3 s of the child at most. The pipes of the child
  are read for 0.5 s after its exit, not to their end (`run_child_lines`): a process that another thread of the keeper
  started meanwhile can inherit them, and the reclaim of a get holds the pressure turn of the machine. The end goes on, as the
  slot is the pool's and the cancel is a courtesy to the host: a sleeping laptop must not keep a slot leased. Its runs
  stay in `uncancelled_runs` with the command that cancels each, and their records stay for the next end of a lease of
  the slot, until the records expire after 7 days.
- **Out of scope**: a rule of the agent that cancels a waiting run with no client. A client leaves a run by design
  (`run --max` exits 124, and `wait` comes back later), so the host cannot tell an abandoned run from a waited one.

### Versions and the upgrade

The hello carries the protocol schema, the version of Branch Deck (`package.json`, as `brd version` reads it) and the
SHA-256 of the binary as its build id. A different schema refuses with `schema`, exit 75. A different build of the
same schema runs, and the client adds one line that names `brd-host upgrade <alias>`. The client hashes its own binary
only for a run and for `hello`, the commands that compare the builds; the hash reads the whole executable.

A change that an older end cannot read raises the schema. A new field that an older end ignores stays within it, such
as `partial` and `base64` of a piece of output: an older client writes `text` and a line end after each piece, and an
older agent sends neither field, so each of its pieces is a whole line. Only a client and an agent of this build or
later keep every byte of the output.

`brd-host upgrade <alias>` keeps the behavior of `yonder upgrade`:

1. The client sends its own executable over the link, with its size and its SHA-256. The same build goes only with
   `--force`.
2. The agent checks the size, the SHA-256 and `<staged> version` (the schema and the feature `upgrade`). A lower
   version refuses with `downgrade` unless `--force`.
3. The agent keeps the old binary as `~/.local/bin/brd-host.previous`, writes the new one as `~/.local/bin/brd-host` by
   a rename, answers, drains its requests and exits. launchd or systemd starts the new `serve`.
4. A watchdog brings back the previous binary when the new one does not listen in time (`rolled_back`).

The binary is ad-hoc signed, so each build is another code identity for macOS. Full Disk Access, which macOS asks of a
process for a volume other than the one of the system and the home, is kept for an identity: after an upgrade the agent
and its runs have none, and an `open` on such a volume waits on a consent that a `LaunchAgent` cannot show (2026-11-18
and 19: every checkout of the pools on `/Volumes/ssd` of the Studio hung for 13 to 50 minutes after each upgrade). So
the pools of a host stay on the home volume, and `upgrade` and `setup` warn of each slot below `/Volumes/`.

A Linux host gets its binary from the deb or rpm package of Branch Deck, `/usr/bin/brd-host`, as a Mac client has only
a binary of macOS. Without `--binary`, `setup <alias>` copies that file to `~/.local/bin/brd-host` on the host, and
`upgrade <alias>` sends `UpgradeFromPackage` (feature `package_upgrade`): the agent stages a copy of the package and
installs it through the same checks, `.previous` and watchdog. The service never runs the file of the package itself,
as a package update would then replace the binary under a running agent and leave its `.previous` a link to the new
build. The setup line keeps its key `launchd` for the clients of earlier builds and adds `service`; `check --plist`
keeps its flag for the binaries of earlier builds and reads a unit too.

The agent links `lease-pool`, so the host needs no `brd` binary of the same version. The strict gates of revision 5
(an installed app only, `origin/master` only) are left out: the user installs local builds.

### Host profiles, `brd-host hosts`, and `--no-repo`

- **Host profiles (`feature::PROFILE`)**: `Reply::Hello` carries an optional `profile: Option<HostProfile>` without
  bumping `SCHEMA_VERSION`, keeping wire compatibility in both directions. On each `Hello`, the agent reads
  `~/.config/brd-host/agent/profile.toml` (`summary`, `capabilities`, `notes`, validated with `deny_unknown_fields`,
  `[a-z0-9][a-z0-9._-]*` capability tags, and a 32 KiB limit on `notes`) on the blocking pool and merges it with
  auto-detected `cores` (`available_parallelism`) and `memory_mib` (`sysctlbyname("hw.memsize")` on macOS,
  `/proc/meminfo` on Linux). A missing or malformed `profile.toml` logs a warning and falls back to hardware facts so
  `Hello` never fails on a typo.
- **Client profile cache and `brd-host hosts`**: Every successful `Hello` caches `os`, `arch`, `version`, and `profile`
  in `~/.config/brd-host/profiles/<alias>.json` (mode 0600, written only on change), separate from `hosts/<alias>.json`
  so host-file rewrites never overwrite cached profiles. `brd-host hosts` reads sets and cached profiles locally with
  no network calls; `brd-host hosts --refresh` and the other multi-host commands (`runs`, `disk`, `trim`, `stats`)
  share `host_client::hosts::for_each_host` over `futures_util::future::join_all` in one Tokio runtime, preserving
  deterministic sorted alias order and reporting unreachable hosts without aborting the rest.
- **Non-repository runs (`feature::NO_REPO`)**: `RunSpec` adds optional `no_repo: bool` and `cwd: Option<String>`. On
  the client, `RunWorkspace` (`Checkout` | `Directory`) unifies repository and directory workspaces, storing `--no-repo`
  run records/logs under `~/.config/brd-host/client-runs/` so `wait`, `follow`, `fetch`, `cancel`, and `withdraw` find
  them by run id from any directory; `Client::run` splits into `prepare_repo` / `prepare_no_repo` + unified
  `execute_run`. On the agent, `supervise.rs` splits into `prepare_repo_run` and `prepare_no_repo_run` (defaulting
  `cwd` to `~`) while sharing `artifacts`, heavy turn / `exclusive`, sampling, `run_group`, `stage`, and cleanup
  (`give_back` runs only when a repository slot was lent, and `keeper::seed_repos` skips `no_repo` runs).
- **Arbitrary commit runs (`--commit <rev>`) and `main` base refs**: `git_ops::host_client::snapshot_commit` peels
  `<rev>^{commit}` and computes `candidates()` (recognizing `origin/master`, `master`, `origin/main`, and `main` in
  `BASE_REFS`) without calling `git status` or touching the working tree. `Client::find`, `Client::present` (for far
  candidates), `Client::prepare_repo`, and `Client::ask_of` (host-set estimates) all operate on the resolved commit and
  read `.branchdeck.toml` and any shell script inspected for `heavy` via `show_commit` from that commit's tree rather
  than from a possibly dirty working tree. This lets queue orchestrators test materialized candidate commits directly
  without creating temporary detached worktrees.
- **Caller-chosen run ids (`--run-id <id>`)**: `RunRequest::run_id` lets an orchestrator pass a deterministic id
  validated by `host_link::proto::is_run_id` (1–128 bytes of `[A-Za-z0-9._-]`, alphanumeric first, no `..`, not ending
  in `.lock`; forbidden on host sets with `usage`, exit 2). `Client::execute_run` sets `facts.run` before sending
  `Request::Start` and defers writing local `<run>.json`, `<run>.host`, `<alias>.pin`, and `runs/<run>.json` until
  `Start` succeeds, reusing `host-agent`'s atomic `Runs::create` / `Code::RunExists` (exit 75) check. A duplicate start
  reports `run: "<id>"` in `RunReport` without overwriting existing local `RunRecord`/`RunEnd` files or leaving stale
  records behind, so the caller can immediately attach with `brd-host wait <host> <id>`. If the reply to `Start` is
  lost over the link when `--run-id` was given, `Client::start` skips `abandon` (never sending `Request::Cancel`, since
  the lost reply may have been `RunExists` for a live job) and fails at `Reached::Started` (exit 255) with `run: "<id>"`
  so the caller can safely probe with `wait` or retry `run --run-id`.

### The migration from yonderd

The migration ended on 2026-10-28. During it, `brd-host serve` on 7742 and yonderd on 7741 served the Studio side by
side and lent from one `host-slots.json`. `brd-host setup --import-yonder` copied the identities, the host files and
the allow list of yonder, so no new pairing was needed. `brd-host setup --retire-yonderd` then removed yonderd, its
cache and its refs `refs/yonder/*`. After that, the import, the retire, the `.yonder.toml` fallback of `[host]`, and
the `brd lease host …` and `brd host …` commands of brd were removed.

## Key Decisions

1. **Decision**: One binary for both ends, outside `brd` and the app.
   **Rationale**: The release yonder client is 3.4 MB and yonderd 3.7 MB. Linked into the app they would grow its
   binary for every user, and only a few users run a host.
2. **Decision**: `brd-host` does not depend on `bd-core`.
   **Rationale**: `bd-core` reaches the HTTP clients and the engine of the operations. The agent needs none of them.
   The refusal codes of a host run are a contract of their own, with the exits 75, 130 and 255.
3. **Decision**: A new protocol, not schema 3 of yonder.
   **Rationale**: A new port let both agents run side by side during the migration. `Pack` names its target (`{"run": …}` or
   `{"base": …}`) instead of a ref of `refs/yonder/`, and `RunSpec` has no `reference`.
4. **Decision**: The rustls provider of the app (`aws-lc-rs`), not `ring`.
   **Rationale**: The workspace links `aws-lc-rs` through reqwest already, so no second provider comes in.
5. **Decision**: A host has no app and no `brd`. The agent keeps its disk: the keeper frees space below the minimum,
   and `brd-host trim` trims the pools on request (2026-11-05).
   **Rationale**: Before, a host trimmed itself only on a `brd lease get` there, and only with `branchdeck.leaseMinFree`
   set. A host that only runs never got one, and the one way left to free its disk was `brd lease trim` there, which
   needs `brd`, the binary of the app. An agent that wanted to free the disk of the Studio upgraded `brd-host`, found
   the `brd` of an old app there, and copied the app binary over. `brd-host upgrade` replaces only the agent, so every
   function a host needs lives in the agent.
6. **Decision**: A piece of output says whether a line end comes after it (`partial`), and a piece that is not UTF-8
   carries its bytes in base64; the schema stays 1 (2026-11-13).
   **Rationale**: Each event was a line, so the cut of a line longer than 64 KiB added a line end, and bt of the IntelliJ
   monorepo could not parse the JSON on the stdout of a run. A raised schema would refuse each run of an older client
   with `schema`, and the agent of an older build refuses a binary of another schema in `brd-host upgrade`, so each host
   would need `brd-host setup` again. The optional fields keep both older ends as they were.

7. **Decision**: The heavy runs of a host take one turn, and the repository names them in `heavy` of `[host]`; a flag
   only adds a run (2026-11-14).
   **Rationale**: Overlapping heavy runs made agents fix flakes that did not exist. A flag of each run alone would be
   forgotten. A pattern list is an explicit value of the repository, not a detection from its state, and the default
   of a command it does not name is the behaviour before.
8. **Decision**: An unknown key of `[host]` names the keys of the build and the updates of both ends (2026-11-14).
   **Rationale**: Both ends refuse an unknown key, so a typo never drops a step. A new key then fails each run of an
   older end; its message says so, and a repository adds the key only after both ends know it.
9. **Decision**: A second after the SIGINT of a cancel, each process of the command group that started as it came (a
   second before it or later), but the command itself, gets SIGINT once more (2026-11-15).
   **Rationale**: A shell that gets the SIGINT between two commands (`sh -c 'trap … INT; a; b'`) runs the next one
   before its trap, and a process that it forks as the signal comes resets the handlers it had of the shell before its
   `exec`: neither sees the SIGINT, and the shell waits for it. A cancel then ended only when that process ended by
   itself, or at the SIGKILL of 120 s: 9 of 300 runs of the cancel test took 62 s under load, the `sleep 60` that the
   shell started as the cancel came. A second SIGINT to the whole group would force a tool that cleans up on the first
   one (Playwright stops at once on a second), and SIGTERM ends a shell before its trap; only a process that started as
   the SIGINT came can have missed it. A process that a trap started in that second and that still runs gets the
   SIGINT too. The starts compare in the unit of the platform (`process_scan::start_clock`: clock ticks since the boot
   on Linux), not on the wall clock, where Linux adds the ticks to `btime`, the boot in whole seconds, and would tell a
   process forked just before the SIGINT up to a second early.

10. **Decision**: A local host is the agent of every host on the loopback address, not code in `brd` (2026-11-21).
    **Rationale**: `brd` links no crate of the remote runs (decision 1). The client, the protocol, the lend and the
    keeper work across one machine as across two, so the only new parts are the in-process setup and the bind.

11. **Decision**: `brd-host wait` reads the state of a run from the steps that `Reply::Runs` carries, not from a new
    field or reply of the agent (2026-11-23).
    **Rationale**: The steps that have ended and the heavy turn name every state that an agent waits on, and a new
    field would work only after `brd-host upgrade` of each host. A new reply in the stream of a follow would break the
    clients of the schema.

12. **Decision**: The link runs on tokio: tokio-rustls, a `Framed` of `LengthDelimitedCodec`, the deadlines by
    `tokio::time::timeout`, the client and the agent async (2026-11-24).
    **Rationale**: The blocking link had a length prefix, a socket timeout per deadline, a closer that shut a socket down
    from another thread, and a relay of two copy threads around a loopback socket. A socket timeout does not reach the
    pipes of the relay, and the tests raced real sleeps against real deadlines: two failed under load on 2026-11-23. On
    tokio a deadline is a timeout of the channel, a stop is the drop of a future, and the tests run on paused time. The
    frames kept their bytes, so the upgrade of each host went over the link. ssh as the transport was rejected by the
    user: the agent keeps its own pins and allow list, and a host needs no ssh after its setup. Decision 23 adds ssh as
    the choice of one host.

13. **Decision**: A run to a set of hosts chooses its member once at the start by the estimates of the members, and a
    member of `idle_only` admits it at once or refuses it with `busy` (2026-11-24).
    **Rationale**: The heavy queue of the Studio held runs for a median of 37 min while a laptop was free. A run that
    moves between queues later needs a withdraw with a definite answer and an intent in the checkout; the choice at the
    start needs neither, and the statistics show first whether it errs often. The admission, not the estimate, decides
    for a laptop, so two clients that read the same free laptop never both run there. No key of `[host]` names a set:
    an older end refuses the whole file for an unknown key.

14. **Decision**: Each end of a lease cancels the runs of the slot without an end, through `brd-host
    cancel-unfinished` in a child process, and goes on when a host does not answer (2026-11-25).
    **Rationale**: An agent of the lease `idea-15` returned its lease while 4 exclusive heavy runs waited on the Studio.
    They held the head of the heavy queue for 2 h and ended with `heavy_timeout`, the largest cause of waits there. The
    child keeps brd free of the client, as decision 1 wants. A return that waits for a sleeping host would keep the
    slot from the next get, so the bound is a few seconds and the answer names what stays.

15. **Decision**: The default group of a heavy run is the live session that holds the lease of its checkout, a priority
    orders only the runs of one group and class, and the gate of an amended head supersedes the waiting one
    (2026-11-26; decision 19 lets a low run yield to the runs of other groups).
    **Rationale**: A default that an agent must set is lost after a few rounds, so the group comes from what the lease
    already records. A priority across groups would undo the turns; one that admits rather than orders would break the
    supervisors of the build before, which admit the head. The re-gates after amends were the manual work of a night.

16. **Decision**: A heavy run without a measure of its command takes the measure of its program, else the cores the
    host assumes of one, half of its cores, not the whole host (2026-11-26).
    **Rationale**: It reverses "a default measure was not taken": that guess ran a first `bt --lane fast` beside
    another heavy run, while now a holder of assumed cores holds the most it used of the last 5 min within a sample of
    a burst, and the program gives most such runs a measure of their kin first. An agent cannot be asked for
    `--measure-as` by default. The replay of the Studio's history ranks it below the turn before and at the same
    stretch; overcommit stays out, as the history shows runs side by side slowing beyond their cores.

17. **Decision**: A waiting heavy run ends only after 2 h without a contact of a client, with `abandoned`; the end by
    the time it waited, `heavy_timeout`, stays for the supervisors of a build before (2026-12-01).
    **Rationale**: Under a queue that holds more work than the host does, an expiry adds no capacity and only throws
    a wait away: 17 runs a day ended so, and their clients started them again at the back of the queue. A contact is
    what the agent can see of a live client: a follow, a watch, a `Runs` of the run. Rejected: a bound from the head
    of the group, as a head waits for hours behind hour-long holders and tells no orphan from a live client; no bound
    at all, as an orphan outside a lease would run once for nobody.

18. **Decision**: The command of a run that is not heavy has 2 h, then the supervisor interrupts it as a cancel does
    and the run ends with `light_timeout` (2026-12-02).
    **Rationale**: Such a run holds a host slot without the heavy turn, so nothing but its end gave the slot back: two
    diagnostic `find` runs held two of the four slots of accio for more than 5 h at 0 cores while an edit-loop waited.
    Of 2 001 such runs in the Studio's history the longest ran 80 min. Rejected: no slot for a run that needs no
    checkout, as the agent cannot tell such a command from one that reads the tree; a bound by idle cores, as a run
    that waits for a lock or the network is idle and still wanted. A longer command is a heavy run.

19. **Decision**: A run of the priority `low` yields to the runs of other groups that join, at most 8 times; this
    amends decision 15, under which every priority ordered only its own group (2026-12-04).
    **Rationale**: A group that gives way to the lanes of other sessions ran everything at `low`, and that ordered
    nothing. `high` across groups stays rejected: every agent would set it, and the turns would be undone; `low` does
    not inflate, as only the one who gives way sets it. The replay of the 1696 heavy runs of the Studio's week to
    2026-12-03 (`pnpm perf:host-admission replay-low`, 5 seeds; the history kept no priority, so all 687 runs of the
    largest group are assumed low): with the yield and the budget of 8 the runs of the other groups wait p50 22 min
    against 28 and p90 101 against 132, and 169 of them never run against 203; the low group waits p50 53 against 44
    and p90 177 against 139 at the same longest wait (297 min against 311), 14 of its runs past 4 h against 11; the
    total wait falls 6 % (1393 h against 1476). A budget of 16 or more lets the other groups gain more (p90 92 to 60)
    but leaves 47 to 78 low runs past 4 h and the longest wait at 7 to 10 h, so the yield keeps the budget of every
    turn. The yield never crosses a run that is not low: the step back from the place of today stops at the first
    entry that is not a low run of another group, so a run that waits behind a low run in the middle of the queue,
    such as a low short run that the short lane put ahead, keeps its place. The meaning of `low` changed for a group
    that set it only for the order of its own runs: those now let the runs of other groups go first too, which the
    help and the skill say. Rejected: a priority across groups that admits rather than orders, for the reason of
    decision 15; a share of the host by the use of each group, as it needs a journal of core-seconds that a killed
    supervisor loses and a key that changes with time, so the estimate would no longer be the join.

20. **Decision**: A client may build a run itself and send the files (`brd-host run --artifacts`): objects by the
    SHA-256 of their content in a store of the host with a budget, zstd on the link, laid out as clones in the run
    directory before the heavy turn (2026-12-07).
    **Rationale**: The compile of a run set its reserve, and on 2026-12-07 the Studio stood 11.5 of 20 cores idle in
    472 of 561 minutes of waits; a replay of the week gave 409 h of waits with the build on the client against 880 h.
    An edit relinks 77 % of the bytes of a test set (9 of 523 files, 1.9 of 2.46 GB), so only objects that the host
    lacks travel, and zstd -3 cuts them 5.5 times at a fraction of the CPU of flate2. Rejected: an archive of the
    whole set, as an edit would send all of it again; hard links of the objects into the tree, as a run may write its
    copy and would poison the object of every later run; thin slots without a checkout for now, as the tests read
    their sources, and whether such runs need slots of their own waits for the numbers of the rollout; a check of the platform on the agent, as an older
    agent would never get the request and would run the command without the files.

21. **Decision**: A host may name a lane of classes of measures whose heavy runs go ahead of every other heavy run and
    fit up to a set number of cores past the host (2026-12-09).
    **Rationale**: A merge queue blocks every agent whose commits wait behind it, and a gate it waits for holds its
    cores for hours. A priority across groups would let every orchestrator raise its own runs; a lane is the host's
    to name, by the class the run already sends. Rejected: a reservation of K cores kept free for the lane at all
    times, as a gate of 16.5 cores would never fit beside 8 kept free on 20; a preemption of holders, as a stopped
    gate loses its work.

22. **Decision**: The service manager is chosen at run time, and its code is not gated by the platform: the plist, the
    unit, their parse and the calls of `launchctl`, `systemctl` and `loginctl` go through programs that a test
    replaces (2026-12-10).
    **Rationale**: The tests of both managers then run on every machine, the Mac of a developer included, and a Linux
    without systemd (a container) keeps the agent by hand as before. A linger that does not turn on is a warning, not a
    refusal: a user without the right of `loginctl enable-linger` still gets an agent while logged in, and the warning
    names the command for root. Rejected: a system unit of root, as the agent runs the builds of the user with the
    files and the tools of the user.

23. **Decision**: A host file may say `"via": "ssh"`: each connection to that host goes through `ssh -W` to the port
    of the agent, under the same TLS and pins (2026-12-10).
    **Rationale**: Some networks reset TLS on port 7742 while ssh to the host works, and their users kept `ssh -L`
    tunnels by hand. TLS stays end to end, so the agent keeps its pins and its allow list, and a host over TCP still
    needs no ssh after its setup. The field is left out for TCP, so the file of every other host keeps its shape.
    Rejected: a tunnel that the client keeps open (`ssh -L`), as a dead tunnel needs a keeper and a port of this
    machine; a multiplexed ssh master, as a multiplexed client ignores its own keepalive options and waits for its
    master. Known gap: a client of a build before the field drops it when it writes the host file after a connect over
    TCP that passed.

24. **Decision**: A process is of the run that `BD_HOST_RUN` of its environment names; no argument, no name of a program
    and no registration tells it (2026-12-25).
    **Rationale**: The variable is there already and every child inherits it, so a tool that detaches does nothing but
    keep its environment. Rejected: a list of the programs that detach, as it names tools and ages; a file in which a
    tool registers its pid, as each tool has to learn it; a cgroup per run, as macOS has none. Known gap: macOS hides the
    environment of its own programs (`/bin/sh`), so a script that detaches is seen only through the programs it starts.

## Alternatives Considered

- **Borrow only** (revision 3): brd gets `brd lease borrow`, and yonder stays as it is.
  - Why not: two release cycles, coupled by the JSON of a child, and the git of the agent stays outside the rules of
    Branch Deck.
- **`brd host` as a family of `brd`** (revision 5): one binary for everything.
  - Why not: the app binary grows, and the upgrade of a host must then replace the whole `brd`.
- **`--nowatchfs` in each host slot** (idea-1, 2026-11-20): a `[[host.prepare]]` step adds `common --nowatchfs` to
  `.bazelrc-user.bazelrc` of the slot. Each Bazel command then stats every file that it knows.
  - Why not: a hung fseventsd of the Studio caused the failures, not `--watchfs`. The Bazel servers of three slots
    missed events of a checkout. They built with an old `MODULE.bazel.lock` or without a `.bzl` file of the commit. A
    restart of fseventsd ended the failures. The scan costs about 1.7 s for each Bazel command of each run: a no-op
    build took 2.58 s instead of 0.87 s. A fault of the host does not justify that cost.

## Risks

- A run that a set sends to a laptop meets the load that the person of the laptop starts after it: its tests can fail
  by a timeout ([Sets of hosts](#sets-of-hosts)).
- A run that is not heavy still runs beside a heavy one: a `cargo nextest run -p <crate>` compiles beside a full suite.
- An exclusive run gets one drain. On a host of runs that are not heavy and last longer than it, it may never find a
  quiet host, while the heavy runs behind it pass it; it waits as long as its client is in contact.
- The command of a killed supervisor lives on until the keeper or a waiting lend gives its slot back, up to a minute,
  beside the next heavy run.
- The holder of the turn waits for a slot of its repository while all of them are lent, up to an hour, and the heavy
  runs of the other repositories wait behind it although their slots are free. Only runs that are not heavy hold those
  slots then (one heavy run at a time), four of them at once by default, and they are short; a run that took a slot
  first and the turn after would hold a slot idle for every heavy run in the queue instead.

- A slot serves several checkouts. Ignored outputs of another branch stay, and a tool that trusts timestamps can build
  stale output. The same risk exists today within one checkout.
- A daemon that leaves the slot directory escapes the process scan of the give-back when its environment does not name
  the run or no argument names a path of the slot. The process group kill of the run catches what stays in the group.
- The port was large (about 22,000 lines with the tests). yonderd served until the migration ended, so a slow port broke
  nothing.
