---
name: Pi Extension
description: Requirements for the Pi extension of Branch Deck, which brd install writes for Pi and junie-pi - bash with background, or past a long timeout, returns and the end of the command wakes the session, the calls of a session go into the worktree it leased, and git commands that break the other worktrees are blocked there.
style: plain-1
targets:
  - crates/bd-cli/pi/index.ts
  - crates/bd-cli/pi/lease.ts
  - crates/bd-cli/src/install.rs
  - crates/sync-utils/src/agent_files.rs
---

# Pi Extension

Status: Implemented
Date: 2026-12-25

## Purpose

An agent of Pi (junie-pi) waits for a robot, a build or a log with `sleep` in a loop, because the `bash` of Pi waits for
its command. It starts each command with `cd <lease> && `, because Pi has one directory for a session, and one that
forgets it changes the shared checkout. The extension does for the agent what a text can only ask for: a command in the
background whose end wakes the session, the lease as the directory of its calls, a block for the git commands that break
other worktrees. What it does not know, it leaves to Pi.

## Goals

- An agent never sleeps to wait for something.
- No call of an agent changes a place it was not meant for.
- The permissions of the user check a background command as any other: it is a parameter of `bash`, whose command
  junie-pi reads, and no tool of its own, which junie-pi would let pass unread.

## Non-goals

- A command that outlives its session. The wait for a run of `brd-host` does: its own extension holds it
  ([brd-host](../host/spec.md)).
- A full path to the shared checkout: the agent wrote it on purpose.
- A guard against an agent that means to get around it: `sh -c 'git stash'` runs.
- The commands of `brd` as tools: their schemas would take room in every request. The one tool is the wait for a robot,
  `patronus_wait` ([Robot Watch](../robot-watch/spec.md)): a wait of hours must outlive a restart of Pi.

## Requirements

### Requirement: `bash` with `background` returns at once, and the end of the command wakes the session

The extension MUST give the `bash` of Pi the optional parameter `background`. With it the call MUST return at once with
the path of the log, and the end of the command MUST wake the session with one message: the exit code, the duration, the
path of the log and its last 20 lines. The command MUST run as `bash` runs it: the shell, the prefix and the environment
of the settings, in the same directory. Without `background` the call MUST be the one of Pi, but for what a timeout
does.

#### Scenario: The end of a command
- **WHEN** the agent calls `bash` with `background: true` and the command ends with exit 3
- **THEN** the call has returned before, and one message with the exit code, the log and its last lines starts a turn
  [@test] scripts/pi-branch-deck.test.mjs (`a command in the background answers at once, and its end wakes the session once`)
- **AND** a command that cannot run says why
  [@test] scripts/pi-branch-deck.test.mjs (`a command that cannot run says why`)
- **AND** only the end of a large log is read
  [@test] scripts/pi-branch-deck.test.mjs (`the last lines of a large log are read from its end`)

#### Scenario: A command in the foreground
- **WHEN** the agent calls `bash` without `background`, or with false or null
- **THEN** the `bash` of Pi runs it, and a timeout under 120 seconds is the one of Pi
  [@test] scripts/pi-branch-deck.test.mjs (`a command without background runs as the bash of Pi runs it`)

### Requirement: A command outlives a long timeout, for an hour at most

A `timeout` of 120 seconds or more MUST end only the call. The command MUST go on as a background command as any other:
its end wakes the session, and `/background`, the stop file, a reload and the end of the session hold for it. It MUST be
stopped an hour after its timeout, and that MUST wake the session. Until the timeout the call MUST be as one of Pi, and
a stop by the user MUST end the command.

#### Scenario: A long timeout
- **WHEN** `make` with `timeout: 120` still runs after 120 seconds
- **THEN** the call ends and the command runs on
- **AND** its end wakes the session once, and its log has all of the output
  [@test] scripts/pi-branch-deck.test.mjs (`a command goes on in the background after a long timeout, and its end wakes the session once`)
- **AND** its stop file stops it, and a reload keeps it
  [@test] scripts/pi-branch-deck.test.mjs (`a command that outlived its timeout stops by its stop file, and a reload keeps it`)

#### Scenario: A command that ends before its long timeout
- **WHEN** it ends, with any exit code
- **THEN** the call answers as the `bash` of Pi does, no message comes, and no log stays
  [@test] scripts/pi-branch-deck.test.mjs (`a command that ends before its long timeout is a call as any other, and leaves no log`)

