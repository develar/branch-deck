## MODIFIED Requirements

### Requirement: The commit map: The robot of a stacked branch maps the commits of its ancestors

The robot of a stacked branch builds the whole stack: the map MUST have the commits of its ancestors too, each with its
branch, and the prompt MUST say the branch is stacked on them and count the commits it tested of each.

#### Scenario: The commits of a stack parent
- **GIVEN** a stacked branch whose robot ran
- **WHEN** its commit map is built
- **THEN** it has the commits of its ancestors too, each with its branch
  [@test] crates/sync-core/src/robot_commits_test.rs (`the_commits_of_a_stack_parent_are_listed_with_their_branch`)

#### Scenario: The prompt of a stacked branch
- **GIVEN** a stacked branch whose robot failed
- **WHEN** its prompt is built
- **THEN** it says the branch is stacked on its ancestors and counts the commits it tested of each
- **AND** a changed commit of an ancestor is listed with its branch
  [@test] src/lib/robot-prompt.test.ts (`names the commits of the branches a stacked branch is built on: its robot built them too`)
  [@test] tests/e2e/patronus/robot-prompt.spec.ts (`should count the commits of the whole stack for the robot of a stacked branch, by their branch`)

### Requirement: The commit map: The prompt of the whole stack names the stack and its branches

