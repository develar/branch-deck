# Proposal

## Why

A review bot of a team either approves a pull request or comments that a person must read it. Branch Deck showed a
marked pull request as waiting for an approval while the bot had already asked for a person, so the user saw "Starts
once Editor Core approves" for hours, and nothing said whose move it was.

## What Changes

- The listing reads the last comments of a pull request; a review bot is a bot that reviewed a pull request of the
  listing. Its newest comment after the head and the newest approval asks for a person (`PullRequest::bot_verdict`).
- Row 9″: Request Review…, naming the bot; the mark Safe Push When Approved stays, the approval of the person starts it.
- The news `PersonAsked`: one toast per comment, with Open Verdict.

Capabilities: `branch/patronus`, `branch/next-step`.
