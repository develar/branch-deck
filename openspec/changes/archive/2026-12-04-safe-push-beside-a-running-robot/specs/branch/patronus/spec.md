## REMOVED Requirements

### Requirement: Starting a Safe Push or a Dry Run: A Safe Push waits for a robot that lands an ancestor

**Reason**: a Safe Push starts beside a robot that lands an ancestor once the user keeps it running: the one that merges second rebases onto the first or fails; a wait the user could not pass was an error for a warning

**Migration**: `Starting a Safe Push or a Dry Run: A Safe Push asks before it starts beside a robot that lands the same commits`

### Requirement: Starting a Safe Push or a Dry Run: A Safe Push waits for a robot that lands its commits

**Reason**: as above, for a robot of a branch built on it or of its whole stack

**Migration**: `Starting a Safe Push or a Dry Run: A Safe Push asks before it starts beside a robot that lands the same commits`

## ADDED Requirements

### Requirement: Starting a Safe Push or a Dry Run: A Safe Push asks before it starts beside a robot that lands the same commits

A running robot that pushes into the target (not a dry run) of another subject that lands the same commits MUST refuse
no Safe Push (`domain_policy::land::start_beside`, the `landing.beside` of the view): one of a branch built on it, or of
its whole stack, whose commit has commits of the branch (`getLandingSpan`, the `span` of the view), then one that lands
an ancestor (`getLandingAncestor`, the `landingAncestor` of the view; also of a side branch built on an ancestor, which
lands that ancestor; of a whole stack the robot of a branch of it), each robot once. The plan of the start MUST ask to
keep each running (`Confirmation::KeepsRobotRunning`): the popover SHALL say it as a warning, "Runs beside the Safe Push
of oauth, which lands 2 commits of login too: the one that merges second rebases onto the first or fails.", with its
start enabled; the start cancels nothing, and the span hold of a robot it keeps running holds no push of it. A start that
opens a pull request, a restart, a push into the target and a merge on GitHub start no robot beside it: they wait for it
(`start_or_beside`). A dry run MUST wait for neither.

#### Scenario: A robot of a branch built on it lands its commits
- **WHEN** a robot that pushes runs on a branch built on it whose commit has commits of the branch
- **THEN** its Safe Push is enabled, and its popover warns: "Runs beside the Safe Push of oauth, which lands 1 commit of login too: the one that merges second rebases onto the first or fails."
- **AND** Enter starts it beside that robot, which keeps running
  [@test] crates/domain-policy/src/land_test.rs (`a_safe_push_beside_a_robot_that_lands_it_with_more_asks_to_keep_it_running_and_pushes_what_that_robot_holds_by_its_span`)
  [@test] crates/repository-model/src/patronus_view_test.rs (`a_running_robot_at_its_tip_lands_the_branches_it_is_built_on`, `the_robot_of_the_whole_stack_lands_every_branch_of_it`)
  [@test] src/presenters/reasons.test.ts (`says the start runs beside a robot that lands the same commits: what it lands of the subject, of a branch built on it or an ancestor`)
  [@test] tests/e2e/stacked-branches/stacked-branches.spec.ts (`should start a branch beside the Safe Push of a branch built on it once its popover warned`)

#### Scenario: A robot runs on an ancestor
- **WHEN** a robot that pushes into the target runs on an ancestor of the branch, or on a side branch built on one
- **THEN** its Safe Push is enabled and its popover warns that it runs beside that robot
  [@test] crates/repository-model/src/patronus_view_test.rs (`a_branch_waits_for_a_robot_that_lands_an_ancestor_not_for_a_dry_run`)
  [@test] crates/domain-policy/src/land_test.rs (`a_safe_push_waits_for_a_block_the_last_commit_a_robot_that_lands_it_then_one_that_lands_an_ancestor`)
  [@test] tests/e2e/stacked-branches/stacked-branches.spec.ts (`should start beside the Safe Push of an ancestor once its popover warned`)

#### Scenario: A start that opens a pull request waits
- **WHEN** a start that opens a pull request is asked while such a robot runs
- **THEN** the robot refuses it
  [@test] crates/domain-policy/src/land_test.rs (`a_safe_push_beside_a_robot_that_lands_it_with_more_asks_to_keep_it_running_and_pushes_what_that_robot_holds_by_its_span`)

#### Scenario: A dry run waits for neither
- **WHEN** a dry run is asked while such a robot runs
- **THEN** it does not wait for it
  [@test] crates/bd-remote/src/safe_push_test.rs (`a_push_of_a_parent_restacked_below_a_running_safe_push_goes_on`)

#### Scenario: A robot that started after the popover
- **GIVEN** the popover of a Safe Push showed no such robot
- **WHEN** one starts before the press runs, so the plan asks more than the press accepted (`plan_changed`)
- **THEN** the start is decided again once: its popover opens with the warning, never an error toast
  [@test] tests/e2e/stacked-branches/stacked-branches.spec.ts (`should start a branch beside the Safe Push of a branch built on it once its popover warned`)

## MODIFIED Requirements

### Requirement: Pushing into a branch whose Safe Push runs: A start says why it waits in a fixed order

A start MUST say first that the branch is blocked, then that a robot runs on its last commit
(`domain_policy::land::start_refusal`, the view's `landing.start`); a Safe Push then asks to keep running a robot built on
it that lands it, then one that lands an ancestor, in that order (`start_beside`, the view's `landing.beside`), which a
restart, a push into the target and a merge on GitHub wait for (`start_or_beside`).

#### Scenario: The order of the refusals of a start
- **WHEN** a Safe Push of the branch is started
- **THEN** the start says the first of: the branch is blocked, a robot runs on its last commit; then it asks to keep running a robot built on it that lands it, then one that lands an ancestor
  [@test] crates/domain-policy/src/land_test.rs (`a_safe_push_waits_for_a_block_the_last_commit_a_robot_that_lands_it_then_one_that_lands_an_ancestor`)

#### Scenario: Branches a running Safe Push lands
- **GIVEN** a Safe Push of a branch built on others runs
- **WHEN** the user looks at the branches it lands
- **THEN** each says that the running Safe Push lands it, and none starts on its own
  [@test] tests/e2e/stacked-branches/stacked-branches.spec.ts (`should say which branches a running Safe Push lands, and not start them on their own`)
