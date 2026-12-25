## MODIFIED Requirements

### Requirement: Pull requests: Push with Children is disabled with the reason, never hidden

Push with Children of a menu MUST be disabled with the reason, never hidden, while it would push nothing beyond the
branch, while another push that sends the branch holds it and while a running Safe Push holds the branch: every Safe
Push of the stack lands it.

#### Scenario: Nothing beyond the branch to push
- **WHEN** Push with Children would push nothing beyond the branch
- **THEN** it is disabled with the reason: "Nothing to push: the stack is on the remote", "Only auth has commits to
  push: its own push sends them", "login asks first in its row: the push drops remote commits"; "Wait for the sync to
  finish" while the sync computes the remote statuses
  [@test] crates/domain-policy/src/actions_test.rs (`push_with_children_pushes_more_than_the_branch_or_says_what_it_lacks`)
  [@test] src/presenters/actions.test.ts (`words every blocker of the catalog as the page says it`, `says why Push with Children leaves the stack branch of the whole stack as it is, and names the children that ask first`)

#### Scenario: Another push sends the branch
- **WHEN** another push that sends the branch holds it
- **THEN** Push with Children is disabled with "Pushing branch login…", and shows running while its own push runs
  [@test] crates/domain-policy/src/actions_test.rs (`push_with_children_pushes_more_than_the_branch_or_says_what_it_lacks`)

#### Scenario: A running Safe Push holds the branch
- **WHEN** a running Safe Push holds the branch
- **THEN** Push with Children is disabled with the reason
  [@test] src/presenters/push-button.test.ts (`offers no push while a Safe Push holds the branch, and says why; the children of a landed one push without it`)
  [@test] crates/domain-policy/src/actions_test.rs (`push_with_children_pushes_more_than_the_branch_or_says_what_it_lacks`)
