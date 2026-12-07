## ADDED Requirements

### Requirement: Safe Push When Approved: The start by an approval is told, and a held one says why

The start by an approval MUST be told once in a toast, "Safe Push of auth started by the approval of
intellij-air-bot", with Open Pull Request (`NewsEvent::ArmedStarted`). A new approval of a head that lacks commits of
the branch MUST make row 10″ the user's move, Push ("#7 was approved without the newest commits of auth"), as their
push asks for their review; while the start runs the row says "Starting Safe Push".

#### Scenario: Started by the approval
- **WHEN** the approval starts the Safe Push and Patronus lists its robot
- **THEN** a toast says who approved it, with Open Pull Request #1079
  [@test] tests/e2e/patronus/safe-push-when-approved.spec.ts (`should open the pull request marked for the group the user named, wait for a new approval, and start from its comment`)

#### Scenario: Approved without the newest commits
- **WHEN** a new approval arrives while the branch has commits its pull request lacks
- **THEN** the step is Push, the user's move
  [@test] crates/domain-policy/src/next_step_test.rs (`row_10_double_prime_a_marked_pull_request_waits_for_a_new_approval_of_its_head`)
  [@test] src/presenters/next-step.test.ts (`row 7″: Safe Push opens or marks the pull request and starts once the groups the user named approve; 10″ is the wait for it`)
