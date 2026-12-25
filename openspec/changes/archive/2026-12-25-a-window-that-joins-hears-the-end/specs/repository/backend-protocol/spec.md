## MODIFIED Requirements

### Requirement: Channel: The end of a session ends the subscription

The host MUST tell `x-branch-deck/subscriptionEnded {channel, window, reason}` when the session of a channel goes away
(`sessionClosed`) or the channel closes (`closed`); a client SHALL read a reason it does not know as `closed` and may
subscribe again. A window whose subscribe is still being answered MUST hear it after its answer.

#### Scenario: The repository is deleted
- **WHEN** the session of a subscribed repository closes because its repository is gone
- **THEN** each subscribed window gets `subscriptionEnded` with `sessionClosed`, and no action of the channel after it
  [@test] crates/backend-host/src/corpus_test.rs (`the_repository_channel_corpus_runs`)

#### Scenario: The session closes while a window subscribes
- **WHEN** the session of a repository closes after a window joined it and before the answer of its `subscribe`
- **THEN** the window gets the answer, then `subscriptionEnded` with `sessionClosed`
  [@test] crates/backend-host/src/channel_test.rs (`a_session_that_closes_while_a_window_joins_ends_the_window_after_its_answer`)
