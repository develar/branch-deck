# Proposal

## Why

`pnpm e2e` has no selection: a change of a few presenters runs all 1,383 Playwright tests of 108 spec files (8.3 min
on the developer Mac). The repository already keeps the links from the code to its tests: the `targets:` of every spec,
its test links by the titles of the tests, and the `// @spec` headers of the spec files. An iteration can run only
the tests those links reach; the whole suite stays the check before landing.

## What Changes

- `spec-links affected` (the crate of `pnpm lint:specs`, which already parses the links) reads changed paths and
  answers the E2E tests they reach, as JSON: by the targets of the specs, the imports of the page and the tests, the
  packages of the crates; the whole suite for what every test runs.
- `pnpm e2e:affected` (`scripts/e2e-affected.mjs`) gives it the paths since the merge base with master, prints each
  path with what it reaches and why, and runs Playwright on the selected spec files with a `--grep` of their titles.
- Checks, Writing E2E Tests and AGENTS.md: `pnpm e2e:affected` while iterating, `pnpm e2e` before landing.

Capabilities: `cli/e2e-affected` (new).
