# Proposal

## Why

The start of a robot (`ROBOT_WEB_UI`) finds the repository only by its alias. For an `origin` on github.com Branch Deck
named the repository by its URL, so the start answered `404 Repository https://github.com/JetBrains/ultimate.git is not
found`. The start of `SAFE_PUSH` takes a URL, but Patronus then deletes the source branch after each robot and takes no
merge request of Space.

## What Changes

- The requests of Patronus name a repository on github.com by its alias, the name of the repository (`ultimate`), as
  one on Space.

Capabilities: `branch/patronus`, `branch/landing-routes`.
