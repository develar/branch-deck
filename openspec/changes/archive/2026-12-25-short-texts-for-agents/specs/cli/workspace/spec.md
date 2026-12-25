## MODIFIED Requirements

### Requirement: The skill's description starts with the first edit and fits the limit

The skill's frontmatter MUST be YAML that a strict parser reads, its `description` and `allowed-tools` double-quoted
strings: a plain scalar with `: ` is a nested mapping to such a parser, and its harness skips the skill. The description
MUST start with the first edit and the commands of git that brd replaces, and stay within the 1024 characters of the
Agent Skills format.

#### Scenario: The description of the skill
- **WHEN** the skill is written
- **THEN** its description starts with "Use before the first edit, commit, stash, rebase, merge, cherry-pick or push in a
  Git repository: `brd workspace` …"
- **AND** it has 1024 characters at most
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_skill_frontmatter_is_yaml_and_its_description_starts_with_the_first_edit_and_fits_the_limit`)

#### Scenario: A strict YAML parser reads the frontmatter
- **WHEN** a harness parses the frontmatter of the skill as YAML
- **THEN** it reads `name`, `description` and `allowed-tools`, each a string as written, also when the command of brd
  holds ` #`, a quote or a backslash
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_skill_frontmatter_is_yaml_and_its_description_starts_with_the_first_edit_and_fits_the_limit`, `the_skill_allows_every_brd_command_as_named`)

### Requirement: With the lease the skill keeps the agent in its path and lands at once

In a lease `rules` MUST say to work only there, to land each commit that builds and passes its tests at once, to take the
commits of others with `brd lease follow`, and to give the worktree back at the end; in the shared checkout not to edit
there and to ask the user when the task needs its uncommitted files. The skill MUST say to follow `rules`, and to run
`brd workspace` again when the session resumes and before a full build or test run.

#### Scenario: The rule of the lease
- **GIVEN** the lease on
- **WHEN** the agent follows `rules`
- **THEN** it works only in its worktree and lands each commit at once with `brd lease pick`
- **AND** it takes the commits of others with `brd lease follow`
- **AND** when `home.build_config_changed` names files, a rule says to land or follow before the next build
  [@test] crates/bd-lease/src/workspace_test.rs (`the_rules_say_only_what_applies_here`)

### Requirement: The skill says where the notes of a session go

`rules` MUST say that logs and notes go into the `path` of `brd notes` (in a lease `notes.local`, which outlives the
return), never into the checkout nor /tmp.

#### Scenario: The notes of a session
- **WHEN** the agent follows `rules`
- **THEN** it writes its notes into the `path` of `brd notes`
  [@test] crates/bd-lease/src/workspace_test.rs (`the_rules_say_only_what_applies_here`)

### Requirement: Without the lease the agent stages only its own paths

Without the lease `rules` MUST say to work in place and stage only the files the agent changed.

#### Scenario: The lease off
- **GIVEN** the lease off
- **WHEN** the agent commits
- **THEN** it stages only its own paths
  [@test] crates/bd-lease/src/workspace_test.rs (`the_rules_say_only_what_applies_here`)

### Requirement: With the subject branch the subject starts with its branch

With the subject branch, `rules` MUST say to write `(branch) ` first, a readable name of a few words without an issue id,
a branch of `brd status --brief` reused where it fits, then the subject as the repository writes it.

#### Scenario: The prefix of a subject
- **GIVEN** the subject branch on
- **WHEN** the agent writes a commit subject
- **THEN** it writes `(branch) ` first, a branch of `brd status --brief` reused where it fits
  [@test] crates/bd-lease/src/workspace_test.rs (`the_rules_say_only_what_applies_here`)

### Requirement: The pull request rule decides whether the agent pushes and opens it

With `pull_request.on`, `rules` MUST say to run the push and the `gh pr create` it prints without asking; off, to ask
first; off with a `reason` (the Push route), neither a push nor a pull request.

#### Scenario: The rule on
- **GIVEN** `pull_request.on`
- **WHEN** the commit is picked
- **THEN** the agent runs the push of `next` and the `gh pr create` it prints without asking
  [@test] crates/bd-lease/src/workspace_test.rs (`the_rules_say_only_what_applies_here`)

#### Scenario: The rule off
- **GIVEN** the rule off without a reason
- **WHEN** the commit is picked
- **THEN** the agent asks first
  [@test] crates/bd-lease/src/workspace_test.rs (`the_rules_say_only_what_applies_here`)

#### Scenario: The rule off with a reason
- **GIVEN** the rule off with a `reason` (the Push route)
- **WHEN** the commit is picked
- **THEN** neither a push nor a pull request
  [@test] crates/bd-lease/src/workspace_test.rs (`the_rules_say_only_what_applies_here`)

### Requirement: A Safe Push, a land, a force push and a parked branch wait for the user

The rule that allows the push and the pull request MUST say that a Safe Push, `brd land` and a forced push still wait for
the user; the skill MUST say that a landing waits and that a branch is never unparked unasked.

#### Scenario: Either way
- **WHEN** the rule is on or off
- **THEN** a Safe Push, `brd land`, a push with --force and a parked branch wait for the user
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_skill_leaves_a_push_to_the_user_and_keeps_pushed_history`, `every_ban_and_every_decision_of_the_user_is_in_a_text`)

