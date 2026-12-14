## Decision

Treat the candidate delimiter as an unusable path byte.
Use the existing full-check fallback instead of changing the candidate parser.
Keep paths out of the working tree in the regression fixtures.

The lasting description is in `docs/design/git-operations.md` and `docs/design/integration-detection.md`.
