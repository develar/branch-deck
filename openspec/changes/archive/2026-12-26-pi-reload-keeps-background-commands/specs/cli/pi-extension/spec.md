## ADDED Requirements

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
