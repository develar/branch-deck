## RENAMED Requirements

- FROM: `### Requirement: The surfaces: A Safe Push without review only from the pull request dialog`
- TO: `### Requirement: The surfaces: A Safe Push without review from the pull request dialog and Patronus ›`

## MODIFIED Requirements

### Requirement: The surfaces: A Safe Push without review from the pull request dialog and Patronus ›

Row 7 MUST also offer a [Safe Push without review](../patronus/spec.md#safe-push-without-review) in the "Create pull
request" dialog and in "Patronus ›" of the menu, below "Safe Push With Profile…" (`BranchNextStep.withoutReview`),
never on the Safe Push surfaces (the slot, S, "Safe Push" and "Safe Push With Profile…"), which stay disabled with the
reason of the step.

#### Scenario: Row 7
- **WHEN** the step is row 7
- **THEN** the "Create pull request" dialog and "Patronus ›" offer the Safe Push without review, and the Safe Push surfaces stay disabled
  [@test] src/hooks/useBranchContextActions.test.ts (`offers Safe Push Without Review… in Patronus › below the disabled Safe Push With Profile… where the approvals count only in a pull request the branch lacks`)
  [@test] tests/e2e/next-step/next-step.spec.ts (`should start with the emergency profile from Safe Push Without Review… of Patronus › in the menu`)

### Requirement: Facts without an answer: Signed out of GitHub, the start without review stays beside

While GitHub can't list the pull requests (signed out, failing; the step's `unlisted`), row 7 may apply: no pull
request is known and the approvals may be missing, so the Safe Push of row 11 MUST keep the start without review beside
it (`withoutReview`, "Safe Push Without Review…" of the pull request dialog and of "Patronus ›"), its blocker the
reason of the branch.

#### Scenario: GitHub signed out
- **WHEN** GitHub is signed out
- **THEN** the step is Safe Push, and the pull request dialog and "Patronus ›" offer "Safe Push Without Review…", beside
  an enabled "Safe Push With Profile…"
  [@test] crates/domain-policy/src/next_step_test.rs (`row_11_safe_push_and_the_start_without_review_while_github_is_signed_out`)
  [@test] src/presenters/next-step.test.ts (`row 11: Safe Push by the branches it lands, and what Patronus checks while GitHub lists no pull request`)
  [@test] tests/e2e/next-step/facts-without-answer.spec.ts (`should leave the Safe Push without review to the user while GitHub is signed out, from the pull request dialog`)

#### Scenario: The review window asks for it
- **WHEN** the review window asks for the start without review while the main window has none
- **THEN** it is refused with the step's reason (what it waits for), else "The approvals of auth don't wait for a pull request now"
