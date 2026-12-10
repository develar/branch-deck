# Tasks

- [x] `host_link::relay`: one child stream for `nc` and ssh (`Relay::start`), and `relay::ssh` with the stderr of ssh
- [x] `host_client::config::Via` in the host file, left out for `tcp`
- [x] `Net::ssh_channel` and `Host::connect` of a host of `"via": "ssh"`
- [x] `brd-host setup <alias> --via`, and the `via` of the host file kept by a setup without it
- [x] The tests: the fake ssh to an agent, ssh that fails, the host file without `via`, the setup with `--via`
- [x] `docs/guide/host-runs.md`, `docs/design/host-runs.md`
