# Proposal

## Why

A checkout of the IntelliJ monorepo without Branch Deck has no `brd`, so its agents cannot wait for a robot.

## What Changes

- A release has `patronus-watch` for macOS, Linux and Windows, x64 and arm64, which the monorepo downloads.

Capabilities: `repository/releases`.
