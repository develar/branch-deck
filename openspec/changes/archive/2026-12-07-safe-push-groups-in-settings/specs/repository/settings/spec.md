## MODIFIED Requirements

### Requirement: Keys: Escape closes the window, after the typing of a field and an open popover

Escape SHALL close the window, as in every sub-window; in a field with typing it MUST save the typing first, as the
close of the window does (`saveBeforeClose`), so no typing is lost to the key the footer names, and typing the backend
would refuse MUST keep the window open with what is wrong under the field; in an open popover it MUST close the popover
only (Base UI prevents the event).

#### Scenario: Escape in a field with typing
- **GIVEN** a field of Settings holds valid typing
- **WHEN** the user presses Escape
- **THEN** the typing is saved and the window closes
  [@test] tests/e2e/settings/settings.spec.ts (`should close on Escape and save the typing of a field first, staying for typing the backend would refuse`)

#### Scenario: Escape in a field with typing the backend would refuse
- **GIVEN** a field of Settings holds typing the backend would refuse ("jane doe" as the branch prefix)
- **WHEN** the user presses Escape
- **THEN** the window stays with the typing and what is wrong with it
  [@test] tests/e2e/settings/settings.spec.ts (`should close on Escape and save the typing of a field first, staying for typing the backend would refuse`)

#### Scenario: Escape in an open popover
- **GIVEN** a menu of Settings is open, the Whitespace menu of Diffs
- **WHEN** the user presses Escape
- **THEN** it closes the menu only, not the window (Base UI prevents the event)
  [@test] tests/e2e/settings/settings.spec.ts (`should set every diff from Diffs, the Whitespace menu naming its choice`)

#### Scenario: Escape in an open popover of another sub-window
- **GIVEN** the form of Request Changes of the review window is open
- **WHEN** the user presses Escape
- **THEN** it closes the form only, not the window, as in every sub-window
  [@test] tests/e2e/review-requests/review-requests.spec.ts (`should request changes with a comment whose letters are no keys of the review, and keep the draft for the pull request`)

### Requirement: Scope: A switch writes at once, a field on Enter and when it is left

A switch or a button MUST write at once; a field on Enter, when it is left, when the window loses the focus (the user
went back to the main window with Settings open) and when the window closes, Escape included; never on a key.

#### Scenario: Typing into a field
- **WHEN** the user types into a field
- **THEN** nothing is written on a key
- **AND** the typing is written on Enter, when the field is left, or on Escape, which closes the window
  [@test] tests/e2e/onboarding/onboarding.spec.ts (`changes the prefix in Settings on Enter, when the field is left or on Escape, not on every key`)

#### Scenario: The window loses the focus
- **GIVEN** a field of Settings holds valid typing and the focus
- **WHEN** the window loses the focus
- **THEN** the typing is written, the window staying
  [@test] tests/e2e/settings/settings.spec.ts (`should save the typing of a field as the window loses the focus, the window staying`)

#### Scenario: A switch or a button
- **WHEN** the user turns a switch or clicks a button of a value
- **THEN** it is written at once

### Requirement: Landing: Safe Push When Approved names the groups whose approval starts a Safe Push

"Safe Push When Approved" SHALL be on both tabs: "Start by itself once approved by", the code-owner groups
comma-separated as Patronus names them (`branchdeck.autoSafePushGroups`), empty by default ("Nobody", never an example
group). Under it the page MUST offer the groups Patronus names for the user's branches that the field doesn't name
(`get_review_groups`), each a button that adds it and writes at once. A write MUST sync: the next step reads it.

#### Scenario: The groups written and read
- **WHEN** the groups are written
- **THEN** they are one line, each trimmed, and the config of an operation reads them; an empty list unsets it
  [@test] crates/sync-core/src/repository_config_test.rs (`the_groups_whose_approval_starts_a_safe_push_are_one_line_and_the_snapshot_reads_them`)

#### Scenario: The groups Patronus names
- **GIVEN** Patronus names IJPL Code Platform missing for a branch in an open session of the repository
  (`Sessions::review_groups`), and the field is empty ("Nobody")
- **WHEN** the user clicks "Add IJPL Code Platform"
- **THEN** the field holds IJPL Code Platform, written at once, and the button goes
- **AND** the row of the branch is Safe Push, whose click opens the pull request marked, no form
  [@test] tests/e2e/patronus/safe-push-when-approved.spec.ts (`should offer the groups Patronus names for the branches in Settings, whose click names one, after which Safe Push opens the pull request marked without a form`)
  [@test] crates/repository-model/src/readiness_facts_test.rs (`the_groups_of_the_answers_of_the_users_subjects_are_named_once`)
