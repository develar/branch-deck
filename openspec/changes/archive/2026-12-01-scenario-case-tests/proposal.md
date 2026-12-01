# Proposal

## Why

The scenario table of `crates/bd-remote/src/scenario_test.rs` ran every case of a group in one test, 26–45 s each: a
change of one case ran its whole group, a failure named the group, and the cases ran in threads of their own beside
the slots of nextest. A test per case runs one case by its name and fails by it; the specs and the docs link the
groups, which become modules of the same names, so a link names a module of tests too.

## What Changes

- A Rust test link names a function or a module of tests (`mod <name> {`), whose tests it names.

Capabilities: `cli/specs-lint`.
