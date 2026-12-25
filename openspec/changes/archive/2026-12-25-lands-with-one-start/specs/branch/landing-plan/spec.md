## ADDED Requirements

### Requirement: Rows: A branch whose every need is a cycle lands with the subject that lands both

A start whose every edge is a `Cycle` MUST be a state (`StepKind::LandsWith`): the Status cell says "Lands with acp" or
"Lands with whole stack", its hover the sentence of each edge, the slot is empty, the node waits, and a click shows the
row of `acp`, or the header of the island of the whole stack (its root's row without one). A row MUST NOT offer the start
of another subject: only the row of that subject knows whether it can start.

#### Scenario: The branch built on both needs a pull request
- **GIVEN** `gauge` uses `Meter`, which `meter` adds, built on `gauge`, and the code owners of `meter` have not approved
- **WHEN** the table shows both
- **THEN** the row of `gauge` says "Lands with meter" and offers no button, the row of `meter` "Create Pull Request…"
- **AND** a click on "Lands with meter", and "Show meter" of the "⋯" of `gauge`, show and focus the row of `meter`
  [@test] tests/e2e/next-step/land-together.spec.ts (`should say that a branch lands with the branch built on both, whose pull request comes first, and go to its row from the status and from ⋯`)
  [@test] src/presenters/next-step.test.ts (`row 1′: a branch built on what lands makes a state that shows its row, never a start of it: the click, ⋯ and the popover go there`)

#### Scenario: A branch built on it, a sibling
- **WHEN** a start needs a name of a branch built on it, or of its sibling
- **THEN** it lands with that branch, or with the whole stack
  [@test] crates/domain-policy/src/next_step_test.rs (`row_1_prime_of_a_cycle_lands_with_the_branch_built_on_both_and_never_offers_its_start`)
  [@test] crates/bd-remote/src/scenario_test.rs (`the_stack_and_whole_stack_cases_answer_alike_in_the_app_and_bd`)

### Requirement: Popover: The popover groups an unassigned commit and shows what lands a cycle

The popover of a start that needs an unassigned commit MUST offer its group as a button, and of a cycle the way to the
row of the subject that lands both, which closes the popover.

#### Scenario: Group and Show
- **WHEN** `lane-encode` needs a commit of no branch, or `gauge` needs `meter`, built on it
- **THEN** "Group 1a2b3c4d into lane-encode" groups it, "Show meter" closes the popover and focuses the row of `meter`,
  whose own Safe Push lands both
  [@test] tests/e2e/next-step/land-together.spec.ts (`should group the unassigned commit a branch needs from the Safe Push popover`)
  [@test] tests/e2e/next-step/land-together.spec.ts (`should go from the Safe Push popover of a cycle to the row of the branch built on both, whose Safe Push lands both`)

### Requirement: Actions: The start of another subject is the way to its row

The app MUST show an action that starts another subject (`EdgeAction::Start`, `EdgeAction::LandFirst`) as the way to the
place that starts it, never as a start: the row of a branch, the header of the island of a whole stack. `brd plan` MUST
keep the command of each.

#### Scenario: Show agent-id
- **WHEN** a need nothing lands, or a cycle, is shown in "⋯", the Safe Push popover or the Plan of Landing
- **THEN** it offers "Show agent-id", "Show Whole Stack", whose press shows and focuses that place
  [@test] src/presenters/landing.test.ts (`labels every action of an edge as every surface shows it`)
  [@test] tests/e2e/next-step/land-together.spec.ts (`should go from the Safe Push popover of a cycle to the row of the branch built on both, whose Safe Push lands both`)

#### Scenario: The main line of a stack that can't start
- **WHEN** the sync did not build a stack branch, and the Safe Push of the last branch of its main line is refused too
- **THEN** the popover and the toast of the whole stack offer "Show deploy", never "Safe Push deploy"
  [@test] tests/e2e/stack-island/stack-island.spec.ts (`should show the last branch of the main line instead of its start while its pull request comes first`)

## MODIFIED Requirements

### Requirement: States: An edge says where the branch it needs stands

An edge MUST wait (`Waits`) while a running Safe Push lands the branch it needs, a refusal of it naming that robot
(`landing_in`, of a dangling reference too); else it MUST be `NeededFailed` while the row of that branch offers the
restart of its failed Safe Push itself (`next_step::offered_restart`, the one decision of the row, the edge, the plan
and "Restart after"), else `Open`; the robots of a companion are its own.

#### Scenario: Landing, failed, open
- **WHEN** `acp-load-replay` is landing in its Safe Push, or its robot failed, or neither
- **THEN** the edge is `Waits` with that robot, `NeededFailed` with the failed one, `Open`
  [@test] crates/domain-policy/src/landing_edges_test.rs (`an_edge_waits_while_what_it_needs_is_landing_needs_a_restart_of_a_failed_robot_else_is_open`)
  [@test] crates/domain-policy/src/landing_needs_test.rs (`a_dangling_reference_names_the_safe_push_that_lands_the_branch_changing_the_use`)

#### Scenario: A failed robot whose row offers no restart
- **GIVEN** the robot of `codec` failed
- **WHEN** it failed on a check of `codec` as the sync built it; or the sync did not build `codec` (a conflict: it has
  no tip); or it failed for the approvals `codec` still lacks, no pull request open; or the Safe Push of the branch
  `codec` is built on runs
- **THEN** the row of `codec` says "Restart" and the edge of `flow` to `codec` is `NeededFailed`, its action "Restart
  codec"; else the row of `codec` says its own step ("Create Pull Request…", a Safe Push held back) and the edge is
  `Open`, "Needs codec", with no restart among its actions and `LandFirst` ("Show codec") among them
- **AND** every restart a row or an edge offers is enabled in the actions of its robot
  (`repository_model::restart_check`); an edge to a branch of a failed whole stack is `Open`, the row of its root
  restarts that robot
  [@test] crates/repository-model/src/derive_test.rs (`an_edge_restarts_the_robot_of_what_it_needs_only_where_the_row_of_that_branch_offers_its_restart`)
  [@test] crates/domain-policy/src/next_step_test.rs (`a_restart_is_offered_by_rows_2_and_3_only_where_nothing_holds_the_start_back`)
  [@test] crates/bd-remote/src/scenario_test.rs (`the_landing_cases_answer_alike_in_the_app_and_bd`)

### Requirement: Rows: The need of a row is its first edge in one sentence

Another need of row 1′ MUST name its first edge: its hover one sentence of the build ("Uses 5 names of acp-load-replay
in acp_load_replay.rs (Effect, Input +3)" and the fix), a declared order in the gate's words; its click the primary
action of the edge: Land Together ("Needs stills-codec"), "Restart acp-load-replay" of a failed robot of the branch it
needs, "Group 1a2b3c4d into claude-folds"; "⋯" every action of it. A cycle beside another need MUST NOT be the first edge.

#### Scenario: Merged names, a failed robot, an unassigned commit
- **WHEN** fifteen refusals of five names are one edge, the robot of the branch it needs failed, or the commit it
  needs is unassigned
- **THEN** the hover is one sentence without "brd check", the step restarts that robot, or groups the commit
  [@test] src/presenters/next-step.test.ts (`row 1′: says one edge in one sentence, restarts a failed robot of the branch it needs and groups an unassigned commit`)

#### Scenario: A cycle beside another need
- **WHEN** `auth` uses a name of `ui`, built on it, and one of `codec`, a branch outside its stack
- **THEN** the step says "Needs codec", whatever the order of the refusals: the start of `ui` needs `codec` too
  [@test] crates/domain-policy/src/next_step_test.rs (`row_1_prime_of_a_cycle_lands_with_the_branch_built_on_both_and_never_offers_its_start`)

#### Scenario: A lost binding
- **WHEN** a lost binding refuses the start
- **THEN** the step is "Needs fix of 6a4e00db", which opens the popover
  [@test] src/presenters/next-step.test.ts (`row 1′: names the branch the build needs and runs the fix, or opens the Safe Push`)

### Requirement: Popover: The refusal is one headline with its fix first

The Safe Push popover of a refused start MUST say the first edge in a headline of one line, then a short detail
wrapped inside it: commits by their short hashes, the file by its name and line (each whole in its hover), never a
sentence a button repeats; the actions of the edge as buttons, the first focused, "Start Anyway" an `outline` button
below; Enter MUST NOT start anyway.

#### Scenario: A long path
- **WHEN** the start of `flow` needs `codec`, nothing lands it, and its use is in a long path
- **THEN** the headline is "Uses Codec of codec in FlowCodecIntegrationEntryPoint.kt", the detail "1a2b3c4d of flow
  uses Codec (FlowCodecIntegrationEntryPoint.kt:3), which 5e6f7a8b of codec adds.", its whole path in the hover of
  the file, and "Land Together" has the focus, "Show codec" beside it
  [@test] tests/e2e/next-step/lands-after.spec.ts (`should say a need nothing lands in one headline and a short detail, focus its fix before Start Anyway and keep the popover narrow`)
  [@test] src/presenters/landing.test.ts (`says the first refusal short: the commits by their hashes, the file by its name, each whole in its hover, the fix only without its button`)

### Requirement: Actions: One builder gives the actions of an edge to every surface

The actions of an edge MUST come from one builder (`domain_policy::actions::edge_actions`), the primary first, for the
slot, "⋯" and the Safe Push popover: none while it waits; "Restart acp-load-replay" of the failed robot of the branch it
needs; "Group 1a2b3c4d into claude-folds"; the start of what lands a cycle; Land Together and the landing first of a
need nothing lands; an unstack and the landing first of a declared need.

#### Scenario: The actions of each state
- **WHEN** an edge waits, its branch's robot failed, it needs an unassigned commit, closes a cycle, or nothing lands it
- **THEN** it has no action, the restart, the group, the start, or Land Together with the landing first
  [@test] crates/domain-policy/src/landing_plan_test.rs (`land_together_restacks_onto_the_branch_a_need_of_the_build_nothing_lands_with_its_price`)
  [@test] src/presenters/landing.test.ts (`labels every action of an edge as every surface shows it`)
  [@test] src/presenters/next-step.test.ts (`row 1′: names the branch the build needs and runs the fix, or opens the Safe Push`)
  [@test] src/presenters/next-step.test.ts (`row 1′: says one edge in one sentence, restarts a failed robot of the branch it needs and groups an unassigned commit`)

## REMOVED Requirements

### Requirement: Popover: The popover groups an unassigned commit and starts what lands a cycle

**Reason**: replaced by the requirements of this change.
