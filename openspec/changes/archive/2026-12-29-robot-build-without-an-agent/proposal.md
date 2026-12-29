# Proposal

## Why

A build that no agent of TeamCity can run stays in the queue for ever, and the robot with it. Nothing fails, so the
wait stays silent for hours.

## What Changes

- The wait ends when a queued build of the robot has had no compatible agent for 10 minutes.

Capabilities: `cli/robot-watch`.
