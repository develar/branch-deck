## MODIFIED Requirements

### Requirement: The surfaces: A Safe Push without review from the pull request dialog and Patronus ›

Row 7 MUST also offer a [Safe Push without review](../patronus/spec.md#safe-push-without-review) in the "Create pull
request" dialog and in "Patronus ›" of the menu, below "Safe Push With Profile…" (`BranchNextStep.withoutReview`),
rows 8 to 10 (the approvals missing in the open pull request) in "Patronus ›", through the API beside it; never on the
Safe Push surfaces (the slot, S, "Safe Push" and "Safe Push With Profile…"), which stay disabled with the reason of the
step.

#### Scenario: Row 7
- **WHEN** the step is row 7
- **THEN** the "Create pull request" dialog and "Patronus ›" offer the Safe Push without review, and the Safe Push surfaces stay disabled
  [@test] src/hooks/useBranchContextActions.test.ts (`offers Safe Push Without Review… in Patronus › below the disabled Safe Push With Profile… where the approvals count only in a pull request the branch lacks`)
  [@test] tests/e2e/next-step/next-step.spec.ts (`should start with the emergency profile from Safe Push Without Review… of Patronus › in the menu`)

#### Scenario: Rows 8 to 10
- **WHEN** the step is row 8, 9 or 10
- **THEN** "Patronus ›" offers the Safe Push without review, and the Safe Push surfaces stay disabled
  [@test] crates/domain-policy/src/next_step_test.rs (`rows_7_to_10_the_missing_approvals_and_where_they_can_come_from`)
  [@test] tests/e2e/patronus/patronus-actions.spec.ts (`should start Safe Push Without Review of a branch whose approvals in its open pull request are missing through the API, with no comment on it`)
