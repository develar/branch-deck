# Runs on Another Mac (`brd-host`)

**Updated:** 2026-12-10  
**Tags:** [brd-host, host, remote-run, setup]

`brd-host` runs a command of your checkout on another Mac of yours, the **host**: a long test suite, flake trials with
many runs, a measurement that needs a quiet machine. It sends the working tree as it is, committed or not, runs the
command there in a warm copy of the repository, streams the output back and exits with the exit code of the command.
Your index, files and branches stay as they are.

This guide sets up a host and walks through the first runs. The exact contract of every command is in the
[brd-host spec](../../openspec/specs/cli/host/spec.md), the why in [Host Runs](../design/host-runs.md).

## How it works

```text
 This Mac                                          The host
+------------------------------------+          +------------------------------------------+
| brd-host run studio -- <command>    |          | launchd: com.jetbrains.brd-host           |
|   |                                |          |   |                                      |
|   | 1. the working tree as one     |  TLS 1.3 |   v                                      |
|   |    commit (nothing changes     |  port    | brd-host serve ---- keeper, every minute: |
|   |    in your checkout)           |  7742    |   |                fills the slots,      |
|   | 2. a thin pack of the commits  | -------> |   |                upgrades git, frees   |
|   |    the host lacks              |          |   |                the disk)             |
|   |                                |          |   v                                      |
|   |                                |          | brd-host supervise, one per run           |
|   | 3. the output, line by line    | <------- |   |                                      |
|   | 4. the exit code               |          |   v                                      |
|   | 5. --fetch dirs, [host]        |          | slot 1 | slot 2 | slot 3 | slot 4        |
|   |    outputs, --apply patch      |          | (warm worktrees of the repository)       |
+------------------------------------+          +------------------------------------------+
```

- **One binary, both ends.** `brd-host` is the client on this Mac and the agent on the host. The app carries it: the
  bundle on macOS, and the deb and rpm packages on Linux as `/usr/bin/brd-host`. The host needs neither the app nor
  `brd`: the agent keeps its disk too.
