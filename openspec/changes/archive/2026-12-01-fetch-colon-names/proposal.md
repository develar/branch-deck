# Proposal

## Why

The client of a fetch skipped every path with a `:` in a part, which the spec does not ask for. The trace of
`pnpm perf:test-processes` names a directory per test (`sync_core::push_test::a_push`), so 151,635 of its 156,667
files did not come from the Studio. A `:` is a character of a name on macOS and Linux; only on Windows it names a
drive (`c:x`) or a stream of NTFS (`a.log:x`).

## What Changes

- A fetched path keeps a `:` in its parts as a character of a name; a client on Windows skips it, as it skips `\`.

Capabilities: `cli/host`.
