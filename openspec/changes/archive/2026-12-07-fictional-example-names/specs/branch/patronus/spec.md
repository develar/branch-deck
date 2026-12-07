## MODIFIED Requirements

### Requirement: Safe Push without review: The pull request dialog of row 7 has the button

The "Create pull request" dialog of a branch at row 7 of the [next step](../next-step/spec.md) (missing approvals, no
open pull request) MUST have "Safe Push Without Review…" at the left of its footer, a ghost button with the
`ShieldOffIcon`, which takes neither ⌘↵ nor the focus; its hover: "Starts the Safe Push with a merge profile that
skips the code-owner review, such as Broad Change". The dialog of any other step MUST NOT have such a button.

#### Scenario: Row 7 of the next step
- **GIVEN** the approvals of a branch are missing and it has no open pull request
- **WHEN** its "Create pull request" dialog opens
- **THEN** its footer has "Safe Push Without Review…" at the left
  [@test] crates/domain-policy/src/next_step_test.rs (`rows_7_to_10_the_missing_approvals_and_where_they_can_come_from`)
  [@test] src/presenters/next-step.test.ts (`row 7: Create Pull Request… naming the code owners, or In #12 of the whole stack, quietly`, `rows 8 to 10: changes requested, Request Review…, the wait naming the people asked`)

#### Scenario: The dialog of another step
- **WHEN** the dialog opens for a branch whose Safe Push needs no pull request
- **THEN** it has no such button
  [@test] tests/e2e/next-step/next-step.spec.ts (`should not offer it in the dialog of a branch whose Safe Push needs no pull request`)
