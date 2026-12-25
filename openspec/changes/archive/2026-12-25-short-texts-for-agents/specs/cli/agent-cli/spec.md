## MODIFIED Requirements

### Requirement: `brd install`: The description of the skill says when to use brd

The description of the skill MUST say when to use brd: before the first edit, commit, stash, rebase, merge, cherry-pick or
push in a Git repository, for `brd workspace` ([brd workspace](../workspace/spec.md)); then for grouping, stacking,
updating, landing a worktree's commits, fixups, a change in the wrong commit, a review, a review request and a failed
robot.

#### Scenario: The triggers of the skill
- **WHEN** an agent reads the description of the skill
- **THEN** it names `brd workspace` before the first edit and before the commands of git that brd replaces, then the tasks
  of brd
- **AND** the landing of a worktree's commits onto a shared branch is among its triggers
- **AND** so is the review of a commit, a branch or a range
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_skill_frontmatter_is_yaml_and_its_description_starts_with_the_first_edit_and_fits_the_limit`, `the_review_help_reads_the_units_of_the_plan_and_passes_only_the_mechanical_ones`)

### Requirement: `brd install`: The body of the skill sends the agent to the right command first

The body of the skill MUST name brd by its full path, `brd workspace` and its `rules` before the first edit, then the
text to read for each task: `brd help agent` to group, push and land, `brd help update` for an update, `brd help
worktrees` beside other sessions, `brd help review-plan` for a review and `brd help <command>` for any other command.

#### Scenario: What the agent reads next
- **WHEN** an agent reads the body of the skill
- **THEN** it finds `brd workspace` first, then the text to read for each task
  [@test] crates/bd-cli/src/install_test.rs (`installs_the_command_and_the_skills_and_uninstalls_them`)

### Requirement: `brd install`: The skill holds the rules an agent must not miss

The skill MUST hold the rules an agent must not miss before it reads any help: ask before a push, a landing, a Safe Push,
a pull request and a review request, unless a rule of `brd workspace` allows it, and before it changes a commit it did
not make; the command of brd instead of git stash, rebase, cherry-pick or revert; the settings, parked and unapplied
branches are the user's; read `error.advice`.

#### Scenario: The rules before any help
- **WHEN** an agent reads the skill
- **THEN** it reads what waits for the user, what it never does and what to do after an error
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_skill_leaves_a_push_to_the_user_and_keeps_pushed_history`, `every_ban_and_every_decision_of_the_user_is_in_a_text`)

### Requirement: `brd install`: The skill says the commit subject has the form of the repository

The skill MUST say that the commit subject has the form of the repository after its `(branch) ` prefix (its agent
instructions, else its `git log`; a pick refuses what `[commit] check` rejects).

#### Scenario: The form of a subject
- **WHEN** an agent reads how to write a commit subject in the skill
- **THEN** the subject is the `(branch) ` prefix that `rules` ask for, then the form of the repository from its agent
  instructions, else its `git log`
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_skill_says_how_to_write_the_commit_that_a_review_reads`)

### Requirement: `brd install`: The skill says how to write the commit body a review reads

Below the subject the skill MUST say in a few lines how to write the commit body a review reads: why, not what, in the
form of the repository; code names in backticks and `Look closely:` fit every form; with no form of its own, the lead, a
paragraph per decision, `Tests:` and `Left out:`
([The Commit Body a Review Reads](../../../../docs/guide/commit-bodies.md)).

#### Scenario: The commit body
- **WHEN** an agent reads the skill below the commit subject
- **THEN** a few lines say how to write the commit body, the form of the repository first
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_skill_says_how_to_write_the_commit_that_a_review_reads`)

### Requirement: `brd install`: The details of an output belong in the help of the binary

The details of an output and of a task MUST belong in the binary, not in the skill: the skill names only the fields its
rules act on.

#### Scenario: The details of an output
- **WHEN** an agent needs the fields of an output
- **THEN** it finds them in the help of the binary and in `brd schema`, not in the skill
  [@test] crates/bd-cli/src/agent_help_test.rs (`every_text_for_an_agent_is_within_its_limit`)

### Requirement: `brd <command> --help`: `brd help <command>` prints the same

`brd help <command>` MUST print the same as `brd <command> --help`, its usage `brd <command>`, for a nested command too
(`brd help lease pick`).

