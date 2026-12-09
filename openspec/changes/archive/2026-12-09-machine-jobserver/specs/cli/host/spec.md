## ADDED Requirements

### Requirement: serve: The jobserver of the machine

With `branchdeck.hostJobserver` naming a count of tokens (at most 4096), `serve` MUST keep a FIFO of that many tokens
open and point `~/.cache/brd-host/jobserver` at it once its tokens are in, a new FIFO, `jobserver.<pid>.<n>`, per
`serve` and per refill, removing the path of the one before; a build that opened an older one MUST keep its tokens
there. Without the key, and when the start fails, the link and the FIFO it named MUST go.

#### Scenario: The tokens of the machine
- **WHEN** `serve` starts with `branchdeck.hostJobserver` 4
- **THEN** a client of `~/.cache/brd-host/jobserver` takes 4 tokens and then would wait, and a token it gives back is
  there for the next client
  [@test] crates/host-agent/src/jobserver_test.rs (`the_link_names_a_generation_with_its_tokens`)

#### Scenario: A restart while a build holds a token
- **GIVEN** a build that holds a token of the jobserver
- **WHEN** `serve` starts again
- **THEN** the link names a new FIFO with its own tokens, the path of the old one goes, and the build gives its token
  back to the old one
  [@test] crates/host-agent/src/jobserver_test.rs (`a_restart_makes_a_new_generation_and_an_old_build_keeps_its_own`)

#### Scenario: No key, a failed start, and too many tokens
- **WHEN** `serve` starts without the key, or its generation cannot be made, or the key names more than 4096 tokens
- **THEN** without the key or on the failure the link and the FIFO it named go, so no client names a pool that nobody
  keeps; more than 4096 tokens are 4096
  [@test] crates/host-agent/src/jobserver_test.rs (`no_key_and_a_failed_start_remove_the_link`)

### Requirement: serve: The jobserver makes again the tokens that killed builds held

Once a minute `serve` MUST count the tokens in its FIFO of the jobserver, read and written back at once: after 3 checks
in a row with tokens out while the whole host was busy with fewer cores than the tokens out over its last 30 s, it MUST
make a new generation with all the tokens and point the link at it.

#### Scenario: A build killed while it holds tokens
- **GIVEN** a jobserver of 4 tokens and a client that took 3 and was killed
- **WHEN** 3 checks in a row find 3 tokens out and the host busy with 2.5 cores
- **THEN** the link names a new generation with 4 tokens, and the path of the short one goes; a check that finds the
  host busy with as many cores as the tokens out, or without a sample of the host, starts the count again
  [@test] crates/host-agent/src/jobserver_test.rs (`tokens_a_killed_client_held_come_back_in_a_new_generation`)
