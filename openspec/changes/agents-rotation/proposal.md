# Proposal

## Why

The context of a headless session grows without bound: sessions reached 920k tokens, and their turns grew slow and
costly. The launcher rotates a session past 450k tokens: it resumes the old session once to write a handoff, then
starts a fresh one with it; that logic lives in a script that broke while it ran.

## What Changes

- Past the threshold of the agent (`--rotate-at`, 450000 tokens by default) the supervisor runs a handoff run in the
  old session before the next prompt: the text of the handoff request (`--handoff-request FILE`, else the built-in text
  of `handoff-request.md`) with `@HANDOFF@` replaced by `gen<g>.handoff.md` of the agent.
- A handoff written: the generation is kept (its session id and transcript), a fresh session starts, and the prompt
  comes after the text that names the handoff and the old transcript.
- No handoff written: the old session runs the prompt, and the record, the log, `wait` and `status` say that the
  rotation kept it.

Capabilities: `cli/agents`.
