# Tasks

- [x] `branchdeck.hostJobserver` in `LeaseConfig`
- [x] `host_agent::jobserver`: the generation, its tokens, the link, the removal of the generation before
- [x] `serve` starts it and keeps it open for its life, its line in the log
- [x] The tests: the tokens of a generation, a restart and an old build, no key and too many tokens
- [x] `docs/design/host-runs.md`
- [x] The refill of a generation that killed builds left short (`Jobserver::watch`, once a minute in `serve`); the link goes on a failed start; at most 4096 tokens
