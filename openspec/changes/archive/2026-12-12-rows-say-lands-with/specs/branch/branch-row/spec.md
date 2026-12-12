## MODIFIED Requirements

### Requirement: Status cell: The cell shows three items in their columns

The Status cell MUST show three items in their columns ([Columns](#columns)): the state of the branch (its robot, the
Safe Push of another subject that lands it, else the status text), the pull request chip, then the Landed chip and
"Landed with oauth" of a branch a merged Safe Push of a branch built on it landed, else the muted "on master" of a
stacked branch built elsewhere because its parent has no commits ([Blocked](#blocked)).

#### Scenario: The items of the cell
- **WHEN** a branch has a state, a pull request and landed commits
- **THEN** its Status cell shows the state, the pull request chip and the Landed chip, each in its column
  [@test] tests/e2e/pull-requests/pull-requests.spec.ts (`should show each pull request state in the status cell`)
  [@test] tests/e2e/patronus/patronus.spec.ts (`should show each robot state in the Status cell, and the next step in the Safe Push slot`)

#### Scenario: A missing chip
- **WHEN** a branch has no pull request chip or no Landed chip
- **THEN** the missing chip leaves its column empty, and the next chip keeps its own column

### Requirement: Status cell: Work in flight never hides behind the state of the row

Work in flight MUST NOT hide behind the state of the row, nor the state behind it: the first that applies is the first
column, a running robot, then what landed all of it ("landed", its own merged robot "Merged"), a failed sync ("merge
conflict", "analyzing conflict…"), a running Safe Push of another subject that lands it ("lands with oauth"), parked, a
blocked stacked branch ("blocked by auth"), a copy to regenerate, the state its next step waits in where its finished
robot covers nothing ("Awaiting review"), its robot finished on the branch as it is.

#### Scenario: The order of the first column
- **WHEN** several of these facts apply to a branch
- **THEN** the first that applies is the first column
- **AND** only a Safe Push that lands it outranks a block, and nothing outranks a fix but master
  [@test] crates/domain-policy/src/row_status_test.rs (`only_a_safe_push_that_lands_it_outranks_a_block_and_nothing_outranks_a_fix_but_master`)

#### Scenario: A copy to regenerate among the facts
- **WHEN** the copy of a blocked branch whose robot failed holds a generated file the words merged
- **THEN** the block is the first column, the regenerate and the failed robot stay beside it
- **AND** beside a running robot, which tests that copy, the regenerate stays too
  [@test] crates/domain-policy/src/row_status_test.rs (`a_copy_to_regenerate_is_said_in_the_cell_unless_it_landed`, `no_fact_of_a_row_drops_and_the_node_and_the_cell_tell_one_story`)

#### Scenario: A parent that conflicts while a Safe Push of a branch built on it lands it
- **WHEN** auth fails to sync while the Safe Push of login built on it lands it
- **THEN** its conflict is the first column, the user's fix, and the Safe Push that lands it the dot beside it, "A Safe Push of login lands this branch with it" on hover
  [@test] crates/domain-policy/src/row_status_test.rs (`a_safe_push_of_a_blocked_branch_is_landing_and_its_block_stays_beside_the_robot`)
  [@test] tests/e2e/stacked-branches/stacked-branches.spec.ts (`should show a running Safe Push of a blocked branch first, its block beside it, and its parent's conflict as the fix`)

## ADDED Requirements

### Requirement: Status cell: A branch another's running Safe Push lands says so in place of its push state

A branch a running Safe Push (not a Dry Run, not canceling) of a branch built on it or of its whole stack lands MUST
say so in the first column (`RowFact::LandsWith`) in place of its push state, which that robot holds: "lands with
oauth", muted, what its commit lacks and a failing check after it; its hover MUST be that robot with its actions.

#### Scenario: The rows a Safe Push of a branch built on them lands
- **WHEN** the Safe Push of oauth, built on login, built on auth, runs
- **THEN** auth and login say "lands with oauth" and no push state; the hover of login is the robot of oauth, "A Safe Push of oauth lands this branch with it" below its name, with Cancel Safe Push
  [@test] tests/e2e/stacked-branches/stacked-branches.spec.ts (`should say which branches a running Safe Push lands, and not start them on their own`)

#### Scenario: The rows of an island whose whole stack lands
- **WHEN** the robot of the whole stack of air runs
- **THEN** every row of the island says "lands with the whole air stack", no push state, its hover the robot of the whole stack, whose Cancel Safe Push cancels it
- **AND** once it cancels, it lands nothing: the rows say their push state again
  [@test] tests/e2e/stack-island/whole-stack.spec.ts (`should say on the rows of an island that the whole stack lands them in place of their push state, its robot in their hover, and cancel it from there`)

#### Scenario: The root of a small stack
- **GIVEN** a small stack, whose root's row hosts its whole stack: no island header shows its robot
- **WHEN** the robot of its whole stack runs
- **THEN** the root shows that robot whole, its ring and its time; the other branches say "lands with the whole auth stack"
  [@test] tests/e2e/stack-island/whole-stack.spec.ts (`should show the robot of the whole stack on the rows of a small stack, hold their pushes and cancel it from the root's menu`)

#### Scenario: Commits its commit lacks and a failing check
- **WHEN** the commit of the Safe Push lacks commits of the branch (added since it started), or a required check of it failed
- **THEN** the cell says " · 2 commits not in it" in `warning`, " · failing" in `destructive`, and its hover why; unknown while its content doesn't tell
  [@test] crates/repository-model/src/derive_test.rs (`the_status_cell_of_a_branch_a_safe_push_lands_says_so_with_the_commits_its_robot_lacks`)
  [@test] src/presenters/row-status.test.ts (`says the Safe Push of another subject that lands the branch in place of its push state, what its commit lacks of it, and a failing check`)
  [@test] crates/domain-policy/src/row_status_test.rs (`no_fact_of_a_row_drops_and_the_node_and_the_cell_tell_one_story`)
