# Design

The decisions that outlive the change go to `docs/design/agent-runs.md` at the archive; this file holds what the
series needs while it is open.

## The files

```
<agents dir>/                  --agents-dir, BRD_AGENTS_DIR, else ~/.branch-deck/agents
  ends.jsonl                   one line per ended run, {"name","run","ended_at"}, appended after its record
  cursors/<cursor>.json        what the waiter of <cursor> was told: the last told run of each agent
  <name>/
    agent.json                 the agent: checkout, effort, model, claude, env, rotate_at, generations;
                               replaced by a rename under agent.lock
    agent.lock                 the lock of a change of agent.json and of the queue
    supervisor.lock            the flock the live supervisor holds for its whole life
    supervisor.json            the pid of the supervisor, the run, the pid and start time of its claude
    queue/<seq>.json           a queued prompt, its text copied at the resume
    runs/<n>.json              the record of run n: written as it starts, replaced at its end
    gen<g>.jsonl               the stream-json transcript of generation g (an imported one stays where it was)
    gen<g>.handoff.md          the handoff generation g wrote
    supervisor.log             the start, end and rotation lines, and the stderr of claude
```

Every file is JSON with `"schema": 1`, read with unknown fields ignored and missing ones defaulted: a `brd` of another
version reads what this one wrote, in both directions.

## The supervisor

- `spawn` and `resume` write their prompt into the queue, then start `<program> [cli] agents supervise NAME` with
  `setsid` before the exec, stdin and stdout null, stderr to `supervisor.log`, the working directory the agent's
  checkout. `<program>` is the running binary by the path it was started from (`Environment::executable`), the app
  binary on macOS and Linux with `cli` before the command.
- The supervisor takes `supervisor.lock` with a non-blocking flock; held, it exits 0. It takes the queue in order of
  `seq`. With an empty queue it writes no state, releases the lock and looks at the queue once more: a resume that
  queued after its look started a supervisor that found the lock held, and the look after the release takes its prompt.
- After a run it starts a fresh supervisor from `<program>` and exits instead of taking the next prompt itself: the
  next run is supervised by the binary installed now.
- `claude` is a child of the supervisor in its session. Its pid and start time go to `supervisor.json`, so a stop
  signals it only while that process lives, and a supervisor that starts after a crash finds it.
- A run's end: the record first (atomic), then the line of `ends.jsonl` (one `write` of `O_APPEND`). A waiter that sees
  the line reads a whole record.

## The run of claude

`claude -p (--session-id <sid> --name <name> | --resume <sid>) [--model M] --effort E --dangerously-skip-permissions
--output-format stream-json --verbose <prompt>`, as `run-worker2.sh` ran it. A session starts with `--session-id`
until its transcript holds the `system/init` record of that id, so a first run that failed before claude made the
session starts it again. `claude` is found once, on the `PATH` of the spawn, and kept in `agent.json`.

## The tests

A fake `claude`, a shell script the tests write: it prints an init, an assistant turn with its usage and a result,
writes a handoff when asked for one, and blocks on a FIFO when the test asks it to, so no test sleeps. The supervisor
runs in a thread of the test (`Launch::InProcess`); one test of `bd-cli/tests/agents.rs` runs the real binary to prove
the detached start.