### Requirement: The agent never changes any of the three rules

The skill MUST say that the settings (`branchdeck.*`) are the user's, never the agent's to change.

#### Scenario: The three rules stay the user's
- **WHEN** the agent works by the skill
- **THEN** it never changes any of the three rules
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_skill_leaves_a_push_to_the_user_and_keeps_pushed_history`)

### Requirement: A lease is the agent's only worktree, also when brd fails

The skill MUST carry the isolation rules a repository would otherwise repeat in its own agent instructions: the agent
makes no worktree and no clone itself, also not when a brd command fails (then it works where it is when that is safe, or
asks).

#### Scenario: A brd command fails
- **WHEN** a brd command fails
- **THEN** the agent makes no worktree or clone on its own initiative
- **AND** it works where it is when that is safe, or asks
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_skill_keeps_the_agent_to_its_lease_also_when_brd_fails_and_in_a_sandbox`)

### Requirement: The rule of the lease names no agent

`rules` MUST name no agent: they are the same for every agent, and the skill has a note for each kind of agent.

#### Scenario: The notes of the agents follow the rule
- **WHEN** `brd workspace` states the rule of the lease
- **THEN** the rule names no agent
- **AND** the skill has a note for each kind of agent
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_skill_keeps_the_agent_to_its_lease_also_when_brd_fails_and_in_a_sandbox`)

### Requirement: The skill forbids `git stash` in a lease

`rules` of a lease MUST forbid git stash, rebase, merge, cherry-pick and worktree add, since every worktree of the pool
shares one repository and one stash; the skill MUST name brd's commands instead of them.

#### Scenario: Work in progress in a lease
- **WHEN** the agent would keep work in progress in a lease
- **THEN** it never runs `git stash`, since every worktree of the pool shares one stash
  [@test] crates/bd-lease/src/workspace_test.rs (`the_rules_say_only_what_applies_here`)

### Requirement: A change to a pushed branch is a fixup commit

The skill MUST say that a pushed branch gets a new commit `(branch) fixup! <subject>`, folded only when the user asks.

#### Scenario: A change to an open pull request
- **WHEN** the agent changes a pushed branch (an open pull request)
- **THEN** the change is a `(branch) fixup! <subject>` commit, folded only when the user asks
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_skill_leaves_a_push_to_the_user_and_keeps_pushed_history`)

## REMOVED Requirements

### Requirement: `brd help worktrees` leases only when `brd workspace` says so

**Reason**: `rules` of `brd workspace` says it, and only where it applies.
**Migration**: None.

### Requirement: `brd help worktrees` writes the prefix only with the subject branch

**Reason**: `rules` of `brd workspace` says it, and only where it applies.
**Migration**: None.
