# Runs on the Mac Studio and This Mac (`brd-host run any`)

**Status:** Active  
**Updated:** 2026-12-25  
**Tags:** [tests, e2e, nextest, studio, brd-host, host-set]

## Summary

This Mac runs several agents at once; under that load a full `cargo nextest run --workspace` takes minutes longer
and a full `pnpm e2e` fails on timeouts. The heavy checks run on a host through `brd-host`
([brd-host](../../openspec/specs/cli/host/spec.md), [Host Runs](../design/host-runs.md)): the client
`~/.local/bin/brd-host` here, which `brd install` links to the app bundle, and `brd-host serve` on the host. A run
ships the working tree as it is, committed or not, runs the command in a warm host slot that the host lends to that
run, streams its output here and exits with the command's exit code. `brd-host skill install` writes the skill of the
binary, with the spec as its reference. The setup of a host is in [Runs on Another Mac](../guide/host-runs.md).

The target is the set `any`: the Mac Studio, the user's second Mac, first, and this Mac as a member that takes a run
only when it has room at once (`idle_only`). A run goes to the member where it would end first, so the agents of a
burst no longer queue one by one on the Studio. Where `brd-host set any` prints no set (another Mac, a new setup), run
to `studio`: never treat the `no_host` of `any` as a reason to run the command here.

```bash
brd-host hosts                                             # instant overview of sets, hosts, capabilities and notes
brd-host hosts --refresh                                   # probe all hosts in parallel and refresh cached profiles
pnpm rust:affected                                         # the Rust tests a change reaches: it runs brd-host itself
pnpm rust:affected --build here                            # builds the m and l runs here, the host only runs them
brd-host run any -- cargo nextest run --workspace          # the Rust suite
brd-host run any -- pnpm e2e                               # the whole E2E suite
brd-host run any -- pnpm e2e tests/e2e/branch-row.spec.ts  # one spec
brd-host run any -- env DEBUG_E2E=1 pnpm e2e tests/e2e/x.spec.ts
brd-host run any -- pnpm lint:backend                      # cargo fmt --check and clippy: a check, edits nothing
brd-host run any --apply -- pnpm fix:backend               # the edits of cargo fmt and clippy --fix come back here
brd-host run any --apply -- pnpm e2e-up                    # the rewritten snapshots come back here
brd-host run any --heavy -- sh -c 'cargo build --release'   # a heavy command that `heavy` of [host] does not name
brd-host run any --fetch notes.local -- zsh -c 'mkdir -p notes.local; cargo nextest run -p host-link > notes.local/nt-1.log 2>&1'
brd-host run studio --exclusive -- <measurement>            # a measurement names its host: a set takes no --exclusive
brd-host run app30 --no-repo -- uname -a                   # arbitrary/admin/VM command without a git repo or slot
```

The rest of this page says `studio` where a fact is of the Studio (its 20 cores, its disk); `brd-host hosts` lists every
registered host (including Linux hosts such as `app30`) with its capabilities and per-host notes from
`~/.config/brd-host/agent/profile.toml`. `slots` names one host, `runs` (also `status`), `stats` and `disk` without a
host ask every host in parallel, and `wait`, `cancel`, `follow`, `withdraw`, `fetch` and `forget` take `any` too and go
to the member that took the run, or the run id alone: `brd-host wait <run>` finds the host and the checkout (or
`--no-repo` directory) of the run from any directory, also from the main checkout that a shell went back to.

yonder of the IntelliJ monorepo did these runs until 2026-10-28, when brd-host took them over and yonderd was retired.

## Use

- **Logs**: a run writes its logs into `notes.local/` of the slot, a name of its own per run (`nt-<sha>-<n>.log`), and
  `--fetch notes.local` brings them into the notes of the lease, which `notes.local` here links to: the one link a
  fetch writes through, and only to the notes of a lease of this repository.
- **Where**: in a lease (`brd lease get`), as every edit and build here. The Studio keeps four warm host slots of the
  repository ("Host slots" of [brd lease](../../openspec/specs/cli/lease/spec.md)) and lends one to each run for that run only:
  the slot this checkout used last, else the one used longest ago; with all four lent, a run waits and says so once a
  minute. Nothing is kept or given back by hand. `brd-host slots studio` shows the lend table.
