## MODIFIED Requirements

### Requirement: With the lease the skill keeps the agent in its path and lands at once

With the lease, the skill MUST say to work only in its `path`, land each commit that builds and passes its tests at once
with `brd lease pick`, follow the tip without landing with `brd lease follow`, never `git rebase` or `git merge` into
the shared checkout nor `brd update` in the lease, return only its own lease and ask the user when the task needs the
`local_changes`; and to run `brd workspace` in the lease when the session resumes and before a full build or test run.

#### Scenario: The rule of the lease
- **GIVEN** the lease on
- **WHEN** the agent reads the skill
- **THEN** it works only in its `path` and lands each commit that builds and passes its tests at once with
  `brd lease pick`
- **AND** it brings unlanded commits onto the tip without landing them with `brd -C <path> lease follow`
- **AND** never by a `git rebase` or `git merge` into the shared checkout, never with `brd update` in the lease
- **AND** it returns only its own lease and asks the user when the task needs the `local_changes`
- **AND** it runs `brd workspace` in the lease when the session resumes and before a full build or test run, and when
  `home.build_config_changed` names files, it runs `brd -C <path> lease pick` before the build, once its commits pass
  their tests, or at once when nothing is unlanded, which needs no green check
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_skill_keeps_the_agent_to_its_lease_also_when_brd_fails_and_in_a_sandbox`)
