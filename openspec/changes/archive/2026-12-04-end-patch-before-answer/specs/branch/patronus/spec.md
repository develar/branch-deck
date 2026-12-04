## ADDED Requirements

### Requirement: Starting a Safe Push or a Dry Run: A start leaves the view before its answer

A start MUST leave the view (`RepositoryView.operations`) before its caller hears its answer (`RunningGuard::finish`):
a window that hears a refused start shows no run of it any more, so a start pressed right after it is a new start,
never one the page drops as the run it still shows.

#### Scenario: S right after a refused start
- **GIVEN** Patronus refused the Safe Push of the whole air stack started from the island's ⋯
- **WHEN** S is pressed on the island header right after the refusal's toast closed
- **THEN** the popover of a new Safe Push of the whole stack opens at the header
  [@test] crates/operations/src/registry_test.rs (`an_operation_answers_once_the_patch_of_its_end_went_to_the_windows`)
  [@test] tests/e2e/stack-island/stack-island.spec.ts (`should start the whole stack from the island's ⋯ and with S on its header and on its root's row, the popover at the header`)
