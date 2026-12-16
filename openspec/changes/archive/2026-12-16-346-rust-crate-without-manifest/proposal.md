# Proposal

## Why

#346: `brd plan` showed a build edge from `air-teamcity-gates` to `dist-tools-binary` by the name `check` alone. The
first branch deletes `markers.rs` of `community/tools/code-gates`, a crate Bazel builds without a `Cargo.toml`, with
its `pub(crate) fn check`; the second moves the class file check of `build/dist-tools/bins/dist` into another crate,
with the calls of its own `check`. The crate of the removed item was not known, so the dangling-reference check
searched every Rust file: the old files of `dist` in the tree of the first branch, which HEAD lacks, were taken for
uses, and the commit that moves them for their fix. The issue read the edge as a Kotlin call joined to a Rust `fn`; the
Kotlin files had no part in it.

## What Changes

- A Rust file of no known manifest is in the crate of the directory above its `src`, named by that directory (`-` as
  `_`), as Bazel names a crate by its target: a removed item of such a crate is searched in another crate only through
  its crate, a `pub(crate)` one not at all.
- Every file of the language is still searched where no crate is known: the symbols off or `report`, a path outside a
  `src` of no manifest.

Capabilities: `commit/symbol-dependencies`.
