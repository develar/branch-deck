---
name: brd-host
description: Run commands, builds or tests on remote macOS/Linux hosts or Windows VMs (brd-host run, --no-repo, bt --host), list brd-host hosts, or wait/cancel/fetch runs.
---

# brd-host

`brd-host` is the unified entry point for running commands on other machines of the user (macOS, Linux, or Windows VMs
hosted on them) over mTLS without manual `ssh`. By default it ships this checkout's working tree as a thin git pack into
a warm host slot; with `--no-repo` it runs arbitrary, admin, download, or VM commands directly on the host without a git
repository or slot. Output streams back, and the exit code is the command's.

`brd-host skill install` writes this skill into `~/.claude/skills/brd-host/`, `~/.agents/skills/brd-host/`, and
`~/.junie/skills/brd-host/` (when `~/.junie` exists). Full contract, refusal table, `[host]` schema, file layout, and
internals live alongside this file in `references/spec.md` and `references/design.md`.

## Registered hosts

Always start machine selection with `brd-host hosts` (instant, reads local cache, no network):

```sh
brd-host hosts                  # or `list`: sets (e.g. `any`) and hosts with OS/arch, cores/RAM, capabilities, notes
brd-host hosts --refresh        # probe all hosts in parallel via `hello` and refresh cached profiles
brd-host hosts --json           # machine-readable report (also with --refresh)
```

- Read each host's `capabilities` and `notes` before running anything there: `notes` carries machine-specific rules
  (volume constraints, sysctl limits, Windows VM SSH commands, tmpfs paths).
- `--refresh` probes every registered host concurrently; an unreachable host is marked with its error without stopping
  the others.
- Per-host profiles live on each machine in `~/.config/brd-host/agent/profile.toml` (reloaded on each `hello`, no
  restart needed) and are cached locally in `~/.config/brd-host/profiles/<alias>.json`.

## Who runs what

| Command | Who |
|---|---|
| `hosts`, `run`, `here`, `wait`, `follow`, `runs`/`status`, `slots`, `disk`, `trim --plan`, `hello`, `cancel`, `withdraw`, `cancel-unfinished`, `prioritize`, `fetch`, `forget`, `snapshot`, `schema`, `bt --host <host> …` | An agent, at any time. Cancel, withdraw, and forget only your own runs. |
| `brd-host upgrade <host>`, `brd-host trim <host>` | An agent, **only after the user agrees** (deploys a new agent / deletes worktrees on a shared machine). |
| `brd-host setup …`, `brd-host set`, `slots --shrink`, Homebrew installs, and any manual `ssh` or `sudo` on the host | The user only. |

Runs need no manual `ssh`: both ends pin each other's TLS 1.3 certificate (and `--via ssh` hosts are tunnelled in batch
mode by `brd-host` itself). Never install, configure, or restart the agent by hand; report what a refusal names.
The host `local` is this machine (`brd-host setup --local`): a run there uses a warm slot here with no pack transfer.

## Run a command

```sh
brd-host run <host|set> [--no-repo [--cwd <dir>]] [--head | --commit <rev>] [--fetch <dir>]... [--apply] [--no-outputs]
                        [--heavy] [--exclusive] [--measure-as <class>] [--group <group>]
                        [--priority high|normal|low] [--nice <0-19>] [--repo <path>] [--affinity <key>]
                        [--no-pin] [--max <duration>] [--max-queue <duration>] [--artifacts <dir|manifest>]
                        [--expect-commit <commit>] [--run-id <id>] [--report-fd <n>] -- <command> <args>
brd-host snapshot
```

Start every run that may take minutes in the foreground as `brd-host run <host> --max 9m -- <command>`: refusals (75)
and short commands finish in that call. On exit 124 (`still_running`) the run continues on the host; wait for it using
the run id printed on the first line:

- **Harness with background commands that wake on exit** (e.g. Claude Code `run_in_background`): one
  `brd-host wait <host> <run> --max 4h` in the background, and do other work meanwhile.
- **A session of Pi or junie-pi** (its `bash` has `background`): start with `--max 60s` instead of `9m`, as a plain
  call without `background`. A refusal is there at once; else the result says `[brd-host-wake]`: the session
  waits, and the end of the run wakes it. Do other work or end the turn, never `wait` yourself. Keep the stderr of the
  call visible; for a run whose `still_running` line you hid, call the tool `brd_host_wake`.
