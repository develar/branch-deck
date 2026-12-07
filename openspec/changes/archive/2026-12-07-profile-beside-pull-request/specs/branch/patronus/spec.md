## ADDED Requirements

### Requirement: Pull requests: A profile starts through the API beside the pull request

A profile the user chose, and a Safe Push without review, MUST start through the API beside the open pull request: a
`/patronus` comment can't choose one. The default checks, and the profile of the last robot, which is no choice, MUST
start from its comment. The popover MUST offer the profile beside a pull request too, "Default checks" being the
comment, and say the route. A draft holds back no start through the API.

#### Scenario: Safe Push With Profile beside a pull request
- **GIVEN** a branch starts by a comment on #7
- **WHEN** the user opens "Safe Push With Profile…" and chooses Broad Change
- **THEN** the popover says "Starts through the API with the profile, not from #7: #7 gets no comment, and Branch Deck closes it once merged."
- **AND** the start goes through the API with Broad Change, and #7 gets no comment
  [@test] tests/e2e/patronus/patronus-actions.spec.ts (`should start a Safe Push with a profile chosen beside the open pull request through the API, with no comment on it`)
  [@test] crates/domain-policy/src/land_test.rs (`the_pull_request_decides_the_route_a_draft_refuses_and_another_base_refuses_only_counted_approvals`)

#### Scenario: The default checks comment
- **GIVEN** a branch starts by a comment on #7
- **WHEN** the popover of its Safe Push opens
- **THEN** its profile is "Default checks", and the start comments on #7
  [@test] tests/e2e/patronus/patronus-actions.spec.ts (`should start a Safe Push from the pull request with a /patronus merge comment`)

#### Scenario: The profile of the last robot beside a pull request
- **GIVEN** the last robot of the branch ran with Broad Change, and the branch starts by a comment on #7
- **WHEN** the popover of its Safe Push opens
- **THEN** it says "Comments /patronus merge on #7: Patronus reports there and closes it once merged. The last Safe Push ran with Broad Change: choose it to start through the API."

#### Scenario: `brd safe-push --profile` beside a pull request
- **WHEN** `brd safe-push <branch> --profile broad` runs for a branch with an open pull request
- **THEN** the robot starts through the API with the profile, and the pull request gets no comment
  [@test] crates/bd-remote/src/safe_push_test.rs (`a_profile_beside_an_open_pull_request_starts_through_the_api`)
  [@test] crates/bd-remote/src/scenario_test.rs (`the_safe_push_mode_and_route_cases_answer_alike_in_the_app_and_bd`)

### Requirement: Pull requests: A start through the API counts none of the approvals of the pull request

Patronus counts the approvals of a pull request only for a start by its comment. While a start through the API beside
it doesn't skip them and the change needs approvals, the popover MUST warn in place of their approval
(`besidePullRequest`); a profile the last robot ran with that didn't skip the review MUST refuse the start
(`profileCountsNoApprovals`); missing approvals refuse it as a start without a pull request.

#### Scenario: The approvals of the pull request don't count
- **GIVEN** #7 is approved
- **WHEN** a profile starts beside it
- **THEN** a profile that may skip the review asks first with the warning "Patronus counts none of the approvals of #7 for a start through the API: unless the profile skips the code-owner review, the Safe Push fails at once.", one the last robot ran with without skipping the review refuses, and one that skips it or a start without review says nothing of the approvals
  [@test] crates/domain-policy/src/land_test.rs (`a_profile_beside_an_approved_pull_request_counts_none_of_its_approvals`)

## MODIFIED Requirements

### Requirement: Merged: The pull requests of the branches a merged robot landed are closed

