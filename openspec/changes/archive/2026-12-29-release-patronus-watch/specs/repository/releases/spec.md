## ADDED Requirements

### Requirement: Publication: A release has `patronus-watch` for six platforms

A release MUST have an archive of `patronus-watch` for macOS, Linux and Windows, each for x64 and arm64, and MUST stay a
draft while one is missing. The Linux binaries MUST be static.

#### Scenario: A release
- **WHEN** the release workflow runs
- **THEN** it builds the six archives of the tag, and the publish job waits for them
  [@test] scripts/release-signing.test.mjs (`a release waits for patronus-watch of the six platforms`)
