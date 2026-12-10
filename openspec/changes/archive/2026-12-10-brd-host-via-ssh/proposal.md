# Proposal

## Why

Some networks reset TLS on the port of the agent, 7742, while ssh to the same host works. A client there reaches no
agent, and its users keep `ssh -L` tunnels by hand, which a dead tunnel or a new machine breaks without a word.

## What Changes

- A host file may say `"via": "ssh"`. Each connection to that host then goes through `ssh -W 127.0.0.1:<port>
  <alias>`, with the ssh options of `setup`, and TLS with the pinned certificates runs over the stdin and stdout of
  ssh, as it does through the relay of `nc`. The agent keeps its pins and its allow list.
- Such a connection tries no cached address and no lookup, and leaves the host file as it is. A failure is
  `unreachable` and names what ssh said.
- `brd-host setup <alias> --via ssh|tcp` writes the field. A later `setup` without `--via` keeps the field of the host
  file there is.
- A host file without the field is a host over TCP, and the client writes a host over TCP without the field.

Capabilities: `cli/host`.
