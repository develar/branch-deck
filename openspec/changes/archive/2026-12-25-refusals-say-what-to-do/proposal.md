# Proposal

## Why

An agent reads the error it gets and seldom a help first. Yet what a refusal asks for stood in 10 to 26 KB of help, which
some harnesses cut in the middle, while the error itself named only the cause: of the 26 codes agents met in two months of
sessions, three came with `next_steps`. In the same way the rules of a place (`brd workspace`) were in the skill for every
place and setting at once.

## What Changes

- Every error object, and each `refusals[]` of a dry run, has `advice`: what to do now in one or two plain sentences,
  from one exhaustive match over the codes. A flag that only the user allows stands in a sentence with the user.
- `invalid_arguments` names the `--help` of the command that ran.
- `brd workspace` has `rules`: short sentences for what is on in this place, and nothing about what is off.
- No help has to name every refusal any more.

Capabilities: `cli/agent-cli`, `cli/workspace`.