- **No ssh for a run.** Each end pins the certificate of the other end. ssh is needed once, for the setup, unless the
  network blocks the port of the agent ([A network that resets TLS](#a-network-that-resets-tls)).
- **Commits, not files.** Only the commits that the host does not have travel. A second run of the same tree sends
  nothing.
- **The run lives on the host.** A lost link connects again and the output goes on from where it stopped. The host
  stays awake while a run goes on.

## What you need

On this Mac:

- Branch Deck for macOS, and its agent CLI: Help → Install Agent CLI…, or `brd install`. It links
  `~/.local/bin/brd-host` to the binary in the app bundle. The Windows app and the AppImage have no brd-host.
- An ssh alias of the host that logs in without a prompt, with a key in the ssh agent. Only the setup uses it.

On the host, a Mac (for a Linux host see [A Linux host](#a-linux-host)):

- Remote Login on, for the setup: System Settings → General → Sharing → Remote Login.
- [Homebrew](https://brew.sh). The agent keeps the git of Homebrew at the version that Branch Deck needs.
- A clone of each repository that you run there, under the same directory name as here, side by side, for example
  `~/projects/branch-deck`. A run goes to the clone of the same name beside the main repository of the setup
  (`--repo`).
- The tools of your commands (cargo, pnpm, a JDK) on the login `PATH` of your user. A run gets the login environment.
- You logged in. The agent is a LaunchAgent of your user: it starts at your login and runs while you are logged in.

### The ssh alias

The alias is a `Host` entry of `~/.ssh/config` on this Mac. The name of the entry becomes the name of the host for
brd-host (`brd-host run studio`):

```text
Host studio
  HostName studio.local            # the Bonjour name of the host: System Settings → General → Sharing
  User alex                        # your user on the host
  IdentityFile ~/.ssh/id_ed25519
  AddKeysToAgent yes               # the key goes to the ssh agent at the first use
  UseKeychain yes                  # macOS: the passphrase stays in the keychain
```

Put the key on the host once with `ssh-copy-id studio`, then check that the alias logs in without a prompt:

```sh
ssh -o BatchMode=yes studio true && echo ok
```

A run does not go through ssh, unless you choose it ([A network that resets TLS](#a-network-that-resets-tls)):
`setup` reads `HostName` (`ssh -G studio`) and keeps it and its addresses in the host file, and each run connects to
them directly on port 7742. So `HostName` must be a name or an address that this Mac reaches on its own: a `ProxyJump`
or a `ProxyCommand` serves the setup only. When the address of the host changes, the next run resolves `HostName`
again.

### A network that resets TLS

Some networks reset a TLS connection to port 7742 while ssh to the same host works. Then no address answers, and
`hello` says `unreachable`. Let the link go through ssh instead:

```sh
brd-host setup studio --via ssh
```

- Each connection runs `ssh -W 127.0.0.1:7742 studio`, so the alias with its `ProxyJump` or `ProxyCommand` serves
  every run too. TLS and the pinned certificates stay end to end: ssh carries only the encrypted bytes.
- The host must allow TCP forwarding (`AllowTcpForwarding` of its sshd, on by default).
- Each connection logs in again, and a run opens several, so a run starts a little slower than over TCP.
- A later `brd-host setup studio` keeps the way of the host file. `--via tcp` goes back to TCP.
- You need no `ssh -L` tunnel: remove the one you kept.

## Set up a host

### Updating an existing host

After updating Branch Deck, run `brd-host setup <alias> --repo <path>` once again on each host and pair it again. The new
agent uses `~/.config/brd-host/agent/`, `~/.cache/brd-host/` and the LaunchAgent `com.jetbrains.brd-host`; the old
identity and cache are not migrated. Setup unloads and removes `com.jetbrains.bd-host` only when its plist matches the
form written by the previous `bd-host setup`; other LaunchAgents are left untouched.

Run this on this Mac. `studio` is the ssh alias, and `--repo` is a repository that the host has:

```sh
brd-host setup studio --repo ~/projects/branch-deck
brd-host hello studio
```

What `setup` does:

```text
  This Mac                                   The host
  brd-host setup studio                       (ssh, this one time)
        |                                          |
        |--- ssh: shasum ~/.local/bin/brd-host ---->|
        |<-- the build there ----------------------|
        |                                          |
        |--- ssh: copy the binary ---------------->|  ~/.local/bin/brd-host
        |    (only when the build differs)         |
        |                                          |
        |--- ssh: brd-host setup --agent ---------->|  ~/.config/brd-host/agent/identity.*  (once)
        |         --client <this Mac>              |  ~/.config/brd-host/agent/clients     (+1 line)
        |                                          |  the LaunchAgent com.jetbrains.brd-host
        |                                          |  launchctl bootstrap gui/<uid>
        |                                          |      `-> brd-host serve, port 7742
        |<-- {"fingerprint", "port"} --------------|
        |                                          |
  ~/.config/brd-host/hosts/studio.json              |
  (the fingerprint, the addresses, --repo)         |
        |                                          |
        |=== hello over TLS, no ssh ==============>|
        |<== the version and the build ============|
```

`brd-host hello studio` prints the version and the build of both ends. `same_build: false` is fine: the run goes on
and says once to run `brd-host upgrade studio`.

Setup again whenever you like: it keeps the identity of the host and adds this Mac to its list. Another Mac of yours
becomes a client the same way, from that Mac.

### This Mac as its own host

This Mac can be a host of its own, so its runs build in warm slots that the keeper fills and keeps, not in the
checkout of the session. No ssh and no Remote Login are needed:

```sh
brd-host setup --local --repo ~/projects/branch-deck
brd-host hello local
brd-host run local -- cargo nextest run -p git-ops
```

- The alias is `local`, unless you name another one: `brd-host setup --local laptop`.
- The agent listens on `127.0.0.1` only, so no other machine reaches it, and macOS asks for no Local Network permission.
- No pack travels: the repository of the host is your repository.
- The agent runs a copy of the binary, `~/.local/share/brd-host/agent/brd-host`, as launchd never runs a file of the
  app bundle. `~/.local/bin/brd-host` stays the link of `brd install`, so the client follows the app. After an update
  of the app, `brd-host hello local` names `brd-host upgrade local`, which updates the agent.
- The keeper works here as on any host: it keeps `branchdeck.hostSlots` warm slots per repository (4 by default), frees
  the disk below `branchdeck.leaseMinFree`, and upgrades the git of Homebrew when Branch Deck raises its floor.
- Below one and a half of `branchdeck.leaseMinFree` the keeper prunes the build output of your sessions' worktrees
  ahead of the minimum: the trash that earlier deletes left, the stale units of each leased worktree by its cargo
  rules, then the build output of free worktrees, except the one the next `brd lease get` takes. So a get rarely meets the minimum while agents build.
  Without the agent, only a get below the minimum frees space.

### A Linux host

A Linux machine with systemd can be a host too. On the host, install Branch Deck with its `install.sh`: the deb or the
rpm package puts `brd-host` at `/usr/bin/brd-host`. Then, on this Mac:

```sh
brd-host setup linux-box --repo ~/projects/branch-deck
brd-host hello linux-box
```

- This Mac has a binary of macOS, so the setup copies the `brd-host` of the package of the host to
  `~/.local/bin/brd-host` there. Without the package the setup stops and names `install.sh`. `--binary` sends a binary
  of your choice.
- The agent is the user unit `brd-host.service` of systemd, in `~/.config/systemd/user/`: `systemctl --user status
  brd-host` shows it, and its log is `~/.local/state/brd-host/brd-host.log`.
- The setup turns on the linger of your user, so the agent runs after your last logout. When it cannot, it says
  `brd-host: warning: …`: run `sudo loginctl enable-linger <user>` on the host once.
- After an update of the package on the host, `brd-host upgrade linux-box` installs the `brd-host` of the package, with
  the same checks and rollback as on a Mac.
- The keeper upgrades git only through Homebrew, so keep the git of the host at the version that Branch Deck needs.
- On a Linux without systemd, such as a container, the agent runs only by hand: `~/.local/bin/brd-host serve`.

### A set of hosts

A set lets a run go to the host where it ends first, such as this Mac while the Studio has a long queue. Make this Mac
a host first, give its runs fewer cores than it has, and run each command that it may take there once, so it has a
measure of it:

```sh
brd-host setup --local --repo ~/projects/branch-deck
git config --global branchdeck.hostCores 8     # the cores that the heavy runs of this Mac share
git config --global branchdeck.hostJobs 6      # CARGO_BUILD_JOBS, NEXTEST_TEST_THREADS and BRD_HOST_JOBS of each command
brd-host run local --heavy -- pnpm lint:backend # once per command that this Mac may take, for its measure
brd-host set any studio local --idle-only local
brd-host run any --max 9m -- pnpm lint:backend
```

- Each member answers what the run would meet there within 3 s, and one line says the choice: `brd-host: studio:
  starts in ~12 min, runs ~4 min; local: starts now, runs ~6 min, only at once; chose local`.
- The first member takes any run. A heavy run goes to another member only when that member ran the command before, so
  a new command stays on the first one.
- `--idle-only` marks a member that takes a run only at once: when it has no room, it answers `busy`, nothing runs
  there, and the run goes to the next member. Two clients never meet on it.
- `wait`, `cancel`, `follow`, `fetch` and `forget` take the name of the set too, and go to the member that took the run.
- `hostJobs` stays below `hostCores`: a command that uses every core counts as one of the whole host and waits for a
  quiet one.
- The run that measures a command waits for the whole host, as no measure says what it needs, and after 15 min in the
  queue it starts whatever the load. It holds the whole host for its first 10 min, then what it used in the last 5 min,
  so the queue starts beside its quiet phases; every heavy run counts so after its first 10 min, and before them the level
  of the heavy phases of its last runs, not their mean. Measure this Mac while it is quiet: a run beside more load than
  `hostCores` leaves room for adds no measure, and its log says why. Run to this Mac through the set only, where it
  starts at once or answers `busy`. On a short disk, `git config --global branchdeck.hostSlots 2` keeps fewer warm slots.
- A set takes no `--exclusive`: a measurement names the host it measures.
- `brd-host set any` prints the set, and `brd-host set any studio` writes it again with one member.

## Tell the host what a repository needs

A repository asks the host for more in the `[host]` table of `.branchdeck.toml` in its root. The host reads it from
the commit of the run, so it changes with the branch. The table of Branch Deck itself, a little shortened:

```toml
[host]
# What a run makes and brings back into the same paths here
outputs = ["tests/results", "playwright-report", "target/nextest/ci/junit.xml"]

[host.env]
# one port per slot, so two runs never meet
E2E_PORT = { port = 3100 }

[[host.prepare]]
name = "pnpm install"
run = ["pnpm", "install", "--frozen-lockfile"]
inputs = ["package.json", "pnpm-lock.yaml"]
creates = ["node_modules"]
```

A prepare step runs only when its `inputs` changed since its last success in that slot, or a path of `creates` is
missing. `[host]` installs no tool: the host has its own. Every key is in the spec, "The environment of a run and
`[host]`".

### Heavy runs

Two runs that use every core at once, such as two full test suites, both run several times slower, and their tests
fail on timeouts. So the heavy runs of a host share its cores, whatever their repository: a heavy run starts while
what its command used in its last runs fits beside the others. A command without a measure yet takes the measure of
its program (`cargo nextest`, `scripts/bench gate`, the command of a `zsh -c` script), else half of the host until its
first run is measured. A run
that has waited 15 min starts on a free turn even while the other runs keep the host busy. The measures of a command
count for its runs that write their outputs to another directory that they fetch (`--fetch`). The other runs go as
before. `heavy` of `[host]` names the heavy commands of a repository, `*` matching any characters:

```toml
[host]
heavy = ["cargo nextest run*--workspace*", "pnpm e2e*"]
```

`brd-host run --heavy` makes a heavy run of a command that no pattern names. A heavy run waits before it takes a slot,
and says so at once and once a minute:

```text
brd-host: a heavy run by `pnpm e2e*` of [host]: on studio it waits until the cores that its command used before are free beside the other heavy runs, or the whole host without a measure
brd-host: run 01M63T… waits 0 s for the heavy turn of the host, 9.5 of its 20 cores, 120 min left: run 01M63R… of idea-1 holds the whole host for 4 min (./community/tools/bt.cmd --lane fast, measured 20.0), no run ahead; a wait, not a hang: …
```

A command whose text changes every run, such as a script with the commits of the run in it, takes the measure of its
program, so it needs no flag. When one program does works of other weights, name each with `--measure-as`, and its
runs share the measure of the class:

```sh
brd-host run studio --measure-as accio-typing-gate -- bash -c "$(cat gate.sh)" gate "$BASE" "$TIP"
```

One class is one kind of work of about one weight; a new kind of work gets a class of its own.

The heavy queue takes turns between groups, first come first inside each. A run in a lease of Branch Deck is of the
group of the session that holds the lease (`session-<12 hex>`), so all the agents of one session, each in a lease of
its own, are one group with nothing to set, and the heavy runs of other sessions wait behind the first waiting run of
that group, not behind all of them. Outside a lease a run is of the group of its checkout. A run of the group gives way
to at most 8 runs of other groups this way, and to 4 short runs: a run of a big backlog can wait longer than first come
first, up to its 2 h. `--group` or `BRD_HOST_GROUP` names another grouping, never one per agent or per run, as each
group takes its own turns:

```sh
export BRD_HOST_GROUP=typing-session    # or brd-host run studio --group typing-session -- …
```

Inside a group, `--priority high` puts a gate that unblocks the others ahead of the runs of its group that wait, and
`--priority low` behind them; `brd-host prioritize studio <run> high` changes it for a run that waits. `high` never
moves a run ahead of a turn of another group. `low` also gives way to other groups: a run of another group that joins
goes ahead of the low runs that wait directly before its place, at most 8 times for each low run, so set `low` only to
let others go first, never just to order your own runs. A gate of the same checkout on another commit with the same measures (the
same `--measure-as`, else the same command) replaces the gate that waits, so a re-gate after an amend needs no cancel.
The moment a review makes the head of a waiting gate stale, before the fix has a new head, withdraw the gate from the
checkout that started it: `brd-host withdraw studio <run> --reason 'its head is stale'`. It leaves the queue and ends
with `withdrawn`, nothing of it ran; a gate that took the turn already is never withdrawn (`not_withdrawable`) and
runs to its end.

`brd-host runs studio` and the line of a wait name the group (`run 01M63T… in the group typing-session waits …`), and
`brd-host stats studio` sums the waits and the work by group. The queue needs no lock of the orchestrator around its
runs: they start side by side while their cores fit.

`brd-host runs studio` shows who holds the heavy turn and who waits, each with its time. Both ends of a run refuse a
key of `[host]` that their build does not know, so add `heavy` only once this Mac and the host run a Branch Deck that
knows it: `brd install` here, `brd-host upgrade studio` there.

## Run a command

```sh
brd-host run studio -- cargo nextest run --workspace
brd-host run studio --fetch out/test-results -- zsh -c 'make test > out/test-results/log.txt'
brd-host run studio --apply -- cargo fmt
brd-host run studio --head -- pnpm e2e
```

- `--fetch <dir>` copies the new files of `<dir>` of the slot back here. Repeatable.
- `--apply` brings back what the command changed in tracked files (`cargo fmt`, new snapshots) and applies it to your
  working tree, not to the index.
- `--head` sends the committed HEAD only, and refuses a checkout with local changes.
- A shell line goes through `zsh -c`. Never use `bash -lc` on macOS: its profile puts the old git of Apple first.

stdout holds only the stdout of the command, byte for byte. An agent of an older build does not keep every byte: it cuts
a line longer than 64 KiB, drops a carriage return and ends a last line. `brd-host upgrade <alias>` replaces it. The
stderr holds the stderr of the command and the lines of brd-host, each on a line of its own:

```text
brd-host: run 01M63T… of 5a47e402 on studio          <- keep the run id
brd-host: running in …/branch-deck (slot 2): load 3.1 on 20 cores, nice 10, 65536 open files, …
… the output of the command …
brd-host: phases: pack 0.1s, slot 0.0s, checkout 0.3s, command 3m58s, fetch 0.2s, total 4m00s
```

The `phases` line says where the time went: a long `pack` means the host is far behind, a long `heavy` that other
heavy runs went first, a long `slot` that every slot was busy, a long `prepare` that a prepare step ran.

| Exit | Meaning | What to do |
|---|---|---|
| the code of the command | The command ran to its end. | Read the output as for a local run. |
| 75 | The host did not run the command: asleep, behind, all slots busy for an hour. | Run it here. |
| 75 with `abandoned` | No client followed or waited for the heavy run for 2 hours while it waited for its turn: nothing ran. | Run it again only if you still want it, not here; keep a `brd-host wait` going for a run you want. |
| 75 with `heavy_timeout` | An agent before `abandoned`: other heavy runs held the heavy turn for 2 hours. | Not here: under the load of this Mac its tests fail on timeouts. `brd-host runs studio`, then run it again later. |
| 255 with `light_timeout` | The command of a run that is not heavy ran for 2 hours: the host interrupted it and gave its slot back. | Run a longer command as a heavy run: `brd-host run --heavy`, or a `heavy` pattern of `[host]`. |
| 75 with `superseded` | A later heavy run of the same checkout and command, or of another commit with the same measures, took its place while it waited: nothing ran. | Never again: `brd-host follow studio <later run>`, which the message names. |
| 124 | `brd-host wait` passed its `--max`, and the run goes on (`still_running`). | `brd-host wait studio <run>` again. |
| 130 | Ctrl+C before the command started, or a second Ctrl+C. | Before the start nothing ran. After a second Ctrl+C the run goes on: `brd-host follow` shows its end. |
| 255 | The link broke after the start, or a fetch failed. | The run goes on: `brd-host follow studio <run>`. |

The first Ctrl+C cancels the run on the host and shows the output to its end. `brd-host follow`, `wait`, `cancel`,
`fetch` and `forget` take the run id, with or without the host: `brd-host wait <run>` finds the host and the checkout
of a run of this Mac from any directory. `brd-host status` is `brd-host runs`, which without a host lists every host.
The host keeps an ended run for 24 h.

A return of a lease of Branch Deck cancels each run of the lease that has no end, on its host, before it frees the
slot: no client follows the run after the return. `brd lease return` names these runs in `cancelled_runs`, and a run of
a host that did not answer within a few seconds in `uncancelled_runs`. `brd-host cancel-unfinished` does the same in
any checkout.

`brd-host run studio --max 9m -- <command>` starts a run and waits for it in the same way, its output into the log
instead of the terminal. `brd-host wait studio <run> [--max 9m]`, in the checkout of the run, waits for its end in one call of at most `--max`
(9 min by default): it says only each change of the state of the run, then copies its files as `run` does, puts its
output into `<git dir>/branch-deck/host/runs/<run>.log` (in a lease of Branch Deck `notes.local/brd-host/<run>.log`,
in the pool directory), and ends with a summary and the last 30 lines of the output.
Past `--max` it exits 124 and the run goes on; the next `wait` goes on waiting. A `wait` after the end answers again
from what the first one wrote. A coding agent whose harness runs a command in the background and wakes it at its exit
starts one `brd-host wait studio <run> --max 4h` there instead of a wait of 9 min after another. For Pi the extension of
`brd-host skill install` does it.

### Send files with a run

`--artifacts <directory>` sends the content of a directory of this machine, such as a build of an app, and the command
finds it under `$BD_HOST_ARTIFACTS`, with its links and executable bits:

```sh
brd-host run studio --no-repo --artifacts out/ide -- sh -c '"$BD_HOST_ARTIFACTS/IDEA.app/Contents/MacOS/idea" --version'
```

There is no limit of size or count, and no archive to make: the host keeps each file by its content, so the next run
sends only the files that changed, and two builds that share most files send them once. A manifest, a JSON array of
`{"path": "<path in the set>", "file": "<file or directory>"}`, names files from several places instead. The files go when
the run ends; the host keeps their contents for the next runs ([The files](#the-files)). Scripts and data go to a host of
any system. While a measurement (`--exclusive`) holds the host, no file goes: the run waits for its end, and the call must
stay to send the files, so start such a call in the background without `--max`. A set whose programs run only on the system of this machine refuses with `platform`. A host whose brd-host is
older takes no links and at most 4096 files of 2 GiB each: `brd-host upgrade <host>` lifts that.

## The slots

The host keeps four warm worktrees of each repository (`git config branchdeck.hostSlots` on the host). Each run
borrows one for its own time only, so there is nothing to keep or give back:

```text
 idle: the ignored files stay as the cache (target/, node_modules/) <--------+
   |                                                                         |
   | a run comes and takes 1. the slot this checkout used last               |
   |                       2. else the one idle the longest                  |
   |                       3. else it waits in a queue, at most 1 h          |
   v                                                                         |
 lent to that run only                                                       |
   |                                                                         |
   v                                                                         |
 checkout of the commit, by the diff                                         |
   |                                                                         |
   v                                                                         |
 [[host.prepare]] steps, when their inputs changed                           |
   |                                                                         |
   v                                                                         |
 the command                                                                 |
   |                                                                         |
   v                                                                         |
 give-back: stop the processes of the run, drop its changes -----------------+
```

- `brd-host slots studio` shows each slot, its state, its run and the queue.
- `brd-host runs studio` lists the runs that the host keeps, with the time of each step, and the heavy turn.
- `brd-host slots --local -C <repo> --shrink <n>` on the host gives the free slots past `n` back and keeps `n` as the
  limit: a fill then adds no slot past `n`, the pins included. A slot lent to a run is no slot to give back: it stays
  in the table, and the lends still take it, until a shrink finds it free. `brd-host slots` says `the host keeps at most
  <n> slots`, with the age of the shrink; a shrink to a larger `n` raises it.

## The disk of the host

Set the minimum free space of the host once, on the host, as on this Mac:

```sh
git config --global branchdeck.leaseMinFree 200G
```

Below one and a half of it the keeper prunes ahead: the trash that earlier deletes left, the stale build output of the
leased worktrees by their cargo rules, then the build output of the free worktrees, except the one the next get takes. Below it the keeper frees space
by itself, once a minute: the trash of gone runs, the free worktrees past
`branchdeck.leaseMaxSlots` (10 by default) with their Bazel output bases, then the build output of free worktrees and
free worktrees below the limit, the ones returned longest ago first, as a `brd lease get` does on this Mac. A host slot
is a lease and stays; after a run, its own clean rules free it. Without a minimum the keeper deletes nothing.

```sh
brd-host disk studio            # what the pools of the host hold, and what a trim deletes next
brd-host trim studio --plan     # what a trim would delete now
brd-host trim studio --max 6    # delete the free worktrees past 6 in every pool now
```

### The temporary files of the runs in memory

A test of git writes and removes thousands of small files in `TMPDIR`; on a RAM disk the whole test suite of Branch
Deck took 10 % less on the Studio. Give the runs of a Mac host one, on the host:

```sh
git config --global branchdeck.hostRamDisk 4G
```

The first run that finds no disk makes it, an APFS volume in memory at `~/.cache/brd-host/ram-tmp/` that Spotlight does
not index. Each run gets a `TMPDIR` of its own there, `ram-tmp/<run>`, which goes at its end, so the disk holds only the
files of the runs that go on: a run of the Branch Deck suite left 12–23 MB. Its memory is taken as the runs write, up to
the size. `[host.env]` of a repository that sets `TMPDIR` still decides. The line of a run says where its `TMPDIR` is,
or why it kept its own: a disk that cannot be made, less than 512 MiB free, a host but macOS. A new size applies to a
disk made after it, after a restart of the host or `hdiutil detach $(cat ~/.cache/brd-host/ram-tmp.device)` while no
run goes on.

## How the host spends its time

```sh
brd-host stats studio --days 1  # the runs of the last day: the waits against the work, the heavy queue, the commands
```

The host keeps a line of each run that ended for 90 days, and sums them for this command: how long the runs waited
for the heavy turn and why (behind other heavy runs, or for a quiet host), how they ended, the cores they used, the 30
commands that waited longest, and the bytes of the packs, the output and the fetched files. Without a host it asks
every host.

## Upgrade the host

```sh
brd-host upgrade studio
```

It sends the `brd-host` of this Mac to the host over the link, without ssh; a Linux host takes the `brd-host` of its
package instead ([A Linux host](#a-linux-host)). The host keeps the previous binary as
`~/.local/bin/brd-host.previous`, and when the new one does not start listening, it brings the previous one back and
the command says `rolled_back`. Runs in flight go on. `--force` sends the same build again, or an older one.

Keep the pools of the host on its home volume. macOS keeps Full Disk Access only for one build of the agent, so after
an upgrade the runs in slots on another volume (below `/Volumes/`) hang in their checkout until you give
`~/.local/bin/brd-host` Full Disk Access again in System Settings → Privacy & Security on the host. `upgrade` and
`setup` warn of such slots.

`brd-host skill install` writes the agent skill of this build to `~/.claude/skills/brd-host/` and
`~/.agents/skills/brd-host/`, and to `~/.junie/skills/brd-host/` when `~/.junie` exists as a directory, so a coding
agent knows how to use the host. For Pi and `junie-pi` (`~/.pi/agent`, `~/.junie-pi/agent`) it also writes the extension
`extensions/brd-host-wake/`: when a call leaves a run going, the session waits for it in the background and wakes at its
end, or hears of it between two calls of a turn that goes on. `/reload` loads it into an open session, `/host-wake` lists the runs it waits for, `/host-wake off` leaves them.
`upgrade` refreshes every unedited copy of another build.

## When a run is refused

A refusal prints `brd-host: <code>: <message>` and exits 75 before the command, or 255 after its start.
`brd-host schema` lists every code.

| Code | What it means | What to do |
|---|---|---|
| `unreachable` | No address of the host answered, or ssh of a host of `"via": "ssh"` failed. | Wake the host or turn it on. When the message names macOS Local Network privacy, give the app that runs brd-host (the terminal, the IDE) the permission in System Settings → Privacy & Security → Local Network. Through ssh the message says what ssh said: check that `ssh studio true` answers in batch mode. |
| `untrusted` | The host has another identity, or does not know this Mac. | `brd-host setup studio` again. |
| `no_host` | This Mac has no host file and no set of that name. | `brd-host setup studio`, or `brd-host set any studio …` for a set. |
| `behind` | The host has none of the commits near your HEAD. | `git fetch` in the clone of the repository on the host. |
| `schema` | The agent speaks another protocol. | `brd-host upgrade studio`, or setup again. |
| `old_git` | The git of the host is too old and Homebrew cannot upgrade it. | Install or repair Homebrew on the host. |
| `slot_timeout` | Every slot stayed busy for an hour. | `brd-host slots studio`, then try again. |
| `no_slots` | The host keeps no slot for the repository: `branchdeck.hostSlots` is 0 there, or a shrink kept 0. | The command of the message on the host: `git -C <repo> config branchdeck.hostSlots 4`, or `brd-host slots --local -C <repo> --shrink 4`. |
| `abandoned` | No client followed or waited for the heavy run for 2 hours while it waited: nothing ran. | Run it again only if you still want it, not as a plain command here. |
| `heavy_timeout` | An agent before `abandoned`: other heavy runs held the heavy turn for 2 hours. | `brd-host runs studio`, then run it again later or through a set, not as a plain command here. |
| `light_timeout` | The command of a run that is not heavy ran for 2 hours: the host interrupted it and gave its slot back. | A longer command is a heavy run: `--heavy`, or a `heavy` pattern of `[host]`. |
| `busy` | A member of a set that takes runs only at once had no room. | Nothing ran; the run went to the next member. |
| `superseded` | A later heavy run of the same checkout and command, or of another commit with the same measures, replaced it while it waited. | Nothing ran: follow the later run that the message names. |
| `bad_config` | `[host]` of the commit does not parse, or has a key of a later Branch Deck. | Fix the key, or update brd-host on both ends. |
| `local_changes` | `--head` with uncommitted changes. | Commit, or drop `--head`. |

## The files

| Where | File | What |
|---|---|---|
| This Mac | `~/.config/brd-host/identity.crt`, `identity.key` | The identity of this client |
| This Mac | `~/.config/brd-host/hosts/<alias>.json` | The fingerprint, the addresses and the main repository of a host, and `"via": "ssh"` for a host that the link reaches through ssh |
| This Mac | `~/.config/brd-host/sets/<name>.json` | The members of a set of hosts, and which of them take runs only at once |
| This Mac | `<git dir>/branch-deck/host/runs/` | The record of each run, the host that took it (`<run>.host`), the patch of `--apply`, and the output, the end and the lock of a run that a wait or a run finished, for 7 days; in a lease the output and the patch are in `notes.local/brd-host/`, kept as the notes |
| Host | `~/.local/bin/brd-host`, on a local host `~/.local/share/brd-host/agent/brd-host` | The binary that launchd or systemd runs |
| Host | `~/.config/brd-host/agent/` | The identity of the agent and `clients`, one line per allowed Mac |
| Host | `~/Library/LaunchAgents/com.jetbrains.brd-host.plist` | The LaunchAgent, on a Mac |
| Host | `~/Library/Logs/brd-host.log` | The log of the agent, on a Mac |
| Host | `~/.config/systemd/user/brd-host.service` | The user unit of systemd, on Linux |
| Host | `~/.local/state/brd-host/brd-host.log` | The log of the agent, on Linux |
| Host | `~/.cache/brd-host/runs/<run>/` | The events, the exit and the outputs of each run, for 24 h |
| Host | `~/.cache/brd-host/heavy/turn.json` | The heavy turn: the heavy runs that hold cores, the ones that wait, and the live cores of the others |
| Host | `~/.cache/brd-host/heavy/cores.json` | What the last 5 runs of each command used, which a heavy run of it is expected to use |
| Host | `~/.cache/brd-host/ram-tmp/` | The RAM disk of `branchdeck.hostRamDisk`, with the `TMPDIR` of each run that goes on |
| Host | `~/.cache/brd-host/objects/` | The files of `brd-host run --artifacts` by their SHA-256, at most `branchdeck.hostObjectCacheMaxSize` (20 GiB by default; `git config --global branchdeck.hostObjectCacheMaxSize 40G`), the ones used longest ago evicted first; `brd-host trim` deletes the ones that no run uses |

## Remove a host

On the host:

```sh
launchctl bootout gui/$(id -u)/com.jetbrains.brd-host
rm ~/Library/LaunchAgents/com.jetbrains.brd-host.plist ~/.local/bin/brd-host
```

To remove only one Mac, delete its line from `~/.config/brd-host/agent/clients`: the agent reads the list at each
connection. On that Mac, delete `~/.config/brd-host/hosts/<alias>.json`.

On a Linux host:

```sh
systemctl --user disable --now brd-host
rm ~/.config/systemd/user/brd-host.service ~/.local/bin/brd-host
```

A local host has its binary elsewhere, and `~/.local/bin/brd-host` is the client of this Mac, so keep it:

```sh
launchctl bootout gui/$(id -u)/com.jetbrains.brd-host
rm ~/Library/LaunchAgents/com.jetbrains.brd-host.plist ~/.local/share/brd-host/agent/brd-host
rm ~/.config/brd-host/hosts/local.json
```
