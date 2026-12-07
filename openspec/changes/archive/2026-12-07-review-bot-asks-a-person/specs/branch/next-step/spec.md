## ADDED Requirements

### Requirement: The table: Row 9″ asks the person a review bot asks for

An open pull request whose review bot asks for a person (`PullRequest::bot_verdict`) MUST make the step row 9″, Request
Review… naming the bot ("intellij-air-bot asks for a person to read #7"), the user's move, while Patronus doesn't say
the approvals are there; the start stays possible. Changes requested stay row 8′.

#### Scenario: The bot asked
- **WHEN** the review bot asks for a person to read the marked pull request
- **THEN** the step is row 9″, Request Review…, Safe Push enabled
  [@test] crates/domain-policy/src/next_step_test.rs (`row_9_double_prime_a_review_bot_asks_for_a_person`)
  [@test] src/presenters/next-step.test.ts (`row 9″: Request Review… names the review bot that asks for a person, and that the mark still starts the Safe Push`)
