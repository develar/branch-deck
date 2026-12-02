# Proposal

## Why

On 2026-12-02 the Safe Push of the whole air-fast-lane-slow stack was refused: "7024ab38 of air-rust-watch declares
again textsOf, still used at AirIdeClaudeSessionUsage.kt:135; bc200a74 of air-agent-stores-rust changes that use", with
"Safe Push Whole Stack" as its fix, the very start the user was in, and only Start Anyway left. Both `textsOf` were
`private` top-level Kotlin functions of two files: each is seen in its own file only, and kotlinc 2.5 compiles them
(a private one beside a public one is "conflicting overloads"). And the commit that changed the use landed in that
same start, so the tree the robot builds had the fix anyway.

## What Changes

- A private Kotlin top-level function or property beside a private one of the key in another file of the package is
  no `duplicate_declaration`; beside one another file can see it still is, and a private type still is.
- The landing gate refuses no dangling reference whose fixing commit lands in the same start (a branch built on the
  one that dangles, in a whole stack or the start of a branch above it); the start of the branch alone still is.

Capabilities: `cli/agent-cli`, `branch/patronus`.
