# Proposal

## Why

Patronus turned on `robot.progress.enabled` in production (`config/prod`, 2026-12-01): `GET /robots/progress` folds
the estimate of the CI of a running robot in one request. Branch Deck asked it only with the "New Patronus API" switch,
and otherwise one `GET /teamcity-proxy/build-progress/{buildId}` per running check, with a fall back to the builds for
10 minutes after a 404.

## What Changes

- The details of a running robot ask its progress only by `GET /robots/progress`, kept for 60 s per robot; the request
  per running check, its cache of each build and the fall back after a 404 are gone.
- An answer Patronus does not give (an error, a 404) leaves the details without the progress.

Capabilities: `branch/patronus`.
