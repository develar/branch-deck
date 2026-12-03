## MODIFIED Requirements

### Requirement: Starting a Safe Push or a Dry Run: Every window shows the step of a start in the slot

The operation MUST be in the view from its admission on (`RepositoryView.operations`), so every window shows its step in
the slot, and the node of the row MUST leave the user's moves at once (`RunningMove::Starting`). The slot of a row or of
an island header MUST show a start of its subjects that runs (the branch, the whole stack it shows) whatever the step of
the row is ("Create Pull Request…" of a Safe Push without review, "Request Review…", the root's own start of a stack
that forks). Cancel MUST come beside the step of a start of this window's session until its robot starts: while it
waits (the queue, the sync, the repository lock), checks or pushes; not while it retargets or cancels the robot it
replaces, nor once its robot starts, whose own cancel stops it then. A cancel MUST make no effect after the one that
runs: a cancel during the checks cancels no robot and pushes nothing, a push that sends goes to its end and no robot
starts after it; the toast says what was done before it.

#### Scenario: The steps of a start
- **WHEN** a start runs
- **THEN** the slot shows "Checking…", "Waiting…" for another holder of the repository lock, "Pushing 45%" with the
  progress its channel tells the window that asked, "Starting…", with Cancel beside it until its robot starts
- **AND** the node of the row leaves the user's moves at once
  [@test] tests/e2e/patronus/patronus-actions.spec.ts (`should start a Safe Push from the branch menu, pushing the branch first`)
  [@test] crates/domain-policy/src/actions_test.rs (`a_start_of_this_process_offers_cancel_until_it_retargets_cancels_or_starts`)
  [@test] src/presenters/actions.test.ts (`offers Cancel of a start that runs as Rust offers it, which says what a cancel at its step leaves`)

#### Scenario: A start whose row's step is no start
- **GIVEN** the step of JIRA-456 is "Create Pull Request…"
- **WHEN** its Safe Push without review starts from the pull request dialog and its push sends
- **THEN** the slot of its row shows the start with Cancel beside it, not the step
- **AND** Cancel lets the push go to its end and starts no robot: "Canceled the Safe Push of JIRA-456 before its robot
  started", "The push stays"; the step shows again
  [@test] tests/e2e/next-step/next-step.spec.ts (`should show the steps of a start without review in the slot of its row, with its Cancel, which leaves the push and starts no robot`)

#### Scenario: Cancel while a start waits for the repository lock
- **GIVEN** the push of a Safe Push start waits for another holder of the repository lock
- **WHEN** the user chooses Cancel beside its step
- **THEN** nothing is pushed, the Safe Push starts nothing and shows no error
- **AND** the same step pushes and starts once pressed again
  [@test] tests/e2e/patronus/patronus-actions.spec.ts (`should stop the wait of a Safe Push for another holder of the repository lock with Cancel beside its step, nothing pushed or started`)

#### Scenario: What a cancel leaves
- **WHEN** the user cancels a start while it checks, while it pushes, or once its robot starts
- **THEN** while it checks no effect is made (the robot it replaces runs on, nothing is pushed); while it pushes the
  push goes to its end and no robot starts, the toast naming the robot it replaced as canceled; once its robot
  started nothing is skipped
  [@test] crates/operations/src/land_execute_test.rs (`a_start_stopped_while_it_checks_makes_no_effect_and_while_it_pushes_starts_no_robot`)
  [@test] src/presenters/outcome.test.ts (`says what a canceled start did before it stopped: nothing, or the robot it replaced canceled and the push, of any plan`)

### Requirement: Pushing into a branch whose Safe Push runs: Stop Waiting ends the wait of a push

Stop Waiting MUST end the wait of a push for another holder of the repository lock, before anything was pushed, in the
hover of the push button (the wait of a Safe Push start is ended by its Cancel). The action whose step the push is (a
review request) MUST start nothing and show no error; the same step pushes and starts once pressed again.

#### Scenario: Stop Waiting of a push
- **GIVEN** a push waits for another holder of the repository lock
- **WHEN** the user chooses Stop Waiting in the hover of the push button
- **THEN** the push answers the code `canceled`, and the info toast "Canceled the push of auth before it started" says "Nothing was pushed"
  [@test] crates/operations/src/push_test.rs (`a_push_waits_while_the_holder_of_the_lock_lives_and_stops_when_told`)
  [@test] src/lib/transfer-progress.test.ts (`offers Stop Waiting of a push only while it waits for another holder of the repository lock`)
  [@test] tests/e2e/repository/repository-lock.spec.ts (`should say whom a push waits for in the hover of its button, whose Stop Waiting pushes nothing`)

### Requirement: Pushing into a branch whose Safe Push runs: What comes beside the step leaves the button under the pointer

Cancel and the actions of a start whose answer was lost MUST come beside the Safe Push button on the side away from the
edge of its place that stands, so the button stays under the pointer that pressed it: on its left in the step track of
a row and of an island header (both stand at the end of the row) and in the footer of the preview, on its right among
the buttons of the robot details.

#### Scenario: Cancel comes beside a pressed Safe Push
- **GIVEN** the pointer that pressed the Safe Push of a row rests on its button
- **WHEN** the start begins to wait for another holder of the repository lock, then pushes, and later its robot starts
- **THEN** Cancel comes on the left of the button, stays while the push sends and goes as the robot starts, the button
  where it was and under the pointer, its hover saying whom it waits for
  [@test] tests/e2e/patronus/patronus-actions.spec.ts (`should show Cancel where the Safe Push button stays under the pointer that pressed it, its hover saying whom it waits for`)
