## ADDED Requirements

### Requirement: Push: A push the remote fails for a moment goes again

A push that the remote refuses for a moment MUST go again, the same commits with the same leases, after 5 s, 15 s and
30 s, while every lease is proven to hold: a mirror of the remote failed (`Failed to update mirror repository`,
`Error fetching mirror repository`), or a ref lock failed (`LOCK_FAILURE`). The progress of the push MUST tell each
attempt.

#### Scenario: The words of a refusal
- **WHEN** the remote refuses in the words of a mirror or a ref lock that failed
- **THEN** the refusal is transient
- **AND** a refusal of a hook, a protected branch or a pack too large is not
  [@test] crates/sync-core/src/push_test.rs (`a_failure_of_a_mirror_or_a_ref_lock_is_transient_and_a_refusal_of_the_remote_is_not`)

#### Scenario: A mirror fails once
- **GIVEN** a lease that holds
- **WHEN** the mirror of the remote refuses the push once
- **THEN** the push goes again and the remote takes it on the second attempt
- **AND** the progress of the push tells the second attempt
  [@test] crates/sync-core/src/push_test.rs (`a_push_a_mirror_refuses_once_goes_again_and_is_pushed`)
  [@test] crates/sync-core/src/push_test.rs (`a_push_that_fails_once_in_the_words_of_a_mirror_goes_again_once_the_lease_is_proven`)

#### Scenario: A mirror fails every time
- **WHEN** the mirror of the remote refuses every attempt
- **THEN** the push goes four times in all, then it is an error in the words of the remote
  [@test] crates/sync-core/src/push_test.rs (`a_push_a_mirror_refuses_every_time_is_refused_after_the_last_attempt`)

#### Scenario: A hook refuses the push
- **WHEN** a hook of the remote refuses the push
- **THEN** the push goes once
  [@test] crates/sync-core/src/push_test.rs (`a_push_a_hook_refuses_goes_once`)

#### Scenario: The remote moved while the mirror failed
- **WHEN** the push fails in the words of a mirror and the remote branch moved meanwhile
- **THEN** the push does not go again, and its outcome names the moved remote
  [@test] crates/sync-core/src/push_test.rs (`a_push_that_fails_while_its_remote_moved_does_not_go_again`)