#### Scenario: The user stops the turn
- **WHEN** the user presses Esc
- **THEN** a command before its timeout ends, and one that outlived its timeout goes on
  [@test] scripts/pi-branch-deck.test.mjs (`a stop by the user ends a command before its long timeout, and not after it`)

#### Scenario: A command that hangs
- **WHEN** a command still runs an hour after its timeout
- **THEN** it is stopped, and a message that says so wakes the session
  [@test] scripts/pi-branch-deck.test.mjs (`a command stops an hour after its timeout, and the session is told`)

### Requirement: The call that a command outlived says that the command still runs

The call MUST stay the error of Pi, with the output so far. Its last line MUST say that the command still runs and may
hold its locks, that it must not be started again, where its log is and how to stop it. It MUST be one line: junie-pi
keeps only the last line of a long output as it is.

#### Scenario: The error of the call
- **WHEN** a command outlives its timeout
- **THEN** the error has the output so far, then one line with all of that
  [@test] scripts/pi-branch-deck.test.mjs (`a command goes on in the background after a long timeout, and its end wakes the session once`)

### Requirement: A short timeout ends the command and names `background`

A `timeout` under 120 seconds MUST end the command, as it says that the command should have ended by then, and the error
MUST name `background: true`. The timeout of a command with `brd lease get` MUST end it whatever its length: the
extension learns of a lease as the call ends, and a later one would leave the next calls in the shared checkout.

#### Scenario: A short timeout, or a lease
- **WHEN** a command runs into a timeout of 119 seconds
- **THEN** it is stopped, and the error says to start it with `background: true` if it needs more time
- **AND** a command with `brd lease get` is stopped by a timeout of 600 seconds too, without that advice
  [@test] scripts/pi-branch-deck.test.mjs (`a short timeout stops the command and names background, and one of a lease get stops it always`)

### Requirement: The end of a background command comes in time and says what it is the end of

The message MUST come between two calls of a turn that goes on, not after the turn: a turn may take an hour. An exit code
that is not the one of the work MUST be named as such.

#### Scenario: A turn that goes on
- **WHEN** a background command ends while the agent works on
- **THEN** the message is delivered before the next request to the model
  [@test] scripts/pi-branch-deck.test.mjs (`a command in the background answers at once, and its end wakes the session once`)

#### Scenario: The exit code of a pipe
- **WHEN** the background command ends with a pipe into another program (`| tail -40`)
- **THEN** the start and the end say that the exit code is the one of that program, and the start says that the log keeps all of the output
- **AND** a line that asks for the other code (`pipefail`, `PIPESTATUS`) or follows a log (`tail -f <log> | grep -m1 <word>`) gets no such note
  [@test] scripts/pi-branch-deck.test.mjs (`an exit code of a pipe is named as such, at the start and at the end`)

#### Scenario: A run of brd-host that goes on
- **WHEN** the last word of brd-host in the output is `still_running`
- **THEN** the message says that the run goes on on its host, and that `brd_host_wake` waits for its end
  [@test] scripts/pi-branch-deck.test.mjs (`the end of a command whose run of brd-host goes on says so`)

### Requirement: A closed session stops its background commands and starts none again

The end of a session MUST stop its background commands without a message. The session opened again MUST be told once
which commands were stopped and where their logs are, without starting a turn, and MUST NOT start them again: a command
may not be safe to run twice.

#### Scenario: The session is opened again
- **GIVEN** a session closed while a background command ran
- **WHEN** it is opened again
- **THEN** one message names the command and its log, and no command starts
  [@test] scripts/pi-branch-deck.test.mjs (`a session opened again names the commands it stopped and starts none`)

### Requirement: A reload keeps the background commands

`/reload` MUST leave the background commands of the session running. The extension that Pi loads then MUST take them
over: it MUST tell the end of each one once, also an end that came between the two loads, and `/background`, the stop
file and the end of the session MUST hold for them.

#### Scenario: The extensions are loaded again
- **GIVEN** two background commands
- **WHEN** the user runs `/reload`, one command ends before the new extension starts, and the other one after it
- **THEN** each end wakes the session once, no message says that a command was stopped, and another session of the process hears nothing
  [@test] scripts/pi-branch-deck.test.mjs (`a reload keeps the background commands, and the next load tells their ends once`)

