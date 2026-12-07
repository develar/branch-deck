## ADDED Requirements

### Requirement: `brd safe-push`: `--when-approved` marks the pull request for the app to start

`brd safe-push <branch> --when-approved` MUST push the branch and open its pull request (or take the open one) marked
Safe Push When Approved (`any`), and start no robot, while Patronus doesn't say the approvals are there: the Branch Deck
app with the repository open starts it once a new approval of its head arrives. Its output names `armed`. The refusal
`approvals_missing` names it among its next steps. It conflicts with `--patronus-dry-run`, `--without-approvals`,
`--profile`, `--create-pull-request`, `--request-review` and `--keep-running`.

#### Scenario: Marked, nothing started
- **WHEN** an agent runs `brd safe-push auth --when-approved` while the approvals are missing
- **THEN** the pull request opens with the mark, `armed.scope` is `any`, and no robot starts
  [@test] crates/bd-remote/src/safe_push_test.rs (`when_approved_opens_the_pull_request_with_the_mark_and_starts_no_robot`)
  [@test] crates/bd-remote/src/safe_push_test.rs (`the_approvals_count_in_the_pull_request_it_opens_and_the_safe_push_starts_from_it`)
