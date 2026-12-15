---
name: brd-host
description: Use to run a command, a build or a test on another machine of the user with `brd-host run <host>` or `bt --host <host>`, or to wait for, cancel or fetch a run.
---

# brd-host

`brd-host` runs a command of this checkout on another machine of the user, the host. The agent on the host is
`brd-host serve`. It checks out the commit in a warm host slot of Branch Deck and runs the command there. The output
streams back, and the exit code is the one of the command. Use it for heavy work: a long test suite, flake trials with
many runs, or a measurement that needs a quiet machine.

`brd-host skill install` writes this skill into `~/.claude/skills/brd-host/` and `~/.agents/skills/brd-host/`, and into
`~/.junie/skills/brd-host/` when `~/.junie` exists as a directory. The full documents of this build are in
`references/`: `spec.md` (the contract: every command, the files, `[host]`, the refusal codes, the report of a run)
and `design.md` (why, the slot model, the processes and the upgrade).

## Who runs what

| Command | Who |
|---|---|
| `brd-host run`, `here`, `wait`, `follow`, `runs`, `slots`, `disk`, `trim --plan`, `hello`, `cancel`, `withdraw`, `cancel-unfinished`, `fetch`, `forget`, `bt --host <host> …` | An agent, at any time. Cancel, withdraw and forget only your own runs. |
| `brd-host upgrade <host>`, `brd-host trim <host>` | An agent, only after the user agrees: the one deploys a new agent, the other deletes worktrees, on a machine that the user shares. |
| `brd-host setup …`, `brd-host set`, `slots --shrink`, the install of Homebrew, and every `ssh` or `sudo` on the host | The user only. They use ssh or change the host. |

A run needs no ssh: each end pins the certificate of the other end, so a run works from a background session too. A
host that the user set up with `--via ssh` gets each connection through ssh in batch mode, which brd-host starts itself.
Never install, configure or restart the agent by hand. Tell the user what a refusal names.

The host `local` is this machine, after the user ran `brd-host setup --local`: a run there builds in a warm host slot
of this machine instead of the checkout of the session, and no pack travels.

## Run a command

```sh
brd-host run <host> [--head] [--fetch <dir>]... [--apply] [--no-outputs] [--heavy] [--exclusive]
               [--measure-as <class>] [--group <group>] [--priority high|normal|low] [--nice <0-19>] [--repo <path>]
               [--affinity <key>] [--no-pin]
               [--max <duration>] [--max-queue <duration>] [--artifacts <manifest>] [--expect-commit <commit>]
               [--report-fd <n>] -- <command> <args>
brd-host snapshot
```

An agent starts every run that can take minutes as `brd-host run <host> --max 9m -- <command>`, in the foreground: a
refusal (75) and a short command end in that call. When it exits 124 (`still_running`) the run goes on, and the agent
waits for it with the run id of the first line (see "Wait for a run"):

- **A harness that runs a command in the background and wakes the agent at its exit** (Claude Code
  `run_in_background`): one `brd-host wait <host> <run> --max 4h` in the background, and other work meanwhile. Its
  output, the states and then the summary, and its exit, the exit code of the command, come with the wake-up.
- **Any other harness**: `brd-host wait <host> <run>` in the foreground, 9 min by default under the 10 min of a tool
  call, again while it exits 124.

Never a `timeout` wrapper, a `brd-host run` in the background (its SIGTERM or SIGHUP cancels the run), a loop of
foreground waits beside a harness that has background commands, a poll of a marker file or of the output of a
background wait, a `brd-host follow` loop, or `brd-host runs | grep`.

- `--max <duration>` waits for the end at most this long from the start of the call, as `brd-host wait` does: it says
  only each change of the state of the run, puts the output into the log of the run instead of stdout, and ends with
  the summary of a wait. Past it the call exits 124 and the run goes on, without a cancel. It never leaves before the
  pack reached the host, and the fetch after the end takes its own time, so 9m leaves a minute to the 10 min of a tool
  call. Ctrl+C cancels the run as without it.

- `--max-queue <duration>` refuses the run at once with `long_queue` (75), nothing started, when the estimate of the
  host says that it would start later than that, 10 min counted for each run ahead of an unknown length, such as
  `brd-host run studio --max 9m --max-queue 30m -- pnpm e2e`. Use it when a check that waits for hours is worth less
  to you than knowing now: rather than a wait that ends with `heavy_timeout` after 2 h. To a set it skips the members
  past the bound. A host without estimates takes the run as without it, with a line.

- `--artifacts <manifest>` sends prebuilt files of this machine, such as the test binaries of a build here, so the
  host runs them and builds nothing: the manifest is a JSON array of `{"path": "<path in the set>", "file": "<file,
  relative to the manifest>"}`, and the command finds the files under `$BD_HOST_ARTIFACTS/<path>`, the executable ones
  executable. Only the files that the host lacks travel, compressed; a second run of the same build sends none. Take
  `brd-host snapshot` before the build and pass it as `--expect-commit <commit>`: a run of another tree then refuses
  with `tree_changed` (75), as the binaries would run with other sources. `predates` (an agent before artifact sets) and
  `platform` (a host of another system or processor) are 75 too: build and run on the host as before.
