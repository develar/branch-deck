# Tasks

- [x] The facts of an agent from its records and the end of its transcript; the lease by holder; the host runs
- [x] `brd agents status` as lines and `--json`, the load line
- [x] `brd agents stop`: the queue, the signals, the wait for the end, `host_runs_held` and `--force`
- [x] The tests: the facts of a running and an idle agent, the lease, a stop, a refused stop
- [x] status starts the supervisor of work without one; the leases of the claudes and of every pool of the machine, the brd-host clients under its claude; unreadable run records hold a stop; the queue dropped and the run read under the lock of the agent
- [x] A claude that a stop signalled and no supervisor saw end is recorded with the signal (`runs/<n>.stop`); a stop during a handoff run leaves the continuation to the next prompt
