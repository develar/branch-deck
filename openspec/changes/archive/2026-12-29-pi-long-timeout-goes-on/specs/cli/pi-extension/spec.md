## MODIFIED Requirements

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

## ADDED Requirements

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
