## ADDED Requirements

### Requirement: Safe Push When Approved: Safe Push marks the pull request for the groups the user named

Where every group whose approval Patronus names missing is one the user named (`branchdeck.autoSafePushGroups`), a Safe
Push of a branch MUST push it, open its pull request into the target (or take the open one) and mark it, instead of a
start (`domain_policy::land::decide`, `domain_policy::armed::arms_by_default`); approved already, or marked already, it
starts now. No group named, or a group the user didn't name, marks nothing by itself. A Safe Push without approvals,
one that opens the pull request or asks a review after landing, never marks; a Dry Run neither.

#### Scenario: The groups the user named
- **GIVEN** `branchdeck.autoSafePushGroups` names the only group whose approval is missing
- **WHEN** the user presses Safe Push
- **THEN** the branch is pushed, its pull request opened with the mark, and no robot starts
- **AND** the toast says "Safe Push When Approved" and the row waits for the approval
  [@test] tests/e2e/patronus/safe-push-when-approved.spec.ts (`should open the pull request marked for the group the user named, wait for a new approval, and start from its comment`)
  [@test] crates/domain-policy/src/land_test.rs (`a_safe_push_marks_the_pull_request_by_itself_for_the_groups_the_user_named`)
  [@test] crates/domain-policy/src/armed_test.rs (`safe_push_arms_by_itself_only_where_every_missing_group_is_one_the_user_named`)

#### Scenario: Approved, or marked already
- **WHEN** Patronus says the approvals are there, or the pull request is marked already
- **THEN** Safe Push starts now, from the comment of the pull request
  [@test] crates/domain-policy/src/land_test.rs (`a_safe_push_when_approved_marks_the_pull_request_until_patronus_says_approved`)

### Requirement: Safe Push When Approved: The mark is in the body of the pull request

The mark MUST be the first lines of the body: "Branch Deck starts Safe Push once this is approved." for the reviewers,
then an HTML comment GitHub doesn't show with its scope (`own`: only while the missing groups are the user's; `any`:
whoever gives them), so `brd`, another clone and the app after a restart read the same mark from the listing; the rest
of the text stays as it is.

#### Scenario: Marked and read back
- **WHEN** a body is marked, marked again with another scope, and the mark taken out
- **THEN** it holds one mark of the newest scope, and without it the text it had
  [@test] crates/domain-policy/src/armed_test.rs (`the_mark_is_the_first_lines_of_the_body_and_its_scope_reads_back`)
  [@test] crates/remote-facts/src/pull_requests_test.rs (`the_mark_of_the_body_and_the_newest_approval_of_the_head_are_read`)

### Requirement: Safe Push When Approved: A new approval of the head starts the Safe Push

Once a marked open pull request has an approval of its head by someone other than its author newer than the last Safe
Push of its subject, the app MUST start the Safe Push from its `/patronus merge` comment without a click
(`operations::armed`), once per approval in a process, Patronus judging the approvals at the start. An approval the
last start saw starts nothing again; a robot that failed for approvals Patronus didn't count waits for the next one. A
start refused before its first effect (a sync changed its plan, another operation holds the subject) is decided again
at the next answer of the facts. While a marked pull request is open, each poll of the review requests lists the pull
requests, and a focus lists them as it does.

#### Scenario: The approval arrives
- **GIVEN** the pull request of auth is marked
- **WHEN** a new approval of its head arrives
- **THEN** `/patronus merge` is posted on it
  [@test] tests/e2e/patronus/safe-push-when-approved.spec.ts (`should open the pull request marked for the group the user named, wait for a new approval, and start from its comment`)
  [@test] crates/domain-policy/src/armed_test.rs (`an_approval_is_new_only_after_the_last_safe_push_of_the_subject_a_dry_run_left_out`)

### Requirement: Safe Push When Approved: The start by an approval asks nothing of the user

The start by an approval MUST push no remote branch that is only on an older baseline (`Land::by_approval`): the push
would dismiss the approval it starts on, and the robot rebases anyway. It MUST start only when its plan asks nothing of
the user: no wait, no refusal, no push of new commits the approval didn't see (the user pushes them for review), no
confirmation but the approvals Patronus judges at the start and the branches a stacked branch lands with it. A
confirmation it can't accept (a robot it would cancel or start beside) leaves the start to the user's press.

#### Scenario: An older baseline
- **WHEN** the remote branch is on an older baseline and an approval starts it
- **THEN** nothing is pushed; new commits still are, which the start leaves to the user
  [@test] crates/domain-policy/src/land_test.rs (`the_start_by_an_approval_pushes_no_branch_for_an_older_baseline_alone`)

#### Scenario: What the plan asks
- **WHEN** the plan waits, refuses, pushes or asks a confirmation an armed start doesn't accept
- **THEN** nothing starts and the mark stays
  [@test] crates/domain-policy/src/armed_test.rs (`a_wait_a_refusal_a_push_or_a_confirmation_keeps_the_mark_and_starts_nothing`)
  [@test] crates/domain-policy/src/armed_test.rs (`a_plan_that_asks_nothing_of_the_user_starts_but_the_approvals_patronus_judges_and_what_a_stack_lands`)

### Requirement: Safe Push When Approved: Another team's approval is the user's call

A branch whose missing approvals are of a group the user didn't name MUST keep rows 7 to 10; "⋯ › Patronus › Safe Push
When Approved" marks its pull request anyway (`any`). A mark of the user's groups whose change needs another group
since starts nothing (`domain_policy::armed::scope_holds`).

#### Scenario: The opt-in
- **GIVEN** another team must approve
- **WHEN** the user picks "⋯ › Patronus › Safe Push When Approved"
- **THEN** the pull request opens marked `any`, and the row waits for the approval
  [@test] tests/e2e/patronus/safe-push-when-approved.spec.ts (`should leave another team's approval to the user, and arm it from Patronus › Safe Push When Approved`)
  [@test] crates/domain-policy/src/armed_test.rs (`a_mark_of_the_user_s_groups_holds_for_a_group_the_user_did_not_name_an_opt_in_never`)

### Requirement: Safe Push When Approved: Cancel takes the mark off

"Cancel Safe Push When Approved" of "⋯" MUST take the mark off the body of the open pull request
(`Intent::DisarmPullRequest`), the session at once; an approval starts nothing by itself any more.

#### Scenario: Canceled
- **WHEN** the user cancels it
- **THEN** a toast says "Canceled Safe Push When Approved of #1078", and the row offers the Safe Push again
  [@test] tests/e2e/patronus/safe-push-when-approved.spec.ts (`should cancel Safe Push When Approved from the menu: the row waits for no approval any more`)
  [@test] crates/operations/src/armed_test.rs (`cancel_safe_push_when_approved_takes_the_mark_off_an_open_marked_pull_request`)
