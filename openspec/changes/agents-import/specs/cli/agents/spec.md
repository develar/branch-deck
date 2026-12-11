## ADDED Requirements

### Requirement: import: The agents of a directory of the scripts are adopted with their sessions

`brd agents import --from DIR [NAMES…]` MUST make an agent of each `NAME.session` of DIR with its `NAME.jsonl` (the
names given, else all): its session id, its transcript kept at its path, each `NAME.gen<N>.session` and `.jsonl` as
generation N, the checkout of the last `system/init` record of the transcript, and the effort and model of the last
start line of `NAME.log`. It MUST change nothing in DIR and skip an agent imported before.

#### Scenario: The import of an idle agent with an earlier generation
- **WHEN** DIR holds `w1.session`, `w1.jsonl`, `w1.gen1.session`, `w1.gen1.jsonl` and a log whose last line is an end
- **THEN** w1 is imported idle in generation 2 with the session id of `w1.session` and the transcript `DIR/w1.jsonl`
- **AND** a resume of w1 runs `--resume <that id>` in the checkout of the transcript

#### Scenario: A second import
- **WHEN** the import runs again
- **THEN** it skips w1 and says it was imported before

### Requirement: import: A run in flight is adopted and ended when its log says so

When the last `=== ` line of `NAME.log` is a start, the import MUST record that run as adopted and start the supervisor,
which MUST record its end once the log gets its `end` line (its exit from a `claude exit N` line after the start, else
0; its result from the transcript), then run the prompts queued meanwhile.

#### Scenario: The end of an adopted run
- **WHEN** w1 is imported while its script runs, a resume is queued, and then the script writes its end line
- **THEN** the adopted run ends with the result of the transcript, a wait reports it, and the queued prompt runs next
