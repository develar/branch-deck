# Proposal

## Why

An agent cut a lease from its lease with `--at origin/main`, was told to use `brd lease follow` instead of a rebase, and
got `no_home_branch`: the HEAD of a lease is detached, so the new one knew no branch to follow or to land on. The advice
was to ask the user, at night.

## What Changes

- A lease cut from a lease takes the home of the first one.
- Not when it holds unlanded commits of the first: its pick would land the work of another session. The refusal then
  names the two commands that land both.
- The advice of `no_home_branch` leads to the command of `message`.

Capabilities: `cli/lease`.
