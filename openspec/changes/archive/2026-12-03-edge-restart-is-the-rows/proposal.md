# Proposal

## Why

The row of `air-unused-cleanup` offered "Restart air-agent-stores-rust", the branch it needs, and its click said
"Cannot restart the Safe Push: Its Safe Push waits for approvals, which a restart would fail on again". The robot of
`air-agent-stores-rust` had failed for the approvals of its code owners, and its own row said "Create Pull Request…":
the edge decided the restart by the status of the robot and the restarts of the view, the row by rows 2 and 3 of the
next step, the robot's action by the approvals its step waits for. Three decisions of one question; the fix of
2026-12-03-edge-restart-offered aligned one fact of them, not the decision.

## What Changes

- One decision of "a restart helps now": `domain_policy::next_step::offered_restart`, rows 2 and 3 with nothing
  holding the start back. An edge is `NeededFailed` only while the row of the branch it needs offers that restart (a
  pre-pass of `next_steps` decides the step of each candidate branch as its row does, no edge restarting anything);
  the landing plan and `brd plan` read the final steps by the same function. Otherwise the edge is `Open`: "Needs
  <branch>", whose start says what holds that branch.
- "Restart after <branch>" (`AfterLanding.restart`) offers the restart its row would offer without the need, never one
  of a robot that failed for the approvals the branch still lacks.
- `repository_model::restart_check` (a dev-dependency feature) checks that every restart a row or an edge offers is
  enabled in the actions of its robot; the derive tests and the scenario table assert it for every case.
- The refusal of a restart that waits for approvals names the branch: "auth still lacks approvals, which a restart
  would fail on again".

Capabilities: `branch/landing-plan`, `branch/patronus`.