The prompt of the robot of the whole stack MUST name the whole stack ("Safe Push of the whole `air` stack into
`master` failed"), the stack branch, the commits it tested of each branch, each changed commit with its branch, and
`brd robot <root> --whole-stack --full` for the details ([Whole Stack](../whole-stack/spec.md#the-whole-stack-in-the-app)).

#### Scenario: The prompt of a failed robot of the whole stack
- **GIVEN** a failed robot of the whole `air` stack into `master`
- **WHEN** its prompt is built
- **THEN** it says "Safe Push of the whole `air` stack into `master` failed"
- **AND** it names the stack branch and counts the commits it tested of each branch; a changed commit is listed with its branch
- **AND** it names `brd robot <root> --whole-stack --full` for the details
  [@test] src/lib/robot-prompt.test.ts (`names the stack branch and every branch of the whole stack for its robot: it built them all`)

### Requirement: The agent CLI: `brd robot` says the same to an agent

`brd robot <branch> [--full]` MUST say the same to an agent: the robot, its failure and the commit map, built by the
same code ([Agent CLI](../../cli/agent-cli/spec.md#brd-robot)); the fast prompt MUST name it for the details.

#### Scenario: A failed robot
- **GIVEN** a branch whose robot failed
- **WHEN** an agent runs `brd robot <branch>`
- **THEN** it says the robot, why it failed and which local commits it tested
  [@test] crates/bd-remote/src/robot_test.rs (`a_failed_robot_says_why_and_which_local_commits_it_tested`)

#### Scenario: The full details
- **WHEN** an agent runs `brd robot <branch> --full`
- **THEN** it adds the failed builds, their tests and the log tails of the `teamcity` CLI
  [@test] crates/bd-remote/src/robot_test.rs (`full_adds_the_failed_builds_their_tests_and_the_log_tails_of_the_teamcity_cli`)

#### Scenario: The fast prompt names it
- **WHEN** the fast prompt is built
- **THEN** it names `brd robot <branch> --full` for the details
  [@test] src/lib/robot-prompt.test.ts (`points the fast version to brd robot for the details`)

### Requirement: The agent CLI: A newer robot of a branch stacked on it wins

A newer robot of a branch stacked on it MUST win over the branch's own (`robot_branch` names that branch): it built
this branch too. The app SHALL show a robot on its own branch's row, whose prompt counts the commits of the whole stack.

#### Scenario: A newer robot of the child
- **GIVEN** a branch with a robot of its own and a newer one of a branch stacked on it
- **WHEN** an agent runs `brd robot` for the branch
- **THEN** the newer robot of the stacked branch wins, `robot_branch` names that branch
- **AND** the commit map has the commits of the whole stack
  [@test] crates/bd-remote/src/robot_test.rs (`a_newer_robot_of_a_stacked_branch_tells_the_parent_with_the_commits_of_the_whole_stack`)

#### Scenario: The app shows the robot on its own branch's row
- **GIVEN** a failed robot of a stacked branch
- **WHEN** the user copies its prompt from that branch's row
- **THEN** the prompt counts the commits of the whole stack, by their branch
  [@test] tests/e2e/patronus/robot-prompt.spec.ts (`should count the commits of the whole stack for the robot of a stacked branch, by their branch`)

### Requirement: The prompt: The prompt names the robot, the branches, the checks and the commits

The prompt MUST name the robot and its page, the repository, the checked-out branch and the virtual branch whose
commits to fix, each failed check with its TeamCity build (no build configuration), the problems, what the kind means
for the first step, and the commits: those the robot tested as they are now (`tested`, `rebased`) counted per branch,
never listed; only a commit `changed` or `added` since listed, by its local hash; those `removed` or `landed` one count;
and that TeamCity's hashes are not in the branch, without the revisions Patronus and TeamCity built. Every commit by its
local hash is `brd robot`'s.

#### Scenario: The robot and the branches
- **GIVEN** a failed Safe Push of `auth`
- **WHEN** its prompt is built
- **THEN** it says "Safe Push of `auth` into `master` failed" with the page of the robot
- **AND** it names the repository, the checked-out branch and the virtual branch whose commits to fix
  [@test] src/lib/robot-prompt.test.ts (`names the robot, the virtual branch and the commits to fix`)
  [@test] tests/e2e/patronus/robot-prompt.spec.ts (`should copy the prompt from the menu of the branch, with the TeamCity build and the count of the commits the robot tested`)

#### Scenario: A running robot
- **GIVEN** a running robot whose required check failed
- **WHEN** its prompt is built
- **THEN** it says the robot "still runs, so more checks may fail"
  [@test] src/lib/robot-prompt.test.ts (`says a failing robot still runs`)

#### Scenario: A dry run
- **GIVEN** a failed Dry Run
- **WHEN** its prompt is built
- **THEN** it says "Dry Run of …"
  [@test] src/lib/robot-prompt.test.ts (`names a dry run`)

#### Scenario: The failed checks and the problems
- **WHEN** the prompt is built
- **THEN** it lists each failed check with its TeamCity build, and the problems
  [@test] src/lib/robot-prompt.test.ts (`lists each failed check with its TeamCity build`)

#### Scenario: What the kind means for the first step
- **GIVEN** a failure of builds that never started (`infrastructure`)
- **WHEN** the prompt is built
- **THEN** it says what the kind means for the first step: likely the CI, not the branch
  [@test] src/lib/robot-prompt.test.ts (`says builds that never started are likely the CI`)

#### Scenario: What changed since the robot ran
- **GIVEN** a branch with commits tested, changed, added and removed since the robot ran
- **WHEN** the prompt is built
- **THEN** it counts the tested commits and lists none of them
- **AND** it lists the changed and the added commits by their local hash, and counts the removed one
- **AND** it says TeamCity's hashes are not in the branch, and names none of them
  [@test] src/lib/robot-prompt.test.ts (`counts the commits the robot tested as they are now, and lists only what changed since, by the local hash`)

#### Scenario: A branch the robot tested as it is
- **GIVEN** a branch unchanged since the robot ran
- **WHEN** the prompt is built
- **THEN** it counts the commits and lists none
  [@test] src/lib/robot-prompt.test.ts (`lists no commit when the robot tested the branch as it is`)
  [@test] tests/e2e/patronus/robot-prompt.spec.ts (`should copy the prompt from the menu of the branch, with the TeamCity build and the count of the commits the robot tested`)

#### Scenario: The robot's commit is not local
- **GIVEN** the robot's commit is not local, or there is no commit map
- **WHEN** the prompt is built
- **THEN** it says so and matches the commits by their subject
  [@test] src/lib/robot-prompt.test.ts (`matches by subject when the robot's commit is not local`)

### Requirement: The prompt: The fast prompt says how to read the rest

The fast prompt MUST say how to read the rest: with brd, `brd robot <branch> --full` alone (it asks the `teamcity` CLI
itself); without brd, `teamcity run log <build> --tail 200` and `teamcity run tests <build> --failed --json`.

#### Scenario: The details with brd
- **GIVEN** a prompt with brd
- **WHEN** the fast prompt is built
- **THEN** it names `brd robot <branch> --full` and no command of the `teamcity` CLI
- **AND** it has no failed builds
  [@test] src/lib/robot-prompt.test.ts (`points the fast version to brd robot for the details`)
  [@test] tests/e2e/patronus/robot-prompt.spec.ts (`should copy the prompt from the menu of the branch, with the TeamCity build and the count of the commits the robot tested`)

#### Scenario: The details without brd
- **GIVEN** a prompt without brd
- **WHEN** the fast prompt is built
- **THEN** it names `teamcity run log <build> --tail 200` and `teamcity run tests <build> --failed --json`
  [@test] src/lib/robot-prompt.test.ts (`points the fast version without brd to the commands of the teamcity CLI`)

## ADDED Requirements

### Requirement: The prompt: A problem that restates a failed check is left out

While a check failed, the prompt MUST leave out a problem of TeamCity's checks (subsystem `TEAMCITY…`): it restates
the check. The full version keeps one with details; every other problem stays.

#### Scenario: The problem of a failed check
- **GIVEN** a failed check and the problem "Fast Tests failed" of TeamCity's checks
- **WHEN** the prompt is built
- **THEN** it has no problems
- **AND** a problem of another subsystem, such as a conflict of the rebase, is listed
  [@test] src/lib/robot-prompt.test.ts (`drops a problem that only restates a failed check, and keeps one that adds to the checks`)
  [@test] tests/e2e/patronus/robot-prompt.spec.ts (`should copy the prompt from the menu of the branch, with the TeamCity build and the count of the commits the robot tested`)
