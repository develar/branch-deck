## MODIFIED Requirements

### Requirement: The actions of a pull request: The actions offered to review a pull request

The actions MUST be Review, Approve, Formal Approve, Approve and Safe Push where Patronus merges, Request Changes, Open Pull Request,
Show Branch of an own one of the table, Remove from Reviews of a link.

#### Scenario: A pull request to review
- **WHEN** Rust decides the actions of a pull request to review
- **THEN** they are Review, Approve, Formal Approve, Approve and Safe Push where Patronus merges, Request Changes and Open Pull Request
  [@test] crates/domain-policy/src/actions_test.rs (`a_pull_request_to_review_offers_the_review_the_decisions_and_its_safe_push_into_the_target`)

#### Scenario: An own pull request of the table and a link
- **WHEN** the pull request is an own one of the table, or a link
- **THEN** the own one offers Show Branch, the link Remove from Reviews
  [@test] crates/domain-policy/src/actions_test.rs (`a_pull_request_to_review_offers_the_review_the_decisions_and_its_safe_push_into_the_target`)
  [@test] src/lib/review-request-actions.test.ts (`offers Show Branch of an own pull request and Remove from Reviews of a link where Rust offers them`)

### Requirement: The actions of a pull request: Approve is done once the user approved its head

Approve and Formal Approve MUST be done once the user approved its head: the review the app submitted, else GitHub's latest review of the
user.

#### Scenario: The user approved the head
- **WHEN** the review the app submitted, else GitHub's latest review of the user, approved the head
- **THEN** Approve and Formal Approve are done
- **AND** an approval of an older commit approves nothing of the head
  [@test] crates/domain-policy/src/actions_test.rs (`an_approval_of_the_head_is_done_and_the_safe_push_waits_for_the_target_patronus_pushes_into`)
  [@test] crates/repository-model/src/review_request_facts_test.rs (`a_submitted_review_and_a_shown_pull_request_outlive_the_listing`)
