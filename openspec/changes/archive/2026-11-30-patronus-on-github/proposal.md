# Proposal

## Why

The monorepo moves to GitHub: `origin` becomes `https://github.com/JetBrains/ultimate.git`. Branch Deck took Patronus
only for an `origin` on Space, so `brd land` went the pull-request route and `brd safe-push` refused `not_on_space`.
Patronus finds a repository by its URL now, on Space and on GitHub (`repository` of its requests), and it reads the
branch of a robot from GitHub.

## What Changes

- Unset, the route is Patronus for an `origin` on Space and for the github.com repository that the committed Space
  settings name as their mirror. `branchdeck.landing=patronus` is valid for any github.com `origin`.
- Every request names the repository by the push URL of `origin` (`https://<host>/<owner>/<name>.git`), never by the
  coordinates of Space. Only an `origin` on Space looks up a merge request of Space.
- The code `not_on_space` is `not_patronus`.

Capabilities: `branch/landing-routes`, `branch/patronus`.
