## MODIFIED Requirements

### Requirement: The readiness store: Nothing is asked while Patronus doesn't answer

While Patronus doesn't answer for the repository (not logged in, failing), nothing MUST be asked: the subjects a window
asks for are `unavailable` with why, so a click never waits for an answer that can't come. Once Patronus answers again,
an answer kept of the ask a subject has now MUST be fresh again, as nothing asks it again, and one whose ask moved
meanwhile MUST be asked.

#### Scenario: Patronus not logged in
- **WHEN** Patronus doesn't answer for the repository
- **THEN** a subject the window needs is `unavailable` with why
  [@test] crates/repository-model/src/readiness_facts_test.rs (`a_needed_subject_is_unavailable_while_patronus_does_not_answer_for_the_repository`)

#### Scenario: Patronus answers again after an outage
- **WHEN** the network to Patronus breaks off and comes back while the row of auth shows Safe Push
- **THEN** the answer of the same tip, start and reviews is fresh again and Safe Push is enabled, with nothing asked
- **AND** a subject whose ask moved meanwhile (a new review) waits for the answer of the new ask, which is asked
  [@test] crates/repository-model/src/readiness_facts_test.rs (`an_answer_kept_through_an_outage_of_patronus_is_fresh_again_and_one_of_an_ask_that_moved_is_asked`)
  [@test] crates/repository-model/src/facts_test.rs (`a_service_that_answers_again_makes_the_answer_of_the_same_inputs_fresh_and_of_other_inputs_stale`)
