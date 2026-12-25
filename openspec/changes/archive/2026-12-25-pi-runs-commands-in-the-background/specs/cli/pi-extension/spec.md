## ADDED Requirements

### Requirement: `bash` with `background` returns at once, and the end of the command wakes the session

The extension MUST give the `bash` of Pi the optional parameter `background`. With it the call MUST return at once with
the path of the log, and the end of the command MUST wake the session with one message: the exit code, the duration, the
path of the log and its last 20 lines. The command MUST run as `bash` runs it: the shell, the prefix and the environment
of the settings, in the same directory. Without `background` the call MUST be the one of Pi.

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
- **THEN** the `bash` of Pi runs it, with its timeout
  [@test] scripts/pi-branch-deck.test.mjs (`a command without background runs as the bash of Pi runs it`)

### Requirement: A closed session stops its background commands and starts none again

The end of a session MUST stop its background commands without a message. The session opened again MUST be told once
which commands were stopped and where their logs are, without starting a turn, and MUST NOT start them again: a command
may not be safe to run twice.

#### Scenario: The session is opened again
- **GIVEN** a session closed while a background command ran
- **WHEN** it is opened again
- **THEN** one message names the command and its log, and no command starts
  [@test] scripts/pi-branch-deck.test.mjs (`a session opened again names the commands it stopped and starts none`)

### Requirement: `/background` shows and stops the background commands

`/background` MUST name the commands that run in the background, and `/background off` MUST stop them.

#### Scenario: The user stops them
- **WHEN** the user runs `/background`, then `/background off`
- **THEN** the first names the running commands and the second stops them without a message to the agent
  [@test] scripts/pi-branch-deck.test.mjs (`/background lists the commands, and off stops them`)

### Requirement: The extension leaves a session without a person and a foreign `bash` alone

In a session without a person (`-p`, a subagent), which is over at the end of its turn, the extension MUST change
nothing. When another extension provides `bash` (the sandbox of junie-pi), that one MUST stay.

#### Scenario: Nothing to wake, or another `bash`
- **WHEN** Pi runs without a person, or its `bash` comes from another extension
- **THEN** the extension registers no `bash`
  [@test] scripts/pi-branch-deck.test.mjs (`a session without a person and a bash of another extension stay as they are`)