- **What this repository asks of the host** is `[host]` of `.branchdeck.toml` in its root: the `outputs` that come back into the same paths here (`tests/results`,
  `playwright-report`, the nextest junit), the `heavy` runs (the whole Rust suite, `cargo clippy --workspace`, every
  E2E and Playwright run, the measurements, the release build, and the scripts of package.json that run them),
  `E2E_PORT` per slot, and `pnpm install` when the lockfile or package.json changed. A light iteration on the Studio
  names its crates (`cargo nextest run -p <crate>`, also with `-E` or `-R latest`); `-E` or `-R latest` without `-p`
  builds the whole workspace and waits in the heavy queue. A step and the command run in the login environment of the user there, with 65536 open files and `nice` 10,
  a heavy run at `nice` 0, as its turn reserved its cores (`--nice <n>`).
- **Heavy runs share the cores**: a run that `heavy` of `[host]` names, or one with `--heavy`, waits until the cores
  that its command used in its last runs (the 80th percentile of the last 5, by its samples) fit beside the heavy runs
  of the Studio and the live use of the others (runs side by side count the sum of their means and one joint burst, so
  the cores that `brd-host runs` says are held are fewer than the sum of its lines), whatever its repository, so two full suites never slow each other into
  timeouts. A command without a measure takes the measure of its program, else half of the Studio until it has one;
  one that measured all 20 cores runs alone; the queue takes turns between groups (`--group` or `BRD_HOST_GROUP`, else
  the session that holds the lease, else the checkout) and is first come first inside one but for `--priority
  high|low` (`brd-host prioritize` for a waiting run; a `low` run also lets the runs of other groups that join go
  ahead of it, at most 8 times), and no run of
  the queue overtakes the head but a run of the lane of the host: a class of `--measure-as` that
  `branchdeck.hostLaneClasses` of the global config of the host names (a merge queue, `accio-land*`) joins ahead of
  every other run that runs of the lane and of the turns passed fewer than 8 times, and may take
  `branchdeck.hostLaneCores` (below the cores of the host) past the cores of the host. The head starts on a free turn after 15 min in the queue whatever the
  load of the runs that are not heavy. A short run (its last 3 to 5 passed runs took at most 2 min, as `pnpm
  lint:backend`) joins the queue ahead of the long ones, each of which it may pass at most 4 times: `brd-host runs
  studio` says `(measured, short: ~50 s)` of it and `passed by 2 short runs (at most 4)` of a long one. The paths of the `--fetch` directories are no part of the key of the measures, so a run that
  writes to `out/air/light5` counts the measure of `out/air/light1`. A command whose other words change every run (a
  gate script with the commits of the run in it) takes the measure of its program, and `--measure-as <class>` only
  names another kind of work under the same program. The end of a run says `brd-host: the command used <mean> cores on average and
  <peak> at its peak, of the 20 of the host`, and `brd-host runs studio` shows both for each run. A pattern
  matches what a command runs, not how it is written: `playwright test*` every run of it (`npx`, `pnpm exec`,
  `npx -y`, `npx -p @playwright/test`, `pnpm playwright`, a runner or the binary by its path), `pnpm e2e*` also
  `pnpm -C web e2e`, `--dir`, `--filter`, `--registry <url>` and pnpm by its path, while a flag of pnpm takes no value
  (`pnpm --silent test:unit e2e` stays light): the value options and the flags are those of pnpm 12.18.0 and pnpm 10
  (`PNPM_VALUE_OPTIONS`, `PNPM_FLAG_OPTIONS` of `crates/host-link/src/config.rs`), and an option the two read
  otherwise counts both ways (`PNPM_DIVERGING_OPTIONS`: `pnpm --no-proxy e2e` is heavy). A shell
  that wraps a command counts by what it runs: `zsh -c 'pnpm install; pnpm e2e > e2e.log 2>&1'`, `bash -lc`,
  `env FOO=1 zsh -c`, a shell in it, a substitution `"$(…)"`, and a script file of the shipped working tree
  (`zsh probe/run.sh`, `./probe/run.sh` whose first line names a shell or that has no first line `#!`, `. ./lib.sh`)
  are heavy when any command in them
  is (`brd-host: a heavy run by `pnpm e2e*` of [host] in its script`); a shell's script file that the client cannot
  read from the working tree (outside of it, absent, over 256 KiB) counts as heavy. A polyglot wrapper that runs
  itself again under bash (`exec /bin/bash "$0" "$@"`) adds nothing: `$0` of a script file is that file and `$0` of a
  `-c` script the word after it, while a `$0` that names no file (the name of the shell, `$0` of the command itself)
  is a script the client cannot read. Before 2026-11-15 a wrapper went
  beside the run that held the turn. The wrapper itself counts too: a pattern that names it (`./probe/run.sh*`) matches.
  Each script is read once a run, 64 at most, past which, as past four nested shells or scripts, a script counts as
  heavy. `eval`, `xargs`, `sudo`, `$'…'`, `caffeinate` and a script by its path after a `cd` (`cd scripts &&
  ./e2e.sh`, read from the root) are not read: a heavy run through them says so with `--heavy`. Its wait
  says `brd-host: run … waits … for the heavy turn of the host, 7.5 of its 20 cores, … left: run … holds 12.0 for … (…,
  measured), …; a wait, not a hang: …` at once
  and once a minute. `brd-host runs studio` names the holder and the waiting runs, and `brd-host stats studio --days 1`
  how long the heavy runs of the last day waited, by command. A waiting run keeps its
  place while you follow it or `brd-host wait` for it; only one that no client was in contact with for 2 h exits 75
  (`abandoned`, `heavy_timeout` on an agent before it): never run it here as a plain command then, as this Mac's load
  is what fails its tests; run it on the Studio again, or through a set of hosts.