#### Scenario: A stop after a reload
- **WHEN** the user runs `/background off`, or the session ends, after a reload
- **THEN** the commands from before the reload stop too
  [@test] scripts/pi-branch-deck.test.mjs (`a command kept over a reload stops with /background off and with the session`)

### Requirement: `/background` shows and stops the background commands

`/background` MUST name the commands that run in the background, and `/background off` MUST stop them.

#### Scenario: The user stops them
- **WHEN** the user runs `/background`, then `/background off`
- **THEN** the first names the running commands and the second stops them without a message to the agent
  [@test] scripts/pi-branch-deck.test.mjs (`/background lists the commands, and off stops them`)

### Requirement: The agent stops one background command by its stop file

The answer to the start of a background command MUST give the command that stops only this one: `touch <log>.stop`.
After a `bash` call that made the file, the extension MUST stop that command with every process it started, say so in
the result of the call, and send no message at its end. The agent has no process id: a `pkill` by a word of the command
ended its other commands too.

#### Scenario: One of two commands
- **GIVEN** two background commands
- **WHEN** the agent makes the stop file of the first
- **THEN** the first ends without a message, and the second goes on
  [@test] scripts/pi-branch-deck.test.mjs (`the stop file of a command stops only that one, and its end tells nothing`)

### Requirement: The extension leaves a session without a person and a foreign `bash` alone

In a session without a person (`-p`, a subagent), which is over at the end of its turn, the extension MUST NOT offer
`background`; the worktree and the blocks work there too. When another extension provides `bash` (the sandbox of
junie-pi), that one MUST stay.

#### Scenario: Nothing to wake, or another `bash`
- **WHEN** Pi runs without a person, or its `bash` comes from another extension
- **THEN** the extension registers no `bash`
  [@test] scripts/pi-branch-deck.test.mjs (`a session without a person and a bash of another extension stay as they are`)

### Requirement: The calls of a session go into the worktree it leased

After a `brd lease get` of the session, a `bash` command MUST start in the leased worktree, a relative path of `read`,
`edit` and `write` MUST be a file there, and a tool of accio (`accio_*`) MUST search there. A call that names its own
place in full (a `cd`, a path, a `cwd`) MUST stay as it is. The call MUST be changed in the message of the agent, before
any extension sees it: so the permissions of junie-pi, the transcript and the agent all have the call that runs.

#### Scenario: Calls after a lease
- **WHEN** the session ran `brd lease get` and the agent calls `bash` with `ls` and `read` with `a/b.txt`
- **THEN** Pi runs `cd <worktree> && ls` and reads the file of the worktree
- **AND** `cd <shared checkout> && ls` and a full path run as written
  [@test] scripts/pi-branch-deck.test.mjs (`after a lease get the calls go into the worktree, and the agent is told`)

#### Scenario: A search with accio after a lease
- **WHEN** the agent calls `accio_symbol` without `cwd`, or with `crates/a`
- **THEN** it answers for the worktree, or for that directory of it
- **AND** a call with the full path of another tree answers for that tree
  [@test] scripts/pi-branch-deck.test.mjs (`a tool of accio searches the worktree, unless its cwd is a full path`)

#### Scenario: A path with a space, a comment, a Windows drive
- **WHEN** the path of the worktree holds a space or a quote, or the command starts with a comment
- **THEN** the path is quoted and the command runs as written after the `cd`
  [@test] scripts/pi-branch-deck.test.mjs (`a call is moved with its path quoted, and one that names its place is not`)

### Requirement: The agent is told where its calls start, each time that changes

The result of the command that changed the directory MUST say where the calls start now, that the `cd` is added, and how
to work in the shared checkout; an agent that is not told takes the added `cd` for its own mistake. It MUST be told once.

#### Scenario: The lease is given back
- **WHEN** `brd lease pick --return` gave the worktree back
- **THEN** its result says that the calls start in the shared checkout again, and they do
  [@test] scripts/pi-branch-deck.test.mjs (`after the return of the lease the calls start in the shared checkout again`)

### Requirement: Only the one worktree of this session moves its calls

The worktree MUST be one that a `brd lease get` of this session made: `brd lease status` lists it as leased since the
start of that call, for the `--holder` of its command, and not for another running process: a subagent runs in the same
process, and its lease is not the session's. The output MUST tell only when the command does not spell the holder out.
With two worktrees the calls MUST stay as they are.