#### Scenario: The help by its topic
- **WHEN** `brd help <command>` runs, with a nested command too
- **THEN** it prints what `brd <command> --help` prints, its usage `brd <command>`
  [@test] crates/bd-cli/src/agent_help_test.rs (`every_help_topic_prints_its_text`)

### Requirement: `brd help agent`: It is a short core every agent reads first

It MUST fit in 4,000 bytes and say in a table which command does what, then what waits for the user, how a subject names
its branch, how to read an answer, and what never to do.

#### Scenario: The size and the order of the core
- **WHEN** `brd help agent` runs
- **THEN** it prints the table of the tasks and their commands first, in at most 4,000 bytes
  [@test] crates/bd-cli/src/agent_help_test.rs (`every_text_for_an_agent_is_within_its_limit`)

### Requirement: `brd help agent`: It names what needs the user's approval

It MUST name what needs the user's approval, shown with --dry-run first: a push with its `gh pr create`, `brd land`, a
Safe Push, a review request and a change of a commit that another session or the user made; and what only the user asks
for: park, unpark, unapply, reapply, need. A flag that goes around a refusal MUST wait for the user's word.

#### Scenario: The writes that wait for the user
- **WHEN** an agent reads the core
- **THEN** it knows which commands wait for a yes and which only the user asks for
  [@test] crates/bd-cli/src/agent_help_test.rs (`every_ban_and_every_decision_of_the_user_is_in_a_text`)

### Requirement: `brd help agent`: The helps name every command and option that exists, and no other

A text for an agent MUST name no command that doesn't exist, no option of a command that it doesn't have, and no option
at all that no command it names has; every command MUST say in its `--help` what it is for.

#### Scenario: Commands and options against the CLI
- **WHEN** the texts are compared with the commands and options of the CLI
- **THEN** they name nothing that doesn't exist
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_texts_name_only_commands_and_options_that_exist`)

### Requirement: `brd help worktrees`: It names only commands and options that exist

It MUST name only commands and options that exist.

#### Scenario: Against the CLI
- **WHEN** the helps are compared with the commands and options of the CLI
- **THEN** `brd help worktrees` names none that doesn't exist
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_texts_name_only_commands_and_options_that_exist`)

### Requirement: `brd help worktrees`: It says how sessions lease and return their worktrees

It MUST say how a session works in a worktree of its own with one command per situation: `brd lease get`, `brd lease
pick` after each commit, `brd lease follow` for the commits of others, `brd lease pick --return` at the end; what to do
when a pick conflicts; and that landing is local.

#### Scenario: A session needs a worktree of its own
- **WHEN** an agent reads `brd help worktrees`
- **THEN** it reads the four commands in the order it runs them
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_worktrees_help_lands_with_a_pick_and_checks_by_content`)

### Requirement: `brd help worktrees`: It says that one owner rewrites and the others only add

It MUST say never to run `brd update`, `brd group` or `brd fold` in the shared checkout unless the user gave the session
that job, and that a worktree not made by a lease lands with `brd pick --from <worktree> --follow`.

#### Scenario: A session that does not own the shared branch
- **WHEN** an agent reads `brd help worktrees`
- **THEN** it only adds commits with a pick, and rewrites the shared branch only when the user gave it that job
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_worktrees_help_lands_with_a_pick_and_checks_by_content`, `every_ban_and_every_decision_of_the_user_is_in_a_text`)

### Requirement: `brd <command> --help`: It prints the fields of the output and what each refusal asks

The `--help` of a command MUST print, after the options, how to use it: the steps in order, the fields an agent acts on
or shows the user, and the other ways to run it. What a refusal asks MUST NOT be repeated there: the error says it.

#### Scenario: The help of a command
- **WHEN** `brd <command> --help` runs
- **THEN** it prints after the options how to use the command
  [@test] crates/bd-cli/src/agent_help_test.rs (`every_help_topic_prints_its_text`)

### Requirement: `brd land`: The skill says that a push lands without a robot and needs approval

`brd land --help` MUST say that the push route lands without a robot and without CI and needs the user's approval, and
`brd help agent` MUST name `brd land` among the commands that wait for the user.