- **A subagent of Pi, or `pi -p`** (its `bash` has no `background`): one long call in the foreground instead of many short
  ones, `brd-host wait <host> <run> --max 55m` with `timeout: 3400` of `bash`. Its limit is the one you pass.
- **Any other harness**: `brd-host wait <host> <run>` in the foreground (9m default, under a 10m tool limit), repeating
  while it exits 124.

Never wrap `brd-host` in `timeout`. Never start `brd-host run` in the background, also not with `background: true` of Pi:
the end of the session stops the command, and SIGTERM/SIGHUP cancels the run on the host; a run left by `--max` goes on.
Never poll `brd-host runs`, marker files, `follow` loops, or background wait output.

Key flags (full details in `references/spec.md`):
- **Working tree**: ships HEAD plus non-ignored tracked/untracked changes as one commit (local index/refs untouched).
  `--head` ships committed HEAD only and refuses dirty trees (`local_changes`). `--commit <rev>` peels `<rev>^{commit}`
  and ships that commit directly without scanning the working tree (works even with a dirty tree; incompatible with
  `--head`, `--apply`, `--no-repo`, `--expect-commit`).
- **`--max <dur>`**: waits at most `<dur>` (quiet state-change lines, full output to run log, summary at end); past it
  exits 124 without cancelling. Ctrl+C still cancels.
- **`--max-queue <dur>`**: refuses immediately with `long_queue` (75) if estimated start exceeds `<dur>` (skips slow
  members in a set).
- **`--fetch <dir>`** (repeatable): copies new entries of `<dir>` back into the checkout (`--fetch notes.local` writes
  through the lease's notes symlink). **`--apply`**: brings tracked-file edits back as a working-tree patch (on conflict
  refuses `apply_failed` and keeps `<run>.patch`).
- **`--artifacts <dir|manifest>`**: sends local files, of any size and count, that the host does not have yet; the command
  finds them under `$BD_HOST_ARTIFACTS`. Name the directory itself (`--artifacts out/IDEA`: its content is at the root,
  with links and executable bits): never pack, split or `scp` it, as an archive hides from the host the files that it
  has. A manifest is a JSON array of `{"path": "<path in the set>", "file": "<file or directory>"}`. Scripts and data go
  to a host of any OS. No file goes while a measurement holds the host, and the call must stay to send them: a `--max`
  that ends first ends the run (`slot_timeout`, 75); run it again in the background without `--max`.
  Pair `brd-host snapshot` with `--expect-commit <commit>` so a changed tree refuses `tree_changed` (75).
- **`--nice <0-19>`**: defaults to 10 (0 for heavy runs and `bt --host`). **`--repo <path>`**: overrides default
  same-name repo on the host. **`--run-id <id>`**: caller-chosen run id (`is_run_id`, single host only) for idempotent
  starts; a duplicate returns `run_exists` (75) with `run` in `RunReport` without touching local files.
  **`--report-fd <n>`**: writes one JSON report (`brd-host schema`) to fd `n`.
