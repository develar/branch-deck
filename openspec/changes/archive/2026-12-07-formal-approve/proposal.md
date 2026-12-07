# Proposal

## Why

Often a pull request needs an approval only formally: a code owner's, the one a rule of GitHub or Patronus asks for,
with no review of the changes. Approve… of a row opens the review window and waits for the fetch of the pull request,
and the approval says nothing of how formal it is.

## What Changes

- A new action of a pull request to review, **Formal Approve** (`formal-approve`), which Rust decides as Approve: the
  same blockers (closed, own, approved head) and a wait for the first sync on a frame nobody checked.
- It approves at once, with the fixed comment "Formally approved. If a review or discussion is needed, contact me in
  Slack." (`SubmitReview` with that `body`): from the menu of a row of Your Turn and Reviews on the head GitHub shows,
  without the review window; from "⋯" of the review window on the commit the window shows.
- Its toast and its Activity entry say "Formally approved #123".

Capabilities: `repository/review-requests`, `repository/reviews`.
