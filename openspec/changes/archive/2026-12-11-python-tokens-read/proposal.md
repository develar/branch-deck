# Proposal

## Why

psi-syntax `829e50df` gives Python the tokens of ruff's tree. A reader of tokens now takes the grammar of a Python
file, so a change of it has marks and is proven as a change of another grammar. The specs still say that a change of a
Python file proves nothing and that a Python file has no run.

## What Changes

- A change of a Python file is read by its grammar: it is counted to read, and the reading does not name its file as
  not proven.
- The scenario of a pair without one grammar no longer names a Python file.

Capabilities: `commit/commit-files`, `commit/quiet-changes`.
