## MODIFIED Requirements

### Requirement: Output contract: A failure prints the error object with a stable code

A failure MUST print `{"schema":2,"error":{"code","message","advice","commits","retryable"}}` with a stable snake_case
code, and `paths` for `uncommitted_overlap` (the local files) and for a refused resolution of `brd update --continue` (the
conflicting files).

#### Scenario: The error object
- **WHEN** a command fails
- **THEN** stdout holds the error object with its snake_case code, `message`, `advice`, `commits` and `retryable`
- **AND** `paths` names the local files of `uncommitted_overlap` and the conflicting files of a refused resolution
  [@test] crates/bd-cli/src/schema_test.rs (`outputs_match_schema`)

## ADDED Requirements

### Requirement: Output contract: The error says what to do now

`advice` of the error object, and of each `refusals[]` of a dry run, MUST say what the agent does now in one to three
plain sentences: the command to run, or what to ask the user. Every code MUST have one, and a new code MUST NOT compile
without it. A flag that goes on in spite of a refusal or loses work MUST stand in one sentence with the user, who alone
allows it.

#### Scenario: Every code
- **WHEN** a command fails with any code
- **THEN** `advice` says what to do in at most 340 characters, and names only commands and flags that exist
- **AND** a flag such as `--allow-dangling`, `--force` or `--confirm-preserved` stands in one sentence with the user
  [@test] crates/bd-cli/src/agent_help_test.rs (`every_refusal_says_what_to_do_and_leaves_the_users_flags_to_the_user`)

### Requirement: Output contract: `invalid_arguments` names the help of the command that ran

The `advice` of `invalid_arguments` MUST name `brd <command> --help` of the command that ran, a nested one too, and
`brd help <command>` when the arguments name no command.

#### Scenario: Wrong arguments
- **WHEN** `brd lease get --nonsense` or `brd schema nonsense` runs
- **THEN** its `advice` names `brd lease get --help`, or `brd schema --help`
  [@test] crates/bd-cli/src/agent_help_test.rs (`invalid_arguments_name_the_help_of_the_command_that_ran`)

## REMOVED Requirements

### Requirement: `brd <command> --help`: Every error code is placed in a help

**Reason**: The error itself says what to do (`advice`), so no help has to list the refusals.
**Migration**: None.
