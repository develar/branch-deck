# Tasks

- [x] `CleanProof::daemon` records the socket of the fsmonitor daemon; `CleanProof::daemon_verdict` refuses a daemon that stopped or started anew (`git_ops::lease_slot::fsmonitor_daemon_runs`)
- [x] `GetStep::WarmIndex`: one `status` that writes the index after a checkout of every file and the seed
- [x] Tests: the daemon cases of the proof, the steps and the processes of a new slot by a full checkout
- [x] `docs/design/git-operations.md`: the clean proof and the get name the daemon and the `status` after a full checkout
