## MODIFIED Requirements

### Requirement: The link: The handshakes of the agent have a deadline and a cap

A TLS handshake MUST have 3 s in all. The agent MUST take at most 128 handshakes at a time, 8 of one peer address, and
64 of an address whose client passed a handshake in the last hour.

#### Scenario: A slow handshake and a socket over the cap
- **WHEN** a handshake takes longer than 3 s, or a socket comes over the cap
- **THEN** the handshake is cut at the deadline, and the socket over the cap closes at once
  [@test] crates/host-agent/tests/serve/link.rs (`a_slow_handshake_is_cut_at_the_deadline_and_a_socket_over_the_cap_closes_at_once`)
  [@test] crates/host-agent/src/serve_test.rs (`a_peer_gets_its_own_cap_of_handshakes_within_the_total_cap`)

#### Scenario: The machine of the user
- **WHEN** a client of the allow list passed a handshake from an address, as each agent of one machine of the user does
  from its one address
- **THEN** that address gets 64 handshakes at a time for an hour from its last one that passed, and an address whose
  client never passed one keeps 8
  [@test] crates/host-agent/src/serve_test.rs (`an_address_whose_client_passed_a_handshake_gets_the_cap_of_a_trusted_peer_for_an_hour`)
