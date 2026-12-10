# Proposal

## Why

On a Linux host the agent runs only by hand: `setup --agent` starts nothing and answers `"launchd": "none"`, and
`upgrade` refuses every host that is not macOS. A Linux host then needs a `brd-host serve` in a terminal multiplexer,
and a new build needs ssh.

## What Changes

- The service manager of a host is a type of its own (`host_agent::service`): launchd on macOS, systemd on a Linux that
  booted with it. The text of each definition, its parse and the calls of `launchctl`, `systemctl` and `loginctl` do
  not depend on the platform of the build, so the tests drive both managers with fake programs.
- On Linux, `setup --agent` turns on the linger of the user, writes the user unit
  `~/.config/systemd/user/brd-host.service` (`Restart=always`, `KillMode=process`, the log in
  `~/.local/state/brd-host/`), and reloads, enables and restarts it. A linger that does not turn on is a warning with
  `sudo loginctl enable-linger <user>`; the setup goes on.
- The setup line keeps `launchd` for the clients of earlier builds and adds `service` and `warning`.
- The upgrade, its check (`check --plist` takes a unit too) and its watchdog (`--systemctl`) work under systemd. The
  agent on Linux names the features `upgrade` and `systemd`; the client upgrades a Linux agent with `systemd`.
- A universal Mach-O binary is of macOS only, so `upgrade` no longer sends it to a Linux host.

Capabilities: `cli/host`.
