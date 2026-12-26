## ADDED Requirements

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

## MODIFIED Requirements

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
