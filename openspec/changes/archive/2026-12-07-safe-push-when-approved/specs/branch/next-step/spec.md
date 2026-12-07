## ADDED Requirements

### Requirement: The table: Row 7″ is Safe Push When Approved of the groups the user named

Where every group whose approval is missing is one the user named (`branchdeck.autoSafePushGroups`) and no approval of
the head is newer than the last Safe Push, the step MUST be row 7″, "Safe Push": it opens the pull request (or marks the
open one Patronus can't judge) and starts once they approve ("Opens a pull request: the Safe Push starts by itself once
Editor Core approves"), in place of rows 7, 9, 10 and 10′. Changes requested stay row 8.

#### Scenario: The groups the user named
- **WHEN** the approval of Editor Core is missing and the user named it
- **THEN** the step is row 7″, Safe Push enabled
  [@test] crates/domain-policy/src/next_step_test.rs (`row_7_double_prime_safe_push_when_approved_for_the_groups_the_user_named`)
  [@test] src/presenters/next-step.test.ts (`row 7″: Safe Push opens or marks the pull request and starts once the groups the user named approve; 10″ is the wait for it`)

### Requirement: The table: Row 10″ waits for a new approval of a marked pull request

A marked open pull request MUST make the step row 10″, a wait of the Status cell ("Starts once Editor Core approves",
"Starting Safe Push" once a new approval arrived), a robot that failed for approvals too; the start stays the user's.
Changes requested stay the user's fix (row 8′).

#### Scenario: Marked
- **WHEN** the pull request is marked
- **THEN** the step is row 10″, a wait, Safe Push enabled
  [@test] crates/domain-policy/src/next_step_test.rs (`row_10_double_prime_a_marked_pull_request_waits_for_a_new_approval_of_its_head`)
