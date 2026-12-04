## MODIFIED Requirements

### Requirement: Refusals: A rewrite waits while a live holder of the repository lock lives

The unapply, the reapply and their undo MUST run under the repository lock: while another process holds it (an agent's
`brd pick --follow`, `brd`) or the app's own push, the app's wait as long as the holder lives, their surface saying
whom for with Stop Waiting (`cancel_operation` of the operation), which ends the wait with nothing changed and keeps the
confirmation of an unapply for the next press.

#### Scenario: Another process holds the lock
- **WHEN** another process holds the repository lock (an agent's `brd pick --follow`, `brd`), or the app's own push
- **THEN** the unapply, the reapply or their undo of the app waits as long as the holder lives
- **AND** its surface (the confirmation, the "⋯" of the row) says whom for, with Stop Waiting
  [@test] crates/operations/src/rewrite_test.rs (`a_rewrite_waits_while_the_holder_of_the_lock_lives_and_stops_when_told`)
  [@test] src/lib/rewrite-run.test.ts (`shows whom a rewrite of the engine waits for and stops the wait by its operation`)
  [@test] crates/sync-core/src/repository_lock_test.rs (`a_rewrite_of_the_app_waits_while_a_live_holder_holds_the_lock_and_runs_after`)

#### Scenario: Stop Waiting
- **WHEN** the user chooses Stop Waiting (`cancel_operation` of the operation)
- **THEN** the wait ends with nothing changed
  [@test] crates/sync-core/src/repository_lock_test.rs (`a_rewrite_of_the_app_ends_its_wait_when_stopped_and_refuses_an_unnamed_holder`)

#### Scenario: Stop Waiting keeps the confirmation
- **GIVEN** an unapply started from its confirmation waits for the lock, its progress row in place of the confirmation
- **WHEN** the user stops the wait with Stop Waiting
- **THEN** the confirmation comes again with Unapply Branch focused
- **AND** Enter unapplies once the holder let go
  [@test] tests/e2e/repository/repository-lock.spec.ts (`should keep the confirmation of an unapply whose wait for the lock Stop Waiting stopped, the keys on Unapply Branch, and unapply on the next press`)
  [@test] src/stores/inline-row-action.test.ts (`keeps the form of a run whose wait for the repository lock the user stopped, and closes it after a failure or once done`)
