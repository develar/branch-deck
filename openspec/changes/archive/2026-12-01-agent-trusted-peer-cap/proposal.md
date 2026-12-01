# Proposal

## Why

Every agent of one machine of the user reaches the host from one address, and on 2026-12-01 some 20 agents of the Mac each opened a connection for each poll of `brd-host wait`, every 5 s: the cap of 8 handshakes of one address closed 13 of their connections in one minute.

## What Changes

- An address whose client passed a handshake, a client of the allow list, gets 64 handshakes at a time for an hour from its last one that passed (`MAX_HANDSHAKES_PER_TRUSTED_PEER`, `TRUSTED_FOR`); another address keeps 8, and the total stays 128.

Capabilities: `cli/host`.
