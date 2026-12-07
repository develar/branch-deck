## MODIFIED Requirements

### Requirement: Code-owner review: The popover says the readiness in one line

The popover, when it opens, MUST say the readiness in one line. A line that confirms a start (`unknown`,
`unavailable`: "the robot checks the approvals when it starts") MUST NOT show while the step refuses the start: the
popover says the refusal alone.

#### Scenario: Not required
- **WHEN** the readiness is `notRequired`
- **THEN** the line is "No code-owner review needed."
  [@test] tests/e2e/next-step/next-step.spec.ts (`should start the Safe Push of a branch that needs no review with a click, and offer Create Pull Request… in its menu`)

#### Scenario: Approved
- **WHEN** the readiness is `approved`
- **THEN** the line is a `success` line "Approved by Priya Shah for Code
  Insight."
  [@test] tests/e2e/next-step/next-step.spec.ts (`should offer Safe Push once the code owner approved, name whose approval counts, and start it from the pull request with a click`)

#### Scenario: Unknown or unavailable
- **WHEN** the readiness is `unknown` or `unavailable`, which confirm first
- **THEN** the line is an `info` line naming the approvals nobody but Patronus can judge
  yet: "Patronus doesn't tell yet whose approvals count: Branch Deck can't check review-agent's approval.", or
  "Patronus didn't answer the review check (…): the robot checks the approvals when it starts."
  [@test] tests/e2e/next-step/next-step.spec.ts (`should say in the popover that Patronus doesn't tell whose approvals count, and refuse the start once they are missing`, `should keep Safe Push while Patronus doesn't tell whose approvals count, and say so before it starts`)

#### Scenario: The step refuses the start
- **WHEN** the step refuses the start (Patronus failed: "Refresh Patronus") and the review check has no answer
- **THEN** no line of the readiness says how the start would go; the refusal and its Refresh Patronus are all
  [@test] tests/e2e/next-step/facts-without-answer.spec.ts (`should end the wait of the popover of S with why Patronus failed once its answer fails, as the step says it alone with its Refresh Patronus, never Checking…`)

#### Scenario: Missing with a profile that skips the review
- **WHEN** the readiness is `missing` with a profile known to skip the review or [without review](#safe-push-without-review)
- **THEN** the line is a `warning`
  "Starts without the approvals of Code Insight: Broad Change skips the code-owner review." with "Review
  Changes", of a profile not known to skip it "… Broad Change has to skip the code-owner review."
  [@test] tests/e2e/next-step/next-step.spec.ts (`should start with the profile of the last robot when its options said it skips the review`)
  [@test] tests/e2e/patronus/safe-push-when-approved.spec.ts (`should start without review with the profile chosen in the popover of a Safe Push that would mark the pull request, Default checks taking it back`)

#### Scenario: GitHub doesn't list the pull requests
- **WHEN** GitHub doesn't list the pull requests
- **THEN** the line is "GitHub doesn't list the pull requests of the repository: Patronus checks
  the approvals when the robot starts."

### Requirement: Safe Push without review: It is an explicit choice where no pull request counts the approvals

Some merge profiles skip the code-owner review; Patronus doesn't say which before a start. A Safe Push without review
MUST be an explicit choice of the user, through the API, offered while the approvals are missing (rows 7 to 10 of the
[next step](../next-step/spec.md)) or may be ([facts without an answer](../next-step/spec.md#facts-without-an-answer)):
"Safe Push Without Review…", or a profile chosen in the popover of a Safe Push while they are missing.

#### Scenario: GitHub signed out or failing
- **GIVEN** the approvals of a branch are missing
- **WHEN** GitHub is signed out or failing, so no pull request is known
- **THEN** a Safe Push without review is offered, as the explicit choice of the user

#### Scenario: Beside an open pull request whose approvals are missing
- **GIVEN** the approvals in the open pull request #7 of a branch are missing
- **WHEN** the user chooses "Safe Push Without Review…" in "Patronus ›" and a profile
- **THEN** the start goes through the API beside #7 with the profile, and #7 gets no comment
  [@test] tests/e2e/patronus/patronus-actions.spec.ts (`should start Safe Push Without Review of a branch whose approvals in its open pull request are missing through the API, with no comment on it`)

#### Scenario: A profile chosen in the popover while the approvals are missing
- **GIVEN** the approvals of a branch are missing, and its popover of Safe Push opens (it would mark the pull request for Safe Push When Approved)
- **WHEN** the user chooses Broad Change
- **THEN** the start is "Safe Push Without Review" with Broad Change, through the API, no pull request opened or marked
- **AND** "Default checks" takes it back to the Safe Push
  [@test] tests/e2e/patronus/safe-push-when-approved.spec.ts (`should start without review with the profile chosen in the popover of a Safe Push that would mark the pull request, Default checks taking it back`)