- `brd-host` ships the working tree as it is: HEAD plus the tracked and untracked changes that git does not ignore, as
  one commit. Your index, files and refs stay as they are. Ignored files stay local, and the host has its own.
- `--head` runs the committed HEAD only, and refuses a checkout with local changes (`local_changes`).
- `--fetch <dir>` copies the new entries of `<dir>` back into this checkout. The path is relative to the root of the
  slot, such as `out/test-results`. Repeatable. In a lease of Branch Deck, `--fetch notes.local` brings the files into
  the notes of the lease: `notes.local` is the one link a fetch writes through.
- `--apply` brings back the changes that the command made to tracked files, such as `cargo fmt` or new snapshots, and
  applies them to the working tree, not to the index. A patch that does not apply refuses with `apply_failed` and keeps
  the patch in `<git dir>/branch-deck/host/runs/<run>.patch`, in a lease in `notes.local/brd-host/<run>.patch`.
- `--nice` is 10 by default, so the runs of `bt --host` go first. bt passes `--nice 0 --no-outputs`. A niceness below
  the one of the agent runs at the agent's, and the `running in` line names the niceness that the command got.
- `--heavy` makes a heavy run of a command that `heavy` of `[host]` does not name (see "Heavy runs").
- `--exclusive` makes a measurement that needs a quiet host, an A/B or a benchmark (see "Exclusive runs"). Never for
  an ordinary check: it stops every other run of the host while it runs.
