# Proposal

## Why

On 2026-11-30 and 2026-12-01 the follows of 13 runs on the Studio went 120 s without a heartbeat and the clients said `the agent on studio did not answer in time; following the run … again`. The agent answered `Runs`, `Slots`, `Cancel`, `Forget` and the start of a run on a worker of its runtime, and `Runs` reads every kept run; each `brd-host wait` asks it every 5 s. A read of the disk that a loaded host holds holds every task of its worker, the heartbeat of a follow among them.

## What Changes

- Every request that reads or writes the disk answers on the blocking pool with heartbeats meanwhile (`Agent::off_worker`): `Runs`, `Slots`, `Cancel`, `Forget`, `Withdraw`, the start of a run, the open of the log of a follow, the stage of a fetch and each read of its files (`Channel::queue_chunk`, `Channel::end_stream`).
- The process tests can hold a `Runs` (`BD_HOST_TEST_RUNS_HOLD`) and run the agent on one worker (`BD_HOST_TEST_WORKERS`).

Capabilities: `cli/host`.
