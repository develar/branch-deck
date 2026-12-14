## MODIFIED Requirements

### Requirement: Card: A row shows the unread dot, the title and the meta

A row (36 px, 28 px in the IDE look) MUST show the unread dot, the title (`font-medium`, the issue key it starts with muted and regular, where
Rust split the title, `titleLead`), its labels as muted chips (`Badge variant="secondary"`, the
first two, then "+2"), and the meta "#101 · carol · 2 files · +12 −3", which gives way before the title: the title is
cut only once the meta has no room left, the labels after it (muted line counts); the labels and the
meta are hidden below `sm`.

#### Scenario: Someone else than the author asked
- **WHEN** someone else than the author asked for the review, as for a pull request a bot opened
- **THEN** the meta says "#830 · agent-bot · requested by dave · …": that one waits for the user
  [@test] src/lib/review-requests.test.ts (`names who asked for the review when it is not the author`)

#### Scenario: Another base than the default branch
- **WHEN** the base of the pull request is not the default branch
- **THEN** the meta ends with "· → release/253"
- **AND** a layer of a stack leaves it out: its base is the layer below it, and the header of the stack names the base of its bottom
  [@test] tests/e2e/review-requests/review-requests.spec.ts (`should show the oldest three first, the rest behind Show More, and say how long each waits`, `should show a chain of requests as one stack, its layers under it by a click and the keys, each with its labels`)

#### Scenario: The labels of a pull request
- **WHEN** the pull request has labels on GitHub
- **THEN** its row shows the first two as muted chips after the title, then "+2" for the rest
  [@test] tests/e2e/review-requests/review-requests.spec.ts (`should show a chain of requests as one stack, its layers under it by a click and the keys, each with its labels`)

### Requirement: Card: The own pull requests a reviewer handed back are rows after the requests

The user's own open pull requests with changes requested (`collectReturnedToYou`, in the table order; failing checks
are the chip's and the landing overview's) MUST be rows after the requests, as high as theirs: the node of the branch in
the place of the unread dot (its hover the branch row's), the title (its issue key muted), the meta and the branch,
muted.

#### Scenario: The pull requests handed back
- **WHEN** reviewers handed back open pull requests of the user
- **THEN** only those are rows, in the table order
  [@test] src/lib/outgoing-attention.test.ts (`names only the open pull requests a reviewer handed back, in the table order`)
  [@test] tests/e2e/review-requests/review-requests.spec.ts (`should show the island for a returned pull request alone`)

#### Scenario: The meta names the reviewers
- **WHEN** a returned row shows
- **THEN** its meta says "#760 · changes requested by alice": the reviewers whose latest review asked for changes; it gives way before the title
  [@test] src/lib/outgoing-attention.test.ts (`names the reviewers who asked for changes`)
