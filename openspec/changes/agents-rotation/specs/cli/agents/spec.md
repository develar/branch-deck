## ADDED Requirements

### Requirement: Rotation: Past the threshold the next run first asks the old session for a handoff

Before it runs a prompt in a session whose last assistant turn had more context (input, cache read and cache creation
tokens) than the threshold of the agent (`--rotate-at`, 450000 by default), the supervisor MUST run a handoff run in
that session with effort `medium`: the text of `--handoff-request FILE`, else the built-in request, `@HANDOFF@` in it
replaced by the path of `gen<g>.handoff.md` of the agent.

#### Scenario: A context past the threshold
- **WHEN** a prompt is taken and the last turn of the session had 500000 tokens of context, the threshold 450000
- **THEN** a handoff run of kind `handoff` resumes the old session with the request naming `gen1.handoff.md`
- **AND** the prompt runs after it

#### Scenario: A context under the threshold
- **WHEN** the last turn had 100000 tokens
- **THEN** the prompt runs in the session without a handoff run

### Requirement: Rotation: A written handoff starts a fresh session that reads it

When the handoff run left `gen<g>.handoff.md` non-empty and newer than its start, the supervisor MUST keep generation
g (its session id, transcript and handoff in `agent.json`), start generation g+1 with a new session id and transcript
`gen<g+1>.jsonl`, and run the prompt there after the text that names the handoff and the old transcript.

#### Scenario: The rotation of a session
- **WHEN** the handoff run wrote its handoff
- **THEN** the prompt runs with `--session-id <new>` and a text that names `gen1.handoff.md` and `gen1.jsonl`
- **AND** `agent.json` keeps generation 1 with its session id, and the run's record names the rotation 1 to 2

### Requirement: Rotation: No handoff written keeps the old session and says so

When the handoff run wrote no handoff (missing, empty, or not newer than its start), the supervisor MUST run the prompt
in the old session, and the record of that run, the log, `wait` and `status` MUST say that the rotation kept the
session because no handoff was written.

#### Scenario: A handoff run that wrote nothing
- **WHEN** the handoff run ends without writing its file
- **THEN** the prompt resumes the old session, and its record holds `rotation.kept` with the reason
- **AND** the line of `wait` and of `status` says `rotation kept the session: no handoff written`
