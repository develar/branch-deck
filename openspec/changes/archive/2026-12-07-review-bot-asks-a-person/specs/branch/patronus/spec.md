## ADDED Requirements

### Requirement: Safe Push When Approved: A review bot that asks for a person makes the step Request Review…

A review bot MUST be a bot that reviewed a pull request of the listing; its newest comment on a pull request after its
head and its newest approval, without an approval since, asks for a person (`PullRequest::bot_verdict`). The step MUST
then be Request Review… naming the bot, the mark kept: the approval of the person starts the Safe Push. Each such
comment is told once in a toast with Open Verdict.

#### Scenario: The bot asks for a person
- **GIVEN** the pull request of auth is marked and the review bot reviewed a pull request before
- **WHEN** the bot comments without approving
- **THEN** a toast says "intellij-air-bot[bot] asks for a person to read #1078" with Open Verdict, and the step is Request Review…
  [@test] tests/e2e/patronus/safe-push-when-approved.spec.ts (`should turn the wait into Request Review… once the review bot asks for a person, and tell it in a toast with its verdict`)
  [@test] crates/remote-facts/src/pull_requests_test.rs (`a_comment_of_a_review_bot_after_the_head_and_the_approvals_asks_for_a_person`)
  [@test] crates/domain-policy/src/news_test.rs (`a_review_bot_that_asks_for_a_person_is_news_once_per_comment`)