- **A set of hosts** (`brd-host set any studio local --idle-only local`, [Sets of hosts](../design/host-runs.md#sets-of-hosts)):
  `brd-host run any --max 9m -- <command>` asks each member what the run would meet there and says its choice in one
  line; a heavy run goes to this Mac only with a measure of the command here, and only when its agent admits it at
  once, else `busy` sends it to the Studio. A `busy` line is no end; a run that every member refused exits 75 with
  `busy`: nothing ran, so run it to the set again later, never here. `brd-host wait any <run>` goes to the member that
  took it. A run that is not heavy goes at once. This Mac is the host `local` (`brd-host setup --local --repo
  ~/projects/branch-deck`), and its global git config gives the heavy runs 12 of its 18 cores
  (`branchdeck.hostCores`), 6 jobs per command (`branchdeck.hostJobs`) and 2 slots (`branchdeck.hostSlots`), as its
  disk is short. A heavy run goes there only with a measure of its command there, so a command that has none stays on
  the Studio. **Never run a heavy command to `local` directly**, only through `any`: a direct run waits in the queue
  of this Mac, starts after 15 min whatever the load of the agent sessions, and
  holds the checks of other sessions behind it for an hour; through `any` it starts at once or answers `busy`. Measure
  a command on `local` (`brd-host run local -- <command>`) only while this Mac is quiet, with no agent sessions: a run
  beside more load than `branchdeck.hostCores` leaves room for adds no measure, and its log says `this run adds no
  measure of its command: …`.
- **A heavy command that runs here**: one that must run in this checkout, on its build, waits for the heavy turn of
  this Mac as `brd-host here -- <command>` instead of running beside its heavy runs: no slot and no pack, the exit
  of the command, run in the current directory with the jobs of the host, 130 for Ctrl+C while it waits,
  `heavy_timeout` past `--max-wait` (2h).
- **Long runs**: start a run that can take minutes as `brd-host run any --max 9m -- <command>` in the foreground: a
  refusal and a short command end in that call. On 124 (`still_running`) the run goes on, and a harness that runs a
  command in the background and wakes the agent at its exit (Claude Code `run_in_background`) starts one `brd-host wait
  any <run> --max 4h` in the background and goes on with other work: the wait says only the changes of the state of
  the run, then a summary with the path of the log of the whole output, and exits with the exit code of the command,
  which wakes the agent. In Pi the extension of `brd-host skill install` holds that wait by itself and says so in the
  result of the call, so a session of Pi starts the run with `--max 60s`; a subagent of Pi, which nothing wakes, waits in
  one call with `--max 55m` and the `timeout` 3400 of `bash`. Another harness without background commands runs `brd-host wait any <run>` in the foreground (9 min
  by default, under the 10 min of a tool call) while it exits 124. SIGTERM and SIGHUP of `brd-host run` cancel the run
  there, as Ctrl+C does, so never a `timeout` wrapper, a `brd-host run` in the background, a poll of a marker file, of
  `brd-host runs` or of the output of a background wait, or a `brd-host follow` loop. Until 2026-12-06 the rule was
  the foreground wait only: in 14 days the agents of this Mac ran some 4 000 waits of 9 min (about 416 h of blocked
  turns), 113 `until … 124` loops of their own and 154 polls of `brd-host runs | grep finished`.
- **A bound of the queue**: `brd-host run any --max 9m --max-queue 30m -- <command>` refuses at once with
  `long_queue` (75), nothing started, when every member that may take the run would start it later than 30 min by
  its estimate (10 min counted for each run ahead of an unknown length): the answer comes now, not as `heavy_timeout`
  after 2 h in the queue, which 149 heavy runs of agents met in the 14 days before 2026-12-06. Never run a heavy check
  here after it: run it again later.
- **One heavy run is one check**: `cargo nextest run --workspace`, `pnpm lint:backend`, `pnpm e2e` and each side of an
  A/B comparison are runs of their own, each with `--heavy` when `[host]` does not name it. A bundle (`zsh -c 'pnpm
  test:unit && for i in 1 2 3 4; do pnpm e2e …; done && pnpm e2e:webkit && …'`) held the turn for 1 h 19 min on
  2026-11-18 while the fast lanes of idea-1 and the checks of other sessions waited up to 75 min; between separate
  runs the turn goes round.
- **A later run supersedes a waiting one**: a heavy run of the same checkout and the same command (`nice`, `time` and
  the like before it aside, its environment not) takes the place of the one of that checkout that still waits for the
  turn, which ends with `superseded` (exit 75) before its lend: nothing of it ran, so never run it again; its message
  names `brd-host follow studio <later run>`. The later run says `brd-host: replaces run …, which waited …`, and
  `brd-host: run … of this checkout also waits for the heavy turn, …: <command>` when the checkout queued another
  command: withdraw the one you no longer need. A run that holds the turn is never superseded. On 2026-11-18 one session
  queued the same hour-long A/B batch on each new commit, and each would have run.
- **Withdraw a waiting run whose head turned stale**: `brd-host withdraw studio <run> --reason <why>` from the checkout
  that started it takes it out of the heavy queue before a fix has a new head to run; it ends with `withdrawn` (exit
  75), nothing of it ran, so never run it again. A run that took the turn refuses with `not_withdrawable` and runs on.
- **The disk of the Studio**: the Studio has no app and no `brd`; never put either there. Its agent frees space by
  itself below `branchdeck.leaseMinFree` there; `brd-host disk studio` shows the pools, `brd-host trim studio --plan`
  what a trim would delete, and `brd-host trim studio` deletes it, after the user agrees.
- **Exit codes**: the command's own; 75 when the Studio did not run it (unreachable, a refusal before the command):
  run the same command here then, but never after `heavy_timeout`, `abandoned`, `superseded` or `withdrawn`; 130 after Ctrl+C, which cancels the
  run there. `studio runs another build of brd-host … only after the user agrees` is a hint: the run goes on.
  `brd-host schema` lists every refusal code with its exit code.
- **Output**: stdout is only the stdout of the command, byte for byte, when the agent of the Studio is not older than
  the local brd-host. stderr has the lines of brd-host, and the run ends with `brd-host: phases: … command …, total …`:
  read that line before you guess where the time went (`heavy` is the wait for the other heavy runs).

## Measured

On 2026-10-24, with yonder, Studio load 4 to 22: `cargo nextest run --workspace` 4 min 7 s in a new slot (243.7 s of
tests), `pnpm e2e` 2 min 34 s, an `--apply` of `cargo fmt` 2.1 s, a rerun of the same tree sends no pack. On
2026-10-28, with brd-host: `cargo nextest run --workspace --no-fail-fast` 4 min 48 s in a warm slot (239.6 s of tests,
3605 tests), and 0.6 s of it before the command.

On 2026-11-24 this Mac became the member `local` of `any`. Its first runs, in new slots under a load of 40 to 140 of
the agent sessions: `pnpm lint:backend` 13 min 45 s (0.5 cores on average), `cargo nextest run --workspace` 46 min 37 s
(5400 tests, 1.1 cores), each after 15 min of waiting for the whole host. The next run to `any` chose the Studio:
`studio: starts now after a run of an unknown length, runs ~57 s; local: starts in ~46 min, runs ~14 min, only at
once; chose studio`. Those measures told the load, not the commands, and were removed the same day: since then a
run beside more load than the cores of the host leave room for adds no measure.
