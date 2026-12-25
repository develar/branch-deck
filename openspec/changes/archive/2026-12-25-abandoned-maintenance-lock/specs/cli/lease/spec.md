## ADDED Requirements

### Requirement: Return: A maintenance lock that a killed run left does not turn the maintenance off

Before a return, a give-back or an ingest starts git's maintenance, it MUST remove an `objects/maintenance.lock` older
than 24 h that no process owns (none has it open, no `git maintenance` and no `git gc` runs), as git's own run finds it,
does nothing and exits with 0. Every other lock MUST stay, and then no maintenance is started or told as started.

#### Scenario: The lock of a killed run
- **WHEN** the lock is older than 24 h and no process owns it
- **THEN** it is removed (`maintenance_lock` has the state `removed`), and the maintenance starts
  [@test] crates/git-ops/src/deferred_maintenance_test.rs (`a_maintenance_lock_older_than_a_day_that_no_process_owns_goes_and_the_maintenance_starts`)

#### Scenario: The lock of a run that goes on
- **WHEN** the lock is younger than 24 h
- **THEN** it stays, no other maintenance starts, and `maintenance_lock` is not set
  [@test] crates/git-ops/src/deferred_maintenance_test.rs (`a_maintenance_lock_younger_than_a_day_stays_and_nothing_starts`)

### Requirement: Return: An old maintenance lock is named

The return MUST name a maintenance lock older than 24 h in `maintenance_lock` (`path`, `age_s`, and `state`: `removed`,
`kept`, or `unchecked` where the processes can't be told), and the supervisor of a run of `brd-host` MUST log it.

#### Scenario: An old lock that a process may own
- **WHEN** the lock is older than 24 h and a process has it open, or a git maintenance of any repository runs
- **THEN** it stays (`kept`), and no maintenance starts
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_names_an_old_maintenance_lock_and_starts_none_while_a_maintenance_may_own_it`)
  [@test] crates/git-ops/src/deferred_maintenance_test.rs (`an_open_maintenance_lock_is_owned`)

#### Scenario: The processes can't be told
- **WHEN** the system tells no list of the processes (Windows, a sandbox)
- **THEN** the lock stays (`unchecked`), and no maintenance starts
  [@test] crates/git-ops/src/deferred_maintenance_test.rs (`an_old_maintenance_lock_that_a_process_owns_or_that_can_not_be_checked_stays`)
