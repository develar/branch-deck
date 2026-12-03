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
  `Open`, "Needs codec", with no restart among its actions and "Land codec First" among them
- **AND** every restart a row or an edge offers is enabled in the actions of its robot
  (`repository_model::restart_check`); an edge to a branch of a failed whole stack is `Open`, the row of its root
  restarts that robot
  [@test] crates/repository-model/src/derive_test.rs (`an_edge_restarts_the_robot_of_what_it_needs_only_where_the_row_of_that_branch_offers_its_restart`)
  [@test] crates/domain-policy/src/next_step_test.rs (`a_restart_is_offered_by_rows_2_and_3_only_where_nothing_holds_the_start_back`)
  [@test] crates/bd-remote/src/scenario_test.rs (`the_landing_cases_answer_alike_in_the_app_and_bd`)

### Requirement: Rows: A start whose every edge waits lands after it

While every edge of the needs of a start waits (`EdgeState::Waits`) and no lost binding refuses it, its step MUST be
`AfterLanding`, a wait: the Status cell "Lands after acp-load-replay" (before its own failed robot "Restart after
acp-load-replay"), its hover the sentence of each edge, the slot empty, the node `Waiting`; `brd status` says
`after_landing` with `lands_after`.

#### Scenario: The branch it needs is landing
- **GIVEN** `codec` is landing in its Safe Push
- **WHEN** the start of `flow` needs a name `codec` adds
- **THEN** its Status cell says "Lands after codec", quiet, its hover "Uses Codec of codec in
  FlowCodecIntegrationEntryPoint.kt: codec is landing in its Safe Push, which tests it without this start: a start
  beside it fails too.", and its slot shows nothing
  [@test] crates/domain-policy/src/next_step_test.rs (`row_1_prime_waits_while_every_need_is_landing_in_a_running_safe_push`)
  [@test] src/presenters/next-step.test.ts (`row 1′: lands after the running Safe Push of what every need is of, a wait its status says that opens its edge in the plan`)
  [@test] tests/e2e/next-step/lands-after.spec.ts (`should say on the row that a branch lands after the running Safe Push of what it needs, its slot empty and Start Anyway in the popover's ⋯`)
  [@test] crates/bd-remote/src/scenario_test.rs (`the_next_step_row_cases_answer_alike_in_the_app_and_bd`)

#### Scenario: Its own robot failed
- **WHEN** the robot of `flow` failed while `codec` is landing
- **THEN** the cell says "Restart after codec" before the failed robot, and the node waits
- **AND** of a robot that failed for the approvals `flow` still lacks, or while a reason of `flow` holds every start
  back, the cell says "Lands after codec": its row would offer no restart without the need either
  [@test] crates/domain-policy/src/row_status_test.rs (`a_start_that_lands_after_what_it_needs_waits_in_the_cell_and_the_node_before_its_failed_robot`)
  [@test] crates/domain-policy/src/next_step_test.rs (`row_1_prime_waits_while_every_need_is_landing_in_a_running_safe_push`)
