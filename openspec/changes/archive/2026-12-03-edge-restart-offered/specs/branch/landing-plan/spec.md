## MODIFIED Requirements

### Requirement: States: An edge says where the branch it needs stands

An edge MUST wait (`Waits`) while a running Safe Push lands the branch it needs, a refusal of it naming that robot
(`landing_in`, of a dangling reference too); else it MUST be `NeededFailed` while the robot of that branch failed and
the session offers its restart (`PatronusView.restarts`, what the row of that branch and the restart read), else
`Open`; the robots of a companion are its own.

#### Scenario: Landing, failed, open
- **WHEN** `acp-load-replay` is landing in its Safe Push, or its robot failed, or neither
- **THEN** the edge is `Waits` with that robot, `NeededFailed` with the failed one, `Open`
  [@test] crates/domain-policy/src/landing_edges_test.rs (`an_edge_waits_while_what_it_needs_is_landing_needs_a_restart_of_a_failed_robot_else_is_open`)
  [@test] crates/domain-policy/src/landing_needs_test.rs (`a_dangling_reference_names_the_safe_push_that_lands_the_branch_changing_the_use`)

#### Scenario: A failed robot the session offers no restart of
- **GIVEN** the robot of `codec` failed
- **WHEN** the sync built `codec`, or did not (a conflict: it has no tip)
- **THEN** the edge of `flow` to `codec` is `NeededFailed`, its action "Restart codec"; or `Open`, with no restart
  among its actions
  [@test] crates/repository-model/src/derive_test.rs (`an_edge_restarts_the_failed_robot_of_what_it_needs_only_where_the_session_offers_that_restart`)
