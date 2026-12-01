# Proposal

## Why

The start of a robot (`ROBOT_WEB_UI`) finds the repository by its alias, not by its URL. Branch Deck named a Space
repository by `https://git.jetbrains.team/ij/ultimate.git`, so Patronus answered
`404 Repository https://git.jetbrains.team/ij/ultimate.git is not found`, and no Safe Push started.

## What Changes

- The requests of Patronus name a repository on Space by its alias (`ultimate`), as before the move to GitHub.
- A repository on github.com stays named by its URL (`https://github.com/<owner>/<name>.git`).

Capabilities: `branch/patronus`.
