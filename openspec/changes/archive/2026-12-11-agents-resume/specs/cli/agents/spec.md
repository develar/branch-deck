## ADDED Requirements

### Requirement: resume: A prompt runs now on an idle agent, else after the prompts queued before it

`brd agents resume NAME --prompt FILE` MUST copy the text of the file into the queue of the agent and start its
supervisor when none runs; the answer MUST say `started` when the agent was idle with an empty queue, else `queued`
with the number of runs ahead of it. A missing or empty prompt file MUST refuse with `invalid_arguments`, an unknown
agent with `unknown_agent`.

#### Scenario: A resume of an idle agent runs at once
- **WHEN** `brd agents resume w1 --prompt p.md` runs on an idle agent
- **THEN** the answer says `started`, and the next run of w1 runs the text of p.md in its session
  [@test] crates/bd-agents/src/resume_test.rs (`a_resume_of_an_idle_agent_runs_at_once_in_its_session`)

#### Scenario: Two resumes of a busy agent run in their order
- **WHEN** two resumes come while a run of w1 goes on
- **THEN** they answer `queued` with 1 and 2 runs ahead, and run one after the other in that order after it
  [@test] crates/bd-agents/src/resume_test.rs (`two_resumes_of_a_busy_agent_run_in_their_order_after_it`)

#### Scenario: A resume of an unknown agent or of an empty prompt
- **WHEN** a resume names no agent, or a prompt file that is empty
- **THEN** it refuses with `unknown_agent` or `invalid_arguments`, and queues nothing
  [@test] crates/bd-agents/src/resume_test.rs (`a_resume_of_an_unknown_agent_or_of_an_empty_prompt_is_refused`)

#### Scenario: The text is the one of the resume
- **WHEN** the prompt file changes after the resume, before its run
- **THEN** the run gets the text the file had at the resume
  [@test] crates/bd-agents/src/resume_test.rs (`the_text_of_a_queued_prompt_is_the_one_of_its_resume`)

### Requirement: resume: The supervisor takes the queue as it ends a run, and no process waits for it

The prompts of the queue MUST run in the order of their resumes, each started by the supervisor as it ends the run
before it; no process MUST sleep or poll for a queued prompt. A resume that finds no supervisor MUST start one, and a
supervisor that found the queue empty MUST look at it again after it released its lock.

#### Scenario: A resume as the supervisor leaves
- **WHEN** a resume queues its prompt while the supervisor of the agent releases its lock after an empty look
- **THEN** the prompt runs, by the supervisor that the resume started or by the look of the leaving one
  [@test] crates/bd-agents/src/resume_test.rs (`a_resume_as_the_supervisor_leaves_runs_by_its_look_after_the_release`)

### Requirement: resume: The effort and the model of a resume apply to its run

`--effort` and `--model` of a resume MUST apply to its run only; a run without them MUST take those of the agent.

#### Scenario: A run of another model
- **WHEN** a resume passes `--model m2 --effort low`, and the next one passes neither
- **THEN** its run passes `--model m2 --effort low` to claude, and the next one those of the spawn
  [@test] crates/bd-agents/src/resume_test.rs (`the_effort_and_the_model_of_a_resume_apply_to_its_run_only`)
