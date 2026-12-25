## MODIFIED Requirements

### Requirement: Status cell: The state the next step waits in is a status, never an action

Where no fact of the branch's own says more, the first column MUST say the state its next step waits in
(`RowFact::Wait`, [Next Step](../next-step/spec.md)), and the slot MUST show no step of it: the Status column says
where the work stands and whose move it is, the Actions column only what the user can do.

#### Scenario: A branch awaiting a review
- **WHEN** the next step of a branch waits for the reviewers of its pull request, and nothing of its own says more
- **THEN** the first column says "Awaiting review" ("Changes requested" in `destructive`, "Draft", "Into release-252", "In #12", "Merges when checks pass", "Lands with whole stack" of a branch of a whole stack its root's row hosts), muted, its icon where the dot is, truncated to the track; its hover the whole state
- **AND** the slot of the Actions shows no step, and a click on the status opens the pull request
  [@test] crates/domain-policy/src/row_status_test.rs (`a_wait_is_the_state_of_the_cell_where_nothing_of_its_own_says_more`)
  [@test] tests/e2e/next-step/next-step.spec.ts (`should wait for the code owner the pull request asks, never offer a Safe Push that fails, and say why on S`)
