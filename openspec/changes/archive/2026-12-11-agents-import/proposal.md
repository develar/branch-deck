# Proposal

## Why

The lead's workers of today run under the scripts, their sessions in `NAME.session`, their transcripts in
`NAME.jsonl`, their earlier generations in `NAME.genN.*`. A move to `brd agents` must not restart them: a restart
loses the run in flight, and a new session loses the context.

## What Changes

- `brd agents import --from DIR [NAMES…]` adopts the agents of a directory of the scripts: the session id, the
  transcript where it is, the earlier generations, the checkout from the last init record of the transcript, the
  effort and the model of the last start line of the log. Nothing of DIR changes; an agent imported before is skipped.
- A run in flight (the last `=== ` line of its log is a start) is adopted: its supervisor records its end when the log
  gets its end line, and runs the queued prompts after it.

Capabilities: `cli/agents`.
