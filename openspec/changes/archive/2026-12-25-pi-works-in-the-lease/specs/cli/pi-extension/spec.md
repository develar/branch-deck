## MODIFIED Requirements

### Requirement: The extension leaves a session without a person and a foreign `bash` alone

In a session without a person (`-p`, a subagent), which is over at the end of its turn, the extension MUST NOT offer
`background`; the worktree and the blocks work there too. When another extension provides `bash` (the sandbox of
junie-pi), that one MUST stay.

#### Scenario: Nothing to wake, or another `bash`
- **WHEN** Pi runs without a person, or its `bash` comes from another extension
- **THEN** the extension registers no `bash`
  [@test] scripts/pi-branch-deck.test.mjs (`a session without a person and a bash of another extension stay as they are`)

## ADDED Requirements

### Requirement: The calls of a session go into the worktree it leased

After a `brd lease get` of the session, each `bash` command that names no directory of its own MUST start in the leased
worktree, and a relative path of `read`, `edit` and `write` MUST be a file there. A command that starts with a `cd` to a
full path and a full path of a file MUST stay as they are. The call MUST be changed in the message of the agent, before
any extension sees it: so the permissions of junie-pi, the transcript and the agent all have the call that runs.

#### Scenario: Calls after a lease
- **WHEN** the session ran `brd lease get` and the agent calls `bash` with `ls` and `read` with `a/b.txt`
- **THEN** Pi runs `cd <worktree> && ls` and reads the file of the worktree
- **AND** `cd <shared checkout> && ls` and a full path run as written
  [@test] scripts/pi-branch-deck.test.mjs (`after a lease get the calls go into the worktree, and the agent is told`)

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

The worktree MUST be one that the output of a `brd lease get` of this session names and `brd lease status` lists without
a holder that is another running process: a subagent runs in the same process, and its lease is not the session's. With
two worktrees the calls MUST stay as they are.

#### Scenario: A lease of a subagent or of another session
- **WHEN** the pool holds a lease of a subagent or of another process
- **THEN** the calls of the session stay as they are
  [@test] scripts/pi-branch-deck.test.mjs (`a lease of a subagent or of another session moves no call`)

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

#### Scenario: A session that started in a lease
- **WHEN** the directory of the session is a worktree of the pool
- **THEN** the same commands are blocked
  [@test] scripts/pi-branch-deck.test.mjs (`a session that started in a worktree of the pool has the same blocks`)