A robot of a stacked branch that merged landed the branches it is built on too, the robot of the whole stack every
branch of the stack ([Whole Stack](../whole-stack/spec.md#the-whole-stack-in-the-app), "Whole air stack merged into
master"), a robot started through the API beside the open pull request of its branch that branch: the open pull
requests of those branches MUST be closed with a comment, as `gh pr close --comment` does, and the toast and Activity
MUST say it.

#### Scenario: The comment of the close
- **WHEN** a pull request of a branch the robot landed is closed
- **THEN** its comment is "Landed in master with #7, the Safe Push of user/virtual/oauth, which is built on this branch.", of the robot's own branch "Landed in master with the Safe Push of this branch."
  [@test] crates/remote-facts/src/pull_request_writes_test.rs (`closes_a_pull_request_with_a_comment`)
  [@test] crates/operations/src/close_test.rs (`the_closes_of_a_merged_robot_close_what_its_landing_closes_with_a_comment_of_the_robot`)
  [@test] tests/e2e/patronus/patronus-actions.spec.ts (`should start a Safe Push with a profile chosen beside the open pull request through the API, with no comment on it`)

#### Scenario: A closed or merged pull request
- **WHEN** the pull request is already closed, or merged
- **THEN** one already closed gets no second comment, a merged one can't be closed
  [@test] crates/remote-facts/src/pull_request_writes_test.rs (`a_closed_pull_request_gets_no_second_comment_and_a_merged_one_is_not_closed`)

#### Scenario: The toast and Activity say it
- **WHEN** the merge closes pull requests
- **THEN** the toast and Activity say it: "Safe Push · closes the pull request of auth: it landed with oauth", "closes the pull requests of 6 branches: they landed with the whole
  stack", of its own branch "closes its pull request #7"
  [@test] src/presenters/news.test.ts (`says which pull requests the merge closes: of the branches, its own, or how many the whole stack landed`)
  [@test] src/stores/patronus.test.ts (`closes in the session of the robot's repository the pull requests the news of the merge says its landing closes, and says so`, `closes the pull requests of the branches the whole stack landed`)

### Requirement: Merged: One rule of Rust decides which pull requests a landing closes

One rule MUST decide which, in Rust (`domain_policy::landed::pull_requests_to_close`), for the app and `brd robot`
(`closes`, which `brd` lists and never closes): by content, the branches the robot landed whole, its own too, as the
Patronus view of the robots it merged in names them (`landedByRobot`), and only a pull request that holds nothing its
branch lacks. The pull request the robot started from by its comment is Patronus'.

#### Scenario: The branches the robot landed whole, its own unless it started from its pull request
- **WHEN** a robot merged
- **THEN** the pull requests of the branches it landed whole are closed, of its own branch too when it started through the API beside it: while the robot ran on the branch,
  the stack branch, as it is, its tip or the same commits rebuilt on a newer baseline, or a commit of it the branch built
  new ones on since; after a change below its commit by the commits it tested
- **AND** the pull request the robot started from is Patronus', not closed here
  [@test] crates/domain-policy/src/landed_test.rs (`closes_the_pull_requests_of_the_branches_a_merged_robot_landed_whole_its_own_unless_it_started_from_it`)
  [@test] crates/bd-remote/src/scenario_test.rs (`the_stack_and_whole_stack_cases_answer_alike_in_the_app_and_bd`)

#### Scenario: A branch with work left or a pull request with a commit the branch lacks
- **WHEN** a branch has commits added after the landed ones, or its pull request holds a commit the branch lacks
- **THEN** it keeps its pull request: only a pull request whose head is the branch's tip, or that is the remote branch
  and that has no commit the branch lacks (older versions of commits amended here included: their newer versions
  landed), is closed
  [@test] crates/domain-policy/src/landed_test.rs (`leaves_a_pull_request_with_a_commit_the_branch_lacks_one_of_a_branch_with_work_left_and_one_the_table_lacks`)
  [@test] tests/e2e/stacked-branches/stacked-branches.spec.ts (`should close by content the pull requests of the branches a Safe Push landed after a change below its commit, not of one with work left`)

#### Scenario: `brd robot` lists the closes
- **WHEN** `brd robot` shows a merged robot
- **THEN** it lists the pull requests its landing closes (`closes`) and closes none
  [@test] crates/bd-remote/src/robot_test.rs (`a_merged_robot_lists_the_pull_requests_its_landing_closes_and_closes_none`)

### Requirement: Safe Push without review: It is an explicit choice where no pull request counts the approvals

Some merge profiles skip the code-owner review (Broad Change, an emergency one); Patronus doesn't say which before a
start. A Safe Push without review MUST be an explicit choice of the user, through the API: offered while the approvals
are missing, without a pull request or beside its open one (rows 7 to 10 of the [next step](../next-step/spec.md)), or
may be ([GitHub signed out or failing](../next-step/spec.md#facts-without-an-answer)).

#### Scenario: GitHub signed out or failing
- **GIVEN** the approvals of a branch are missing
- **WHEN** GitHub is signed out or failing, so no pull request is known
- **THEN** a Safe Push without review is offered, as the explicit choice of the user

#### Scenario: Beside an open pull request whose approvals are missing
- **GIVEN** the approvals in the open pull request #7 of a branch are missing
- **WHEN** the user chooses "Safe Push Without Review…" in "Patronus ›" and a profile
- **THEN** the start goes through the API beside #7 with the profile, and #7 gets no comment
  [@test] tests/e2e/patronus/patronus-actions.spec.ts (`should start Safe Push Without Review of a branch whose approvals in its open pull request are missing through the API, with no comment on it`)

## REMOVED Requirements

### Requirement: Pull requests: A comment can't choose a merge profile

**Reason**: A profile the user chooses beside an open pull request starts through the API, never refused nor dropped
("Pull requests: A profile starts through the API beside the pull request").
