# Proposal

## Why

Patronus turned on `robot.list.merge.profile.enabled` and `robot.progress.enabled` in production (`config/prod`,
2026-12-01): the robot list names the merge profile of each robot, and the progress of a robot is one request. The
switch "New Patronus API" of Settings → Landing, off by default, kept the old requests that Patronus no longer needs.

## What Changes

- The switch "New Patronus API" (`appSettings.patronusNewApi`) is gone from Settings, the settings file, the bindings
  and `brd`; a settings file of before loses the field on its load.
- The robot list always names the profile Patronus put on a robot (`mergeProfile`), the default of a start; the start
  options no longer read the last robot nor name a default (`PatronusStartOptions.defaultProfileId` is gone):
  `domain_policy::land::default_profile` takes the profile of the last robot; the page no longer reads the details
  of the last robot for its profile (`readLastRobotProfile`).

Capabilities: `branch/patronus`, `repository/settings`, `cli/agent-cli`.