#### Scenario: The skill of the push route
- **WHEN** an agent reads `brd land --help`
- **THEN** it says that the push route lands without a robot and without CI, and to wait for the user's yes
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_help_lands_by_the_route_of_the_repository`)

## ADDED Requirements

### Requirement: Texts for agents: Each fits its limit

Each text an agent reads MUST be short enough that no harness cuts it in the middle and an agent reads it to its end, as
printed with its options: `brd help worktrees` 3,000 bytes, `brd help agent` and `brd help update` 4,000, the skill
5,000, the `--help` of `safe-push`, `push`, `land`, `check` and `agents` 6,000, any other 8,000.

#### Scenario: A text grows
- **WHEN** a text for an agent is longer than its limit
- **THEN** the test fails and names the text and its size
  [@test] crates/bd-cli/src/agent_help_test.rs (`every_text_for_an_agent_is_within_its_limit`)

### Requirement: Texts for agents: Every ban and every decision of the user stands in one text

What an agent must never do and what only the user decides MUST stand in a text or in the `advice` of the refusal that
meets it, so that a shorter text loses none of them unseen.

#### Scenario: A ban goes missing
- **WHEN** a text loses a ban or a decision of the user
- **THEN** the test names the text and the words it lost
  [@test] crates/bd-cli/src/agent_help_test.rs (`every_ban_and_every_decision_of_the_user_is_in_a_text`)

### Requirement: `brd review-plan --help`: It says how to review a change

The help MUST say how an agent reviews a commit, a branch or a range: its `reading` first, nothing to read said so; its
`units` in their order, each `mechanical` kind the output prints passed by name, every other unit read; a move read where
it stands now, between files (`moved_to`, `moved_from`) once; no removal skipped; a report of the changes of behaviour
alone, with file and lines, or none. Every name in backticks MUST be a field or value of that output.

#### Scenario: The review recipe
- **WHEN** an agent asked to review a commit, a branch or a range reads the skill
- **THEN** the skill sends it to `brd help review-plan`, which says what to read, what to pass and what to report
- **AND** a new kind of unit or of mechanical change, or a name the output does not print, fails the test
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_review_help_reads_the_units_of_the_plan_and_passes_only_the_mechanical_ones`)

#### Scenario: A move between files
- **GIVEN** a plan whose `removed` unit has `moved_to` and whose `added` unit has `moved_from`, the two places of the
  same code ([Review Units](../../branch/review-units/spec.md#requirement-units-a-declaration-moved-whole-to-another-file-says-where))
- **WHEN** an agent reviews it by the help
- **THEN** it reads the move once, at its new place, and does not report the removal as a loss, nor a slice `moved_out`
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_review_help_reads_the_units_of_the_plan_and_passes_only_the_mechanical_ones`)

## REMOVED Requirements

### Requirement: `brd install`: The skill lands by the route of the repository

**Reason**: `brd land --help` and the `advice` of `not_patronus` say it.
**Migration**: None.

### Requirement: `brd install`: The skill says how to review a change by `brd review-plan`

**Reason**: `brd review-plan --help` says it, which only a review needs.
**Migration**: None.

### Requirement: `brd help agent`: It says which commands change commits and the working tree

**Reason**: The table names the command of each task.
**Migration**: None.

### Requirement: `brd help agent`: It says what each exit code and the error object ask for

**Reason**: The refusal says it itself (`advice` of the error object).
**Migration**: None.

### Requirement: `brd help agent`: It says which printed commands run at once and which wait

**Reason**: The refusal says it itself (`advice` of the error object).
**Migration**: None.

### Requirement: `brd help agent`: It names every refusal that waits for the user, with its flag

**Reason**: The refusal says it itself (`advice` of the error object).
**Migration**: None.

### Requirement: `brd help agent`: It gives the workflow in steps and the other tasks

**Reason**: The table names the command of each task, its `--help` the steps.
**Migration**: None.

### Requirement: `brd help worktrees`: It says to write the `(branch)` prefix when a commit is made

**Reason**: `rules` of `brd workspace` says it, and only where it applies.
**Migration**: None.

### Requirement: `brd help worktrees`: The one rewrite of a session is a reword of its landed commit

**Reason**: The text says which command to run; the fields are in `brd schema`, how brd works in `docs/design/`.
**Migration**: None.

### Requirement: `brd help worktrees`: It says the outcomes of a pick and checks by content

**Reason**: The text says which command to run; the fields are in `brd schema`, how brd works in `docs/design/`.
**Migration**: None.
