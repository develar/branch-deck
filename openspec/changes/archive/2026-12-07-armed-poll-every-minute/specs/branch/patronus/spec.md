## MODIFIED Requirements

### Requirement: Safe Push When Approved: A new approval of the head starts the Safe Push

Once a marked open pull request has an approval of its head by someone other than its author, newer than the last
Safe Push of its subject, the app MUST start the Safe Push from its `/patronus merge` comment without a click, once
per approval (`operations::armed`); Patronus judges the approvals at the start. A robot that failed for approvals
waits for the next one.

#### Scenario: The approval arrives
- **GIVEN** the pull request of auth is marked
- **WHEN** a new approval of its head arrives
- **THEN** `/patronus merge` is posted on it
  [@test] tests/e2e/patronus/safe-push-when-approved.spec.ts (`should open the pull request marked for the group the user named, wait for a new approval, and start from its comment`)
  [@test] crates/domain-policy/src/armed_test.rs (`an_approval_is_new_only_after_the_last_safe_push_of_the_subject_a_dry_run_left_out`)

## ADDED Requirements

### Requirement: Safe Push When Approved: A marked pull request is listed every minute

While an open pull request of the session is marked, the pull requests MUST be listed a minute after the last list, a
window focused or not (`refresh::armed_list_due`), never off GitHub, offline or under the rate limit: a review bot
approves within minutes, which the five-minute poll of the review requests would delay.

#### Scenario: Listed every minute
- **GIVEN** an open pull request of the session is marked
- **WHEN** a minute passes after the last list of the pull requests
- **THEN** they are listed again, focused or not; a write of a pull request that listed them meanwhile moves the
  next list a minute after it, and without the mark or a subscriber the timer lists nothing
  [@test] crates/remote-facts/src/scheduler_test.rs (`a_marked_pull_request_has_the_pull_requests_listed_every_minute_from_the_last_list`)
  [@test] crates/domain-policy/src/refresh_test.rs (`the_timer_of_a_marked_pull_request_lists_the_pull_requests_fifty_seconds_after_the_last_list_on_github_only`)