- **Environment**: runs with the host user's login environment, 65536 open files, `BD_HOST_RUN`, `BD_HOST_AFFINITY`,
  (`BD_HOST_COMMIT`, `BD_HOST_SLOT` in repo mode), and `BD_HOST_ARTIFACTS`. Use `zsh -c` for shell lines — **never**
  `bash -lc` or `sh -lc` on macOS (`/etc/profile` puts Apple's old `/usr/bin/git` ahead of Homebrew).

### Running without a repository (`--no-repo`)

Use `--no-repo` for tasks that do not need a git checkout or host slot — downloading artifacts on a fast-network host,
running commands inside a Windows VM (`winvm`), or host diagnostics:

```sh
brd-host run app30 --no-repo -- uname -a
brd-host run app30 --no-repo --cwd ~/work --fetch out -- zsh -c 'mkdir -p out && ... > out/result.txt'
```

- Works from any local directory, even outside a git repository. Defaults to `~` on the host when `--cwd` is omitted;
  `--cwd` must be an absolute or `~/...` existing directory on the host.
- Keeps mTLS, login environment, streaming, `--max`/`wait`/`follow`/`cancel`/`withdraw`, `--heavy`/`--exclusive`,
  `--artifacts`, and `--fetch` (records stored in `~/.config/brd-host/client-runs/`, so `wait`/`follow`/`fetch`/`cancel`
  find the run by id from any directory).
- **Restrictions**: must name a concrete host alias, never a set (exit 2, `usage`); incompatible with `--head`,
  `--commit`, `--apply`, `--repo`, `--no-pin`, `--expect-commit`; `--cwd` requires `--no-repo`.
- Calling `brd-host run <alias> -- <cmd>` outside a git repository without `--no-repo` refuses with a hint instead of
  silently switching. On an older agent without `no_repo`, it refuses with `predates` (75).

- A worker of an orchestrator, hours long, that must hold back no check: `--no-repo --background <weight> --key <ticket>`.
  One run per key (`key_busy`, 75, names the live one), no limit of time, the cores that no other run asks for, and
  every process it started ends with it. `busy` (75): the host is short of memory or disk; start it later.

### Heavy runs, host sets, and exclusive runs

- **Heavy runs** (`--heavy`, or matching `heavy` in `[host]` of `.branchdeck.toml`): share host cores across all
  repositories based on measured core usage of recent runs. The queue rotates between groups (`--group` /
  `BRD_HOST_GROUP`, defaulting to lease session or checkout), respects `--priority high|low` (`prioritize`), and lets
  short runs (≤ 2m, e.g. lint) pass long runs up to 4 times. Never cancel a waiting run because its queue position grew
  or a short run passed it.
- **One heavy run = one check**: run `cargo nextest run --workspace`, `pnpm lint:backend`, `pnpm e2e`, and each side of
  an A/B comparison as separate runs, never bundled in one `zsh -c 'a && b'`.
- **Superseding & withdraw**: a new heavy run of the same checkout and command replaces a waiting one (`superseded`,
  exit 75 — never rerun it). If a waiting run's head turns stale, withdraw it immediately with
  `brd-host withdraw <host> <run> --reason '<why>'` (`withdrawn`, exit 75).
- **Queue expiry & light limit**: a waiting heavy run keeps its place while followed/waited on and expires with
  `abandoned` (75) only after 2h with no client (`heavy_timeout` on older agents) — never rerun a heavy check locally
  after `abandoned`, `heavy_timeout`, `long_queue`, or `busy`. Light (non-heavy) runs start immediately and time out at
  2h (`light_timeout`, 255); pass `--heavy` if a command needs longer.
- **Host sets** (e.g. `any`): `run`, `wait`, `follow`, `cancel`, `fetch`, and `forget` accept a set name. `run` probes
  members and picks the fastest finish; `idle_only` members refuse with `busy` when loaded and the client moves to the
  next member automatically. Never send a heavy run directly to `local` — use the set (`any`).
- **Exclusive runs (`--exclusive`)**: for benchmarks/A/B measurements only, never ordinary checks, and never to a set.
  Drains the host until quiet and blocks other runs while it holds the turn.
- **`bt --host <host> <args>`**: runs IntelliJ monorepo tests the same way and fetches `out/bt-runs`.

Full admission math, wait-line formats, and `--measure-as` rules: `references/spec.md` and `references/design.md`.

### Output, phases, and inspection

`stdout` is strictly the command's stdout, byte for byte; `stderr` carries `brd-host:` lines (`run <id> of <commit> on
<host>`, `running in <slot> …`, and `phases: …` at the end — read `phases:` before guessing where time went; phase
glossary in `references/spec.md`).

- `brd-host runs [<host>]` (alias `status`), `disk [<host>]`, `stats [<host>] [--days <n>] [--json]` query all hosts in
  parallel when `<host>` is omitted.
- `brd-host slots <host>` shows the lend table and pins.
- `brd-host here [--measure-as <class>] [--group <group>] [--priority …] [--max-wait <dur>] -- <cmd>`: runs a heavy
  command in the current local checkout while waiting for the `local` host's heavy turn (stop with SIGINT/SIGTERM, never
  SIGKILL).

## Wait, follow, cancel, and fetch

Runs live on the host, not on the connection (lost links reconnect automatically up to 10m).

- **`brd-host wait [<host>] <run> [--max <dur>] [--report-fd <n>]`**: prints only state changes; at the end fetches files, applies
  patches, forgets the run on the host, saves the full log (`.log` path printed with line count + last 30 lines), and
  exits with the command's code. Past `--max` (9m default, up to 24h) exits 124 (`still_running`) without cancelling.
  Ctrl+C/SIGTERM/SIGHUP leaves `wait` (130) without cancelling. With `--report-fd <n>`, writes one `RunReport` JSON line
  (`brd-host schema`) to fd `n` on every exit path, matching `run --report-fd`.
- **`brd-host follow [<host>] <run>`**: streams output from line 1 (safe to stop with Ctrl+C/SIGTERM — run continues).
- **`brd-host cancel [<host>] <run>`**: interrupts a running command on the host and ends the processes it detached,
  also of a run that has ended. A detached process (`nohup`, `setsid`) belongs to the run by `BD_HOST_RUN` in its
  environment: a run ends without waiting for it and names it in its log. Ctrl+C in `brd-host run` cancels and
  follows to exit; a second Ctrl+C detaches (130).
- **`brd-host withdraw [<host>] <run> [--reason <why>]`**: removes a waiting heavy run from the queue (`withdrawn`, 75).
- **`brd-host prioritize [<host>] <run> high|normal|low`**: changes priority of a waiting heavy run.
- **`brd-host cancel-unfinished [--max <dur>] [--json]`**: cancels unfinished runs of this checkout in parallel (also
  run automatically by `brd lease return` — wait for needed runs before returning a lease).
- **`brd-host fetch [<host>] <run> [--fetch <dir>]...`** & **`brd-host forget [<host>] <run>`**: retries a failed
  fetch (`fetch_failed`) or cleans up ended run files on the host.
- **Run id alone**: `wait`, `follow`, `cancel`, `withdraw`, `fetch`, and `forget` accept just `<run>` from any
  directory — including for `--no-repo` runs (`~/.config/brd-host/runs/<run>.json`).

## Exit codes and refusals

| Exit | Meaning | Action |
|---|---|---|
| Command's code | The command ran to completion. | Read output/log as for a local run. |
| `75` (general) | Host did not run the command (`unreachable`, `behind`, `slot_timeout`, `no_slots`, `predates`, `platform`, `git_failed`, `old_git`). | Run locally if appropriate, or report host issue to the user. |
| `75` (queue) | `abandoned`, `heavy_timeout`, `long_queue`, `busy` (all members), `superseded`, `withdrawn`. | **Never** rerun a heavy check locally. For `superseded`/`withdrawn`, do not rerun; for the others, retry on a host/set later. |
| `124` | `still_running`: `--max` elapsed; run continues. | `brd-host wait <host> <run> --max 4h` (background) or `wait` again. |
| `130` | Interrupted (Ctrl+C before start, second Ctrl+C, or stopped `wait`/`follow`). | Run continues after second Ctrl+C or stopped `wait`/`follow`. |
| `255` | `light_timeout` (2h light limit — use `--heavy`), `unknown_run` (never rerun locally — tell user), or post-start failure (`fetch_failed`, `apply_failed`, etc.). | Inspect message; use `follow` or `fetch` as named. |
| `2` | `usage` (invalid flags/args, e.g. `--no-repo` on a set, or outside git without `--no-repo`). | Fix the command line. |

Act on the refusal code (`brd-host schema`), never on message wording. Full refusal catalog, `[host]` of
`.branchdeck.toml`, macOS Local Network privacy relay, and file layout: `references/spec.md`.

## Slots, commits, and upgrade

- **Warm slots**: each repo run borrows a warm slot automatically and returns it on exit (ignored build caches stay warm
  for 6h). In repos with `pin = true` in `[host]`, a lease pins one warm slot (a second run of that lease waits for it;
  pass `--no-pin` for another cold slot).
- **Move commits, not trees**: never `rsync`, `scp`, or `git push` a working tree to a host. On `behind`, only the user
  advances the host repo.
- **Host cleanliness**: a host runs `brd-host serve` only — never install `brd` or the Branch Deck app there, and never
  run `brd lease` inside a remote run. The agent reclaims disk space automatically; `brd-host trim <host>` requires user
  agreement.
- **Upgrades**: `brd-host upgrade <host> [--binary <path>] [--force]` deploys over mTLS without ssh — **only after the
  user agrees** (a cross-platform host like Linux from macOS needs `--binary <linux-bin>`). A build-mismatch line is a
  hint, not an error. Watch for the macOS external-volume Full Disk Access warning after an upgrade.

See `references/spec.md` for `[host]` of `.branchdeck.toml`, refusal codes, and file paths; `references/design.md` for
slot/queue/upgrade internals.