- `--measure-as <class>` makes a heavy run whose measures are those of the class, not of its command (see "Heavy
  runs"). Not needed for an ordinary run: a command without a measure takes the measure of its program.
- `--group <group>`, or `BRD_HOST_GROUP` in the environment, names the group of the run in the heavy queue, by
  default the session that holds the lease of the checkout, else the checkout (see "Heavy runs"). Never one per agent
  or per run, and never a lock of its own around `brd-host run`.
- `--priority high|low` orders the run among the waiting runs of its group: `high` for a gate that unblocks other
  agents. `low` also yields to the runs of other groups: the ones that join go ahead of it, at most 8 times; set it
  only to give way to others, never for the order of your own runs. `brd-host prioritize <host> <run> <level>` changes
  it for a run that waits.
- The run goes to the repository of the same name as this one on the host, beside the main repository of the host
  file. `--repo` names another one.
- `--report-fd <n>` writes one JSON report of the run to the descriptor `n` on every way out. stdout then holds only
  the stdout of the command, byte for byte. `brd-host schema` prints the shape of the report.
- The command gets the login environment of the user on the host, 65536 open files, and `BD_HOST_RUN`,
  `BD_HOST_AFFINITY`, `BD_HOST_COMMIT` and `BD_HOST_SLOT`, and `BD_HOST_ARTIFACTS` with `--artifacts`. The tools come from the login `PATH` of the host.
- The command needs no login shell: it has the login environment already. A shell line goes through `zsh -c`. On
  macOS never use `bash -lc` or `sh -lc`: their `/etc/profile` puts `/usr/bin` first, so the command gets the old
  Apple Git and not the git of Homebrew. The run then writes a warning after its `running in` line.

```sh
brd-host run studio --fetch out/test-results -- zsh -c 'make test > out/test-results/log.txt'
```

A Mac host stays awake while a client talks to it and while a run goes on.

### Heavy runs

The heavy runs of a host share its cores, whatever their repository: two full test suites at once both slow down
until their tests fail on timeouts, which are no flakes. A heavy run is admitted while what its command used in its
last runs fits beside the holders and the busy cores of the host outside them (the runs that are not heavy and
processes of no run: the agent samples the whole host every 2 s); a command without a measure (its first runs, any new
command) takes the whole host and waits for a quiet one (at most a fifth of its cores busy), and so does one that
measured the whole host. A measure is the level of the heavy phases of the last runs (the cores at or above which 30 %
of their work ran), not their mean, so a gate that builds on 16 cores for minutes and runs on one for hours expects
16. From 10 min after its start every heavy run counts its live use of the last 5 min instead, never less than its
peak of those 5 min, so the queue starts beside its quiet tail. The queue takes turns between groups (`--group`, else
the session that holds the lease, else the checkout of a run) and is first come first inside one but for `--priority`,
so the runs of an orchestrator's agents wait as one group and the runs of others go between them, at most 8 ahead of
each run of the group (a `low` run lets them all go ahead, also at most 8), and a place that grows is no reason to cancel; a run of the checkout on another commit with the
same measures replaces the waiting one, so a re-gate after an amend needs no cancel; a head of the queue that waited 15 min starts on a free
turn whatever the load; a short run (its last passed runs took at most 2 min, a lint) joins ahead of the long runs,
each of which it passes at most 4 times, so do not cancel a long run that a short one passed. The measures of a command do not depend on the paths of its `--fetch` directories, so give
each run an output directory of its own and fetch it. A command without a measure of its own, such as a script with
the commits of the run in it, takes the measure of its program (`scripts/bench gate`, the command of a `zsh -c`
script), else half of the host until a run of it is measured; `brd-host runs` says which. `--measure-as <class>` names
the measures only of a command that is another kind of work under the same program, one class per kind of work of
about one weight; never two works of other weights in one class. A line `the heavy turn of the host is locked by …; this run
keeps its place in the queue and looks again` is a wait too, never a reason to cancel. A run is heavy when a pattern of `heavy` of `[host]` of the
commit matches its command, or with `--heavy`. `bt --host` passes no flag: a bt run is heavy only once its repository
names `./community/tools/bt.cmd …` in `heavy`, and the IntelliJ monorepo decides that on its own. A heavy run says
`brd-host: a heavy run by …`, then waits for the heavy turn before it takes a slot, with a line at once and once a
minute: `brd-host: run <run> waits 3 min for the heavy turn of the host, 7.5 of its 20 cores, 117 min left: run <run>
of <repo> holds 12.0 for 4 min (<command>, measured), the host is busy with 6.3 of 20 cores outside the heavy runs, 1
run ahead: …; a wait, not a hang: …`. At the end of its command
a run says `brd-host: the command used 7.5 cores on average and 14.0 at its peak, of the 20 of the host`, which the
next runs of that command are expected to use. Never cancel and rerun it locally for it, and never
treat a test that failed on a timeout beside another heavy run as a flake to fix. `brd-host runs <host>` names the
holder and each waiting run with their times. A waiting run keeps its place while you follow it or wait for it
(`brd-host run`, `wait`, `follow`): it never ends by the time it waited. Only after 2 h with none of them it ends with
`abandoned` (exit 75), as its client is gone: start it again only if you still want it, never locally as a plain
command, as under the load of this machine its tests fail on timeouts. An agent before `abandoned` ends a wait of 2 h
with `heavy_timeout`; read `brd-host runs <host>` and run it again later, or through a set of hosts. A run that is not
heavy runs at once, and its command gets 2 h: then the host interrupts it, gives its slot back and ends it with
`light_timeout`, so run a longer command with `--heavy`.

### A set of hosts

`<host>` of `run`, `wait`, `follow`, `cancel`, `fetch` and `forget` can be the name of a set of hosts that the user made
(`brd-host set any studio local --idle-only local`). A run to it asks each member within 3 s what it would meet there and
says one line, `brd-host: studio: starts in ~12 min, runs ~4 min; local: starts now, runs ~6 min, only at once; chose
local`, then runs on that member; its report names the member. A heavy run goes to a member other than the first only
when that member ran the command before. A member `only at once` refuses a run it has no room for with `busy`, nothing
runs there, and the run goes on to the next member by itself: no action. `wait <set> <run>` goes to the member that took
the run. A set takes no `--exclusive`: a measurement names its host. Making or changing a set is the user's.

### Exclusive runs

`brd-host run <host> --exclusive -- <command>` is for measurements only (an A/B pair, a benchmark, a timing that a
neighbour would spoil), never for an ordinary check or gate. It is a heavy run that waits until no other run is in its
command, of any repository, and every sample of the host of the last 30 s is quiet; its wait line says `all its 20 cores
of a quiet host, as an exclusive run`, `waits for run <run> of <repo> to end: <command>` and `the host was busy with up
to 11.2 of 20 cores in the last 30 s`. While it waits at the head of the queue for the runs to end, the new runs that
are not heavy wait for it for at most 5 min (`… waits for the host to drain (…); this run starts when the measurement
ends, or in at most 3 min`), and no heavy run starts past it. Once that drain has ended without a quiet host, the
heavy runs behind it start past it in their order while they fit (`took the heavy turn of the host after <n> s, past
the exclusive run <run> of <repo> at the head of the queue, …`); it keeps its place and starts once the host is quiet,
or ends with `abandoned` after 2 h without a client. While it holds the turn no heavy run is admitted, and each new run that is not heavy waits
before its slot with
`brd-host: run <run> waits 2 min for a measurement: run <run> of <repo> holds the host for 5 min (<command>); a
measurement holds the host; this run starts when it ends` (the step `exclusive` of its phases, at most 1 h, then
`slot_timeout`). A process of no run can still load the host: read the line `took the heavy turn of the host after
<n> s, the host busy with <x> of its 20 cores` before the numbers. An
agent of an older build refuses it before the start with `bad_config`: `brd-host upgrade <host>` after the user agrees.

One heavy run is one check: `cargo nextest run --workspace`, `pnpm lint:backend` and `pnpm e2e` go as three runs, never
as one `zsh -c '… && … && …'`, and an A/B loop of `pnpm e2e` is one run per side. A bundle holds the turn for an hour
and more, while the fast lanes and the checks of other sessions wait; between runs the turn goes round.

A heavy run that waits is superseded by a later run of the same checkout and the same command (the words it runs,
without `nice` or `time` before them): the later run says `brd-host: replaces run <run>, which waited <time> …` and takes
its place, and the waiting run ends with `superseded` (exit 75), before its lend, so nothing of it ran. Never run a
superseded run again, here or there: `brd-host wait <host> <later run>` waits for the one that replaced it. A run that
holds the turn is never superseded. `brd-host: run <run> of this checkout also waits for the heavy turn, …: <command>`
says that your checkout queued another command: withdraw the one you no longer need.

The moment you learn that the head of your waiting heavy run is stale (a review asks for a fix, you amend or drop the
commit), withdraw it, before the fix has a new head: `brd-host withdraw <host> <run> --reason '<why>'` in the checkout
that started it. Do not wait for the next gate to supersede it: until then it may take the turn and run for an hour
for nothing. It leaves the queue and ends with `withdrawn` (exit 75): nothing of it ran, never run it again. A run that
took the turn refuses with `not_withdrawable` and runs to its end; leave it.

A heavy run can wait for hours for its turn, so start it with `--max 9m` and wait for it with one `brd-host wait <host>
<run> --max 4h` in the background (else foreground waits of 9 min), rather than in a call that a tool kills at its
timeout: SIGTERM and SIGHUP cancel the run on the host as Ctrl+C does; SIGKILL leaves it going: `brd-host cancel <host>
<run>` then.

`bt --host <host> <the usual bt args>` runs a test of the IntelliJ monorepo the same way. It ships the working tree,
HEAD plus the local changes as one commit, as `brd-host run` does. The new run directories of `out/bt-runs` come back.

### The lines of a run

- `brd-host: run <run> of <commit> on <host>` comes first. Keep the run id: `wait`, `follow`, `cancel` and `fetch` need it.
  It is enough alone: `brd-host wait <run>` finds the host and the checkout of a run that this client started, from
  any directory (see "The run id alone").
- `brd-host: running in <slot> (slot <n>): load …, nice …, … open files, git <version>, …` comes right before the
  command.
- `brd-host: phases: …` comes at the end. Read it before you guess where the time went.

All the lines of `brd-host` and the stderr of the command go to stderr. stdout is only the stdout of the command, byte for
byte: a long line, a carriage return and a last line without a line end arrive as the command wrote them. An agent of
an older build does not keep every byte: it cuts a line longer than 64 KiB, drops a carriage return and ends a last
line. `brd-host upgrade <host>` replaces it after the user agrees.

| Step | Where | A long step means |
|---|---|---|
| `hash`, `objects` | here | `--artifacts`: the hash of the files, then the upload of the ones the host lacks, on a slow link. |
| `pack`, `upload` | here | The pack of the missing commits is large: the host is far behind this history. |
| `artifacts` | host | `--artifacts`: the host waited for the files, then copied them for the run. |
| `heavy` | host | Other heavy runs of the host went first, or the host was busy outside them. |
| `exclusive` | host | A run that is not heavy waited for a measurement (`--exclusive`) that held the host. |
| `git` | host | Branch Deck upgraded the git of the host with Homebrew, and the run waited for it. |
| `slot` | host | Every slot was lent, and the run waited in the queue. |
| `pack_wait` | host | The slot was ready before the pack came. |
| `checkout` | host | A diff with many files, or a forced checkout: the log then says why. Minutes for a small diff: the volume of the slot hangs, and every git on it waits. |
| `prepare` | host | A `[[host.prepare]]` step of `.branchdeck.toml` ran, because its inputs changed. |
| `command` | host | The command itself. |
| `measure` | host | The cores of the command were measured outside it: a look at the Bazel servers of the slot before it, the last sample after it. Minutes: the volume of the slot or of a Bazel output base hangs. |
| `stage`, `fetch` | host, here | The outputs and the fetched files are large. |
| `total` | here | The whole call. |

`brd-host runs <host>` lists the runs that the host keeps, each with its steps of 0.1 s or more, then the heavy turn:
who holds it and who waits; a run that a refusal ended says `finished, refused <code>` and its message on the next line.
`brd-host disk [<host>]` says what the lease pools of a host hold on disk (every host without one). `brd-host slots <host>`
shows the lend table of the host: each slot, its state, its run and the queue. `(abandoned)` marks a slot whose run is
gone by the processes of the host, as its agent judged them; an agent of an older build marks none.

## A heavy command here

```sh
brd-host here [--measure-as <class>] [--group <group>] [--priority high|normal|low] [--max-wait <duration>] [--nice <n>] -- <command> <args>
```

On a machine with the host `local`, a heavy command of this checkout whose build is here, such as `cargo nextest run
--workspace` or `cargo clippy --workspace` in a lease, waits for the heavy turn of this machine as a heavy run of it
does, then runs in the current directory and exits with its code; no slot, no pack, and no build again. The command
gets the jobs of `branchdeck.hostJobs` and the `TMPDIR` of a run, runs in a process group of its own, which ends with
it, and keeps its measures apart from those of a run. Its lines say the wait as a run's do, Ctrl+C or SIGTERM while it
waits leaves the queue (130), and one while it runs reaches the command; a wait past `--max-wait` (2h by default)
refuses with `heavy_timeout` (75) without running the command. Stop it with SIGINT or SIGTERM, never SIGKILL: its
command runs in a group of its own, which a SIGKILL of `here` leaves running outside the turn. Run it in the foreground or as a background command of the
harness, as any command.

## The disk of a host

A host has the agent only: no Branch Deck app and no `brd` binary. Never install, copy or link either there, and never run
`brd lease` on a host through `brd-host run`. Below `branchdeck.leaseMinFree` of the host the agent frees space by
itself, once a minute: the trash, the free slots past `branchdeck.leaseMaxSlots`, then the build output and the free
slots below the limit, as a `brd lease get` does; below one and a half of it, the trash that earlier deletes left, the stale
build output of the leased slots and the build output of the free slots but the next one, ahead of the minimum. `brd-host trim <host> [--max <n>] [--plan]` deletes the free slots past
the limit now, as `brd lease trim` does there; `brd-host disk <host>` shows what a trim deletes next. Ctrl+C, SIGTERM or SIGHUP
ends `trim` and `upgrade` at once (130); the host goes on with the request it has. An agent without
the feature `trim` names `brd-host upgrade <host>`: ask the user for it.

## The statistics of a host

`brd-host stats [<host>] [--days <n>] [--json]` sums the runs that ended there in the last `n` days (7 by default, 90 at
most), of every host without one: the waits against the work by phase, the heavy queue (behind holders, or at the head
of a free turn for the load of the host), per repository the runs that got a warm slot of their checkout and why the
others missed it, and per command what the warm hits, the hits on a slot cleaned since and the misses took (a p50 from 5
runs), the outcomes, the runs that ended before their command, the cores, the 30 commands that waited longest, what each
exclusive command cost (the time it held and drained the host, the runs that waited in it, its outcomes), and the bytes.
The line `heavy turn by the minute` comes from the series of the heavy turn that the agent keeps for 30 days: the idle
cores of the host while heavy runs waited, by why no run started, and the processes outside the runs that took cores
then. Read it before you guess why heavy runs wait; an agent without the feature
`stats` names `brd-host upgrade <host>`: ask the user for it.

## Exit codes

| Exit | Meaning | What to do |
|---|---|---|
| The code of the command | The command ran to its end. | Read the output as for a local run. |
| 75 | The host did not run the command: a refusal before the start, such as `unreachable`, `behind` or `slot_timeout`. | Run the command locally. |
| 75 with `abandoned` | No client followed or waited for the run for 2 hours while it waited for the heavy turn: nothing ran. | Run it again only if still wanted, never locally; keep a `brd-host wait` going for a run you want. |
| 75 with `heavy_timeout` | An agent before `abandoned`: other heavy runs held the heavy turn for 2 hours. | Never locally: `brd-host runs <host>`, then run it again later. |
| 75 with `superseded` | A later run of your checkout and command took its place before it started: nothing ran. | Never run it again: `brd-host wait <host> <later run>`, for the later run that the message names. |
| 75 with `withdrawn` | Its checkout withdrew it from the heavy queue before it started: nothing ran. | Never run it again; gate the new head when it exists. |
| 75 with `long_queue` | `--max-queue`: the estimate of the host, of every member of a set, starts the run later than the bound: nothing was started. | Run it again later, or through a set of hosts; a heavy check never as a plain command here. |
| 75 with `busy` | Every member of the set that it tried took runs only at once and had no room: nothing ran anywhere. A single `busy` line is no end: the set goes on to its next member by itself. | Run it to the set again later; never as a plain command here. |
| 124 with `still_running` | `brd-host wait` or `run --max` passed its `--max`; the run goes on, and nothing was cancelled. | `brd-host wait <host> <run> --max 4h` in the background, else `brd-host wait <host> <run>` again. A command that itself exits 124 has no `still_running` line. |
| 130 | Ctrl+C before the command, or a second Ctrl+C. | Before the command, nothing ran. After a second Ctrl+C, the run goes on: `brd-host follow <host> <run>` shows its end. |
| 255 with `light_timeout` | The command of a run that is not heavy ran for 2 hours: the host interrupted it and gave its slot back. | Run it again with `--heavy` only if it needs that long. |
| 255 with `unknown_run` | The run started and is gone on the host. Whether its command ran is unknown. | Never rerun it locally on your own. Tell the user. |
| 255, any other | The link broke after the start, the fetch or the changes failed, or a request other than a run failed. | Read the message. A lost run goes on: `brd-host follow`. |
| 2 | A usage error. | Fix the command line. |

`brd-host schema` prints every refusal code with its exit code. Act on the code, never on the message.

## Wait for a run

`brd-host wait <host> <run> [--max <duration>]` waits for the end of a run in one call of at most `--max` (9 min by
default, `90s`, `9m`, `1h30m`, up to `24h`): under the timeout of your tool in the foreground, or `4h` as one command in
the background. It finishes the run in the checkout that started it, whatever the working directory, and says so
when that is another one.

- While it waits it says only one line per change of the state of the run, with the time: `brd-host: 14:02:11 run <run>
  waits for the heavy turn of studio, 1 run ahead: …`, `… checks out its commit and prepares on studio`, `… runs its
  command on studio`. Never filter its output, and never poll `brd-host runs` or a marker file beside it.
- At the end it copies the files of the run, applies its changes and forgets it, as `run` does, puts the whole output
  into `<git dir>/branch-deck/host/runs/<run>.log` (in a lease of Branch Deck `notes.local/brd-host/<run>.log`), and
  says a summary: the exit, the phases, the copied files, the path of the log with its line count, and its last 30
  lines. Read the log with your tools for more, at the path the summary names. It exits with the
  exit code of the command.
- Past `--max` it exits 124 with `still_running` and the state, and the run goes on: run the same `wait` again. Never
  wrap it in `timeout`. A host that did not answer the whole time is `timed_out` (255): the run can go on there.
- A `wait` after the end answers again at once from what the first one wrote. While the `run` of the run still goes on
  in the background, that process finishes it, and a `wait` says `still_running` until it did.
- Ctrl+C, SIGTERM or SIGHUP leaves a wait (130), and the run goes on.
- In the background a wait needs no terminal and reads no stdin: it says the same lines, one per change of the state,
  a few in an hour of a queue, then the summary, and exits with the exit code of the command, which is when the
  harness wakes the agent. Read its output only then. One background wait per run is enough: a second one of the same
  checkout only waits for the first to finish the run. A background wait that its harness stopped (130) leaves the
  run going: start another one.

## A lost link, follow and cancel

The run lives on the host, not on the connection. A lost link connects again, with waits from 1 s up to 30 s, and the
output follows from the last line it showed. After 10 min without a reply the client exits with 255 and names the
command that follows the run.

- `brd-host follow <host> <run>` follows a run from its first line. Ctrl+C, SIGTERM or SIGHUP leaves at once (130), and the
  run goes on, so stopping a follow in the background is safe.
- `brd-host cancel <host> <run>` asks the host to interrupt a run. `follow` shows its end.
- `brd-host prioritize <host> <run> high|normal|low` moves a heavy run that waits among the runs of its group; with
  `low` the runs of other groups that join from then on go ahead of it, at most 8 times.
- `brd-host withdraw <host> <run> [--reason <why>]` takes a heavy run of this checkout that waits out of the queue: it
  ends with `withdrawn` and runs nothing. A run that took the turn refuses with `not_withdrawable`.
- `brd-host cancel-unfinished [--max <duration>] [--json]` cancels each run of this checkout whose end it has not
  finished, on the host that its record names: the hosts in parallel, each for at most `--max` (5 s by default). The
  record of a cancelled run goes; a run of a host that did not answer stays. A return of a lease of Branch Deck runs it
  by itself before it frees the slot (`cancelled_runs`, `uncancelled_runs` of `brd lease return`): a run that you leave
  in a lease has no client after the return, and a heavy one would hold its place in the queue up to `abandoned`.
  Wait for the runs you need before the return.
- Ctrl+C in `brd-host run` cancels the run on the host and shows the output to its end. A second Ctrl+C leaves at once.
- `brd-host fetch <host> <run> [--fetch <dir>]` copies the files of a run whose copy failed (`fetch_failed`). Run it in
  the checkout of the run: the record of the run there says which files come. Without the record, only `--fetch`
  directories come.
- `brd-host forget <host> <run>` removes the files of an ended run on the host; `run` does it at the end of each run.
  The host keeps the end and the last 1 MiB of the log of the last 100 forgotten runs, each a day at most, and an ended
  run that nobody forgot with its files for a day.
- `brd-host runs <host>` lists the runs that go on and the finished ones: `finished, exit N, started <time>, took
  <duration>`. `brd-host follow <host> <run>` of a finished run shows what the host keeps of its log and exits with its
  exit code. `brd-host runs` without a host, or `brd-host status`, lists every host, each after a line `<host>:`.

### The run id alone

`wait`, `follow`, `cancel`, `withdraw`, `fetch` and `forget` take `[<host>] <run>`: without the host, the run names
it, by `<run>.host` of its checkout, else by `~/.config/brd-host/runs/<run>.json`, which `run` writes before each
start (kept 7 days), else the one host of the client; with several hosts and no note, `usage` names them. `wait`,
`withdraw` and `fetch` act in the checkout that started the run when the working directory is another checkout, such
as the main checkout a shell went back to, or none. `brd-host follow <host>` without a run refuses with `usage` and
names the runs of the checkout without an end.

## The host slots

The host keeps a fixed set of warm slots per repository (`branchdeck.hostSlots` of its git config, 4 by default). Each
run borrows one for that run only. A run gets the slot that its affinity used last, else the one used longest ago,
else it waits in a queue with one line a minute; `brd-host runs --json` names the `repo` of each run and its `slot`
(`n`, `choice` `affinity`, `idle` or `yielded` (the idle slot of the pin of another lease), `waited`, `cleaned` when a
clean emptied it since, `missed` why an `idle` or `yielded` run missed the slot of its checkout). After an hour it refuses with `slot_timeout`. A host that keeps no slot for the repository (`branchdeck.hostSlots` 0, or a last `brd-host slots --local --shrink 0`) refuses the run at
once with `no_slots`, and a set does not choose it; the message names the command that raises the limit, which is the
user's to run. At the end of each run
the slot comes back: the processes of the run stop, and its changes go. The ignored files stay as the warm cache, until
the slot has been idle 6 hours (`branchdeck.hostSlotIdleClean`): then the keeper applies the clean rules. So
nothing keeps or returns a slot by hand.

In a repository of `pin = true` in `[host]` (accio) each run of a lease pins one slot of the host to its checkout:
every later run of the lease, the gate and each focused `cargo nextest -p X` alike, runs in that one warm tree. The pin
is a preference: a run of another checkout that finds no idle slot without a pin takes the idle pinned slot used
longest ago, and the next run of that lease pins another slot, cold (its log says whose pin a run took). A run waits while another run of its lease, such as its gate, holds the slot, and says
`waits for slot <n> of <repo>, pinned to this lease, which its run <run> holds for <time>`: that is the rule, one series
in one tree, never a reason to cancel. `--no-pin` runs it in another slot, cold. The end of the lease unpins the slot,
and a pin lapses 6 h after its last run. `brd-host slots <host>` names each pin; a wait line names the idle pinned slots
that the run cannot take and why. The agent does the lend and the git of the host in process, so the host needs
no `brd` binary.

## Move commits, not trees

Code reaches the host only as a thin pack of the commits that the host lacks. Never rsync or scp a working tree, and
never push to the host by hand. Bring files back with `--fetch`, the outputs of `[host]`, or `--apply`.

A host that has none of the commits near HEAD refuses with `behind`, because the pack would hold the whole history.
Only the user moves the host, such as with `bt --host <host> --prepare` in the IntelliJ monorepo.

## `[host]` of `.branchdeck.toml`

A repository asks the host for more with the table `[host]` of `.branchdeck.toml` in its root. A commit without that
table has no prepare steps, no environment of its own and no outputs. The host reads the file from the commit of the
run. An unknown key or a value of the wrong shape ends the run with `bad_config` before the command; the message of
an unknown key says when it can be a key of a later Branch Deck, and then the user updates brd-host on both ends. A
step that fails ends it with `prepare_failed`.

```toml
[host]
# Paths that the command makes and that come back to this checkout. The host removes each one before the command.
outputs = ["tests/results", "playwright-report"]
# The commands of the heavy runs, which share the cores of the host by their measure: `*` matches any characters.
heavy = ["cargo nextest run*--workspace*", "pnpm e2e*"]

[host.env]
RUST_BACKTRACE = "1"                   # a text, as it is
PATH = { prepend = ["~/.cargo/bin"] }  # also `append`; a relative entry is below the slot root
E2E_PORT = { port = 3100 }             # 3100 plus the slot number, or the next free TCP port
CI = { unset = true }                  # removed

# Runs before the command when its inputs changed since its last success in the slot, or a path of `creates` is missing.
[[host.prepare]]
name = "pnpm install"
run = ["pnpm", "install", "--frozen-lockfile"]
inputs = ["pnpm-lock.yaml"]
creates = ["node_modules"]
```

`[host]` installs no tool on the host. The host provides the tools on its login `PATH`.

## Refusals

A refusal says `brd-host: <code>: <message>` on stderr. Give the message to the user when the cause is on the host.

| Code | Meaning |
|---|---|
| `unreachable` | No address answered, or ssh of a host of `--via ssh` failed. The host can sleep or be off. |
| `behind` | The host lacks the history near HEAD. The user moves the host. |
| `untrusted` | The agent identity changed, or the agent does not allow this client. The user runs `brd-host setup <host>`. |
| `no_host` | This machine has no host file for the alias: the host was never set up from here. |
| `schema` | The agent speaks another protocol. Ask the user for `brd-host upgrade <host>`. |
| `lease_failed`, `slot_timeout` | The host lent no slot. Exit 75: run locally, or try again later. |
| `no_slots` | The host keeps no slot for the repository: nothing ran. Exit 75: run on another host or locally, and tell the user the command of the message that raises the limit. |
| `abandoned` | No client followed, watched or asked for the heavy run for 2 hours while it waited: nothing ran. Exit 75, but never run it locally; run it again only if it is still wanted. |
| `heavy_timeout` | An agent before `abandoned`: other heavy runs held the heavy turn for 2 hours. Exit 75, but never run it locally: `brd-host runs <host>`, then run it again later. |
| `light_timeout` | The command of a run that is not heavy ran for 2 hours: the host interrupted it and gave its slot back. Exit 255; a longer command is a heavy run, `--heavy`. |
| `superseded` | A later heavy run of the same checkout and command, or of another commit with the same measures (the gate of an amended head), replaced it while it waited: nothing ran. Exit 75, but never run it again: wait for the later run that the message names. |
| `withdrawn` | Its checkout withdrew it while it waited (`brd-host withdraw`): nothing ran. Exit 75, but never run it again: the message names who withdrew it and why. |
| `not_withdrawable` | The withdraw changed nothing: the run holds the turn, ran, ended, is not heavy, or another checkout started it. The run goes on. |
| `long_queue` | `--max-queue`: the host, every member of a set, would start the run later than the bound: nothing was started. Exit 75, but a heavy check never locally: run it again later. |
| `busy` | A member of a set that takes runs only at once had no room: nothing ran there, and the run went to the next member. |
| `local_changes` | `--head` with uncommitted or untracked changes. Commit first, or run without `--head`. |
| `tree_changed` | `--expect-commit`: the tree changed since `brd-host snapshot`, so the artifacts are of another tree: nothing was sent. Build again. |
| `predates`, `platform` | `--artifacts` to an agent before artifact sets, or to a host of another system or processor: nothing was sent. Exit 75: run the build on the host as before; ask the user for `brd-host upgrade <host>` for `predates`. |
| `artifacts_missing` | The files of `--artifacts` did not reach the host: nothing ran. Exit 75. |
| `git_failed` | A local git call failed: the snapshot, the candidates or the pack. Exit 75: run locally. |
| `old_git` | The git of the host is below the floor of Branch Deck, and Homebrew cannot upgrade it. Exit 75. Give the message to the user. |

## The Local Network permission on macOS

macOS decides a connection to the local network by the responsible app of the process. An app without the permission
gets `No route to host` for each child. The client handles this itself: after a refused connect it connects through
`/usr/bin/nc`, which it starts responsible for itself. TLS stays end to end.

- A plain `nc` or `ping` from such an app fails too, so it does not tell the permission from the network.
- When the relay cannot pass the permission, `unreachable` says `macOS Local Network privacy can refuse …`. Without
  that sentence, `No route to host` is the network: the host sleeps or is off. Tell the user. Do not work around it.

## The upgrade

`brd-host upgrade <host>` sends this `brd-host` binary to the agent of a macOS host over the link, without ssh. Run it
only after the user agrees. `--binary <path>` sends another binary. `--force` sends the same build again, or a lower
version. A watchdog on the host brings back the previous binary when the new one does not listen (`rolled_back`). Runs
in flight go on. `brd-host: <host> runs another build of brd-host (…); runs work across builds, so this is no error: …`
is a hint, not a failure: go on, and ask the user before an upgrade.

`brd-host: warning: slots on <host> are on another volume than the home of the agent: …` after an upgrade or a setup
means: macOS keeps Full Disk Access for the code identity of a binary, and the ad-hoc signed agent is a new identity
after each upgrade, so its runs in those slots hang in their checkout. Tell the user: the pools go to the home volume, or
the agent gets Full Disk Access again in System Settings on the host.

`brd-host upgrade` also replaces this skill in each selected agent directory when its copy is unedited and comes from
another build. An edited copy stays: `brd-host skill install --force` replaces it.

## The files

- Here: `~/.config/brd-host/identity.crt` and `identity.key`, one host file per alias in `hosts/<alias>.json`, and one
  set of hosts per name in `sets/<name>.json`.
- On the host: `~/.cache/brd-host/runs/<run>/` (`events.log`, `exit.json`, `supervisor.log`), the history of the ended
  runs in `~/.cache/brd-host/history/`, the files of `--artifacts` by their SHA-256 in `~/.cache/brd-host/objects/`
  (at most `branchdeck.hostObjectCacheMaxSize`, 20 GiB by default, of the global git config of the host) and, on macOS,
  `~/Library/Logs/brd-host.log`. Read them only through the user or a run, never over ssh on your own.
