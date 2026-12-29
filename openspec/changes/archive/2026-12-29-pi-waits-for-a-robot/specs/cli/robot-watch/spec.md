## ADDED Requirements

### Requirement: In Pi the tool `patronus_wait` wakes the session at each event

The extension MUST give Pi the tool `patronus_wait` with the `target`, an id or a URL, and an optional `note`. The call
MUST return once the robot was read, or after a minute, and fail when the robot cannot be read. Each event MUST come to
the session as one message with the note, between two calls of a turn that goes on, and MUST start a turn when there is
none. The extension MUST then wait on by itself.

#### Scenario: A failure and the end
- **WHEN** a test that the change broke fails, and the robot ends later
- **THEN** the session wakes for both, each with the note
  [@test] scripts/pi-patronus-wait.test.mjs (`a failure wakes the session, and the wait goes on from what it told`)

#### Scenario: A robot that cannot be read
- **WHEN** the target is no robot, the sign-in is missing or the command cannot start
- **THEN** the call fails with why
  [@test] scripts/pi-patronus-wait.test.mjs (`a robot that cannot be read is an error of the call`)
- **AND** a slow answer is no failure
  [@test] scripts/pi-patronus-wait.test.mjs (`a slow first reading does not hold the call`)

#### Scenario: What the wait lacks
- **WHEN** the `teamcity` CLI is not signed in
- **THEN** the answer of the call says so, with the command that signs in
  [@test] scripts/pi-patronus-wait.test.mjs (`what the wait lacks is in the answer of the call`)

### Requirement: The wait of a Pi session ends only with a message, unless the user or a newer robot ends it

A wait that breaks MUST wake the session once and say so. A session that opens again MUST go on from the last event it
stored, and tell again one that it did not store. A robot that was cancelled MUST end silently when the session waits
for a newer one. `/patronus-wait` MUST show each robot with its last reading and the failures kept silent with why, and
`/patronus-wait off` MUST leave them all.

#### Scenario: The command breaks
- **WHEN** the command ends without an answer after the first reading
- **THEN** the session wakes once and learns that nothing wakes it for the robot now
  [@test] scripts/pi-patronus-wait.test.mjs (`a wait that breaks later wakes the session once`)

#### Scenario: A restart of Pi
- **WHEN** Pi ends and the session opens again
- **THEN** the wait goes on, and a message that got lost comes again
  [@test] scripts/pi-patronus-wait.test.mjs (`a session opened again goes on from the last event, and tells a lost message again`)

#### Scenario: A replaced robot
- **WHEN** a robot is cancelled and the session waits for a newer one
- **THEN** nothing is told
  [@test] scripts/pi-patronus-wait.test.mjs (`a cancelled robot ends silently when the session waits for a newer one`)

#### Scenario: The command of the user
- **WHEN** the user runs `/patronus-wait`, then `/patronus-wait off`
- **THEN** the first one shows the robots, the second one leaves them
  [@test] scripts/pi-patronus-wait.test.mjs (`the command shows what stays silent, and off leaves every robot`)

### Requirement: One file serves `brd install` and a checkout with its own tool

The extension MUST run `tools/patronus-watch.cmd` of the checkout it lies in, in `.pi/extensions/`, and `brd` without
one. The second copy that loads MUST register nothing, nor a session without a person.

#### Scenario: Two copies
- **WHEN** the extension of the user and the one of the checkout both load
- **THEN** there is one tool `patronus_wait`
  [@test] scripts/pi-patronus-wait.test.mjs (`a second copy, and a session without a person, register nothing`)

#### Scenario: A checkout with the tool
- **WHEN** the file lies in a checkout with `tools/patronus-watch.cmd`
- **THEN** it runs that one, on Windows through `cmd.exe`
  [@test] scripts/pi-patronus-wait.test.mjs (`a checkout with its own tool runs that one`)
