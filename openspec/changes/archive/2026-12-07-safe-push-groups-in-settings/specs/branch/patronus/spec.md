## MODIFIED Requirements

### Requirement: Safe Push When Approved: Another team's approval is the user's call

A branch whose missing approvals are of a group the user didn't name MUST keep rows 7 to 10; "⋯ › Patronus › Safe Push
When Approved" marks its pull request anyway (`any`), and its toast MUST offer "Always for <group>", which names those
groups (`domain_policy::armed::always_for`). A mark of the user's groups whose change needs another group since starts
nothing (`domain_policy::armed::scope_holds`).

#### Scenario: The opt-in
- **GIVEN** another team must approve
- **WHEN** the user picks "⋯ › Patronus › Safe Push When Approved"
- **THEN** the pull request opens marked `any`, and the row waits for the approval
  [@test] tests/e2e/patronus/safe-push-when-approved.spec.ts (`should leave another team's approval to the user, arm it from Patronus › Safe Push When Approved, and name the group by Always for of its toast`)
  [@test] crates/domain-policy/src/armed_test.rs (`a_mark_of_the_user_s_groups_holds_for_a_group_the_user_did_not_name_an_opt_in_never`)

#### Scenario: Always for
- **GIVEN** the user named Air Plugin, and IJPL Code Platform must approve two branches
- **WHEN** the user marks one by the opt-in and clicks "Always for IJPL Code Platform" of its toast
- **THEN** `branchdeck.autoSafePushGroups` of the repository is "Air Plugin, IJPL Code Platform", the user's groups
  first, and the toast says "IJPL Code Platform starts Safe Push by itself"
- **AND** the row of the other branch is Safe Push When Approved, as each row of those groups
  [@test] tests/e2e/patronus/safe-push-when-approved.spec.ts (`should leave another team's approval to the user, arm it from Patronus › Safe Push When Approved, and name the group by Always for of its toast`)
  [@test] crates/domain-policy/src/land_test.rs (`a_safe_push_when_approved_marks_the_pull_request_until_patronus_says_approved`)
  [@test] src/presenters/outcome.test.ts (`says the mark it made, and the groups an opt-in waits for that the user didn't name, which Always for names`)