#### Scenario: A lease of a subagent or of another session
- **WHEN** the pool holds a lease of a subagent or of another process
- **THEN** the calls of the session stay as they are
  [@test] scripts/pi-branch-deck.test.mjs (`a lease of a subagent or of another session moves no call`)

#### Scenario: An output that names the leases of others, or nothing
- **WHEN** the session runs `brd workspace; brd lease get --help`, whose output names two leases of others, as the steps of a get do
- **THEN** its calls stay as they are
- **AND** `P=$(brd lease get --holder x | jq -r .path)`, which prints nothing, moves them into the new worktree
  [@test] scripts/pi-branch-deck.test.mjs (`only a lease that the command made is one of the session, whatever its output names`)

#### Scenario: Two worktrees
- **WHEN** the session leases a second worktree, then gives the first one back
- **THEN** the calls stay as they are and the agent is told, then go into the one that is left
  [@test] scripts/pi-branch-deck.test.mjs (`with two worktrees the calls stay as they are, until one is given back`)

### Requirement: A call never lands in a place it was not meant for

The extension MUST ask `brd lease status` before the calls of each message run. A call meant for a worktree that is no
longer the session's MUST NOT run, neither there nor in the shared checkout, and its result MUST say why. When brd does
not answer, the calls MUST stay in the worktree.

#### Scenario: Another process took the lease back
- **WHEN** the worktree of the session is reclaimed and the agent calls `rm -rf build`
- **THEN** the call does not run, and the agent reads where its calls start now
  [@test] scripts/pi-branch-deck.test.mjs (`a call for a worktree that another process took back does not run`)

#### Scenario: brd does not answer
- **WHEN** `brd lease status` fails
- **THEN** the calls go into the worktree as before
  [@test] scripts/pi-branch-deck.test.mjs (`without an answer of brd the calls stay in the worktree`)

### Requirement: A session opened again keeps its worktree

The session opened again MUST go on in its worktree while the lease is there and no other running process holds it. Else
it MUST be told that the worktree is gone.

#### Scenario: The lease is there, or gone
- **WHEN** a session with a lease is opened again
- **THEN** its calls go into the worktree, or a message says that they start in the shared checkout
  [@test] scripts/pi-branch-deck.test.mjs (`a session opened again goes on in its worktree, or is told that it lost it`)

### Requirement: Git commands that break the other worktrees are blocked in a lease

In a worktree of the pool, whoever leased it, `git stash`, `git rebase`, `git cherry-pick` and `git worktree add` of the
agent MUST NOT run, and the reason MUST name the command of brd to use instead. What reads or ends one (`stash list`,
`stash show`, `rebase --abort`, `cherry-pick --quit`) MUST run. The words in a quote, a heredoc or an argument of
another program are no command, and a command for a place outside of the pool, or a place the extension cannot tell, MUST
run.

#### Scenario: A command that breaks the other worktrees
- **WHEN** the agent runs one of them in a lease, through `cd`, `git -C` or a variable too
- **THEN** nothing of the call runs, and the reason names `brd fixup --fold`, `brd lease follow` or `brd lease get`
- **AND** `rg "git stash"`, a commit message with the words and `cd <other repository> && git stash` run
  [@test] scripts/pi-branch-deck.test.mjs (`git commands that break the other worktrees are blocked in a lease, with the command to use`)
  [@test] scripts/pi-branch-deck.test.mjs (`the commands of a shell line are read without their quotes and heredocs`)

With `git config branchdeck.agentRebase true` in the repository of the session, `git rebase` and `git cherry-pick` MUST
run: a fleet whose work leaves a lease as a series (`brd lease park`) rebases it itself, and no pick has to tell what
landed. `git stash` and `git worktree add` MUST stay blocked.

#### Scenario: A repository whose agents rebase
- **WHEN** `branchdeck.agentRebase` is `true` and the agent runs `git rebase origin/main` in a lease
- **THEN** it runs, and `git stash` does not
  [@test] scripts/pi-branch-deck.test.mjs (`branchdeck.agentRebase lets the agents of a repository rebase in a lease, and stash stays blocked`)

#### Scenario: A session that started in a lease
- **WHEN** the directory of the session is a worktree of the pool
- **THEN** the same commands are blocked
  [@test] scripts/pi-branch-deck.test.mjs (`a session that started in a worktree of the pool has the same blocks`)
