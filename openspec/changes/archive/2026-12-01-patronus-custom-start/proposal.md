# Proposal

## Why

Branch Deck started its robots as the web UI of Patronus does (`ROBOT_WEB_UI`). The team of Patronus asks a client to
start `CUSTOM` instead (merge request 239935 of Patronus): the type of a start by automation, which takes a repository
by its alias or its URL, the delete policy of the source branch and the Space merge request of the review check, as
`ROBOT_WEB_UI` does. Its `robotName` is mandatory; the web UI names its robot by the source branch, and Branch Deck
does the same. `SAFE_PUSH` stays unfit: it deletes the source branch after each robot and takes no merge request.

## What Changes

- `POST /robots` starts a `CUSTOM` robot, named by its source branch without `refs/heads/`
  (`user/virtual/IJPL-1`); the branch, the delete policy `NEVER`, the mode, the profile and `spaceReview` are as before.
- A restart, a cancel and the reading of robots do not change: Patronus treats them alike for every type.

Capabilities: `branch/patronus`.
