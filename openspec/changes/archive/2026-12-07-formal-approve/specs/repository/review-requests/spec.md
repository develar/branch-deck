## MODIFIED Requirements

### Requirement: Card: The menu of a row holds the actions of the review

The right-click, the context menu key and Shift+F10 MUST open the menu, the actions of the review
(`getReviewRequestActions`): Review (↵), Approve…, Formal Approve, Request Changes…, Open Pull Request (O), Copy Pull Request Link,
Copy Branch Name (copies without a toast). A key MUST open that menu alone
([A menu key opens one menu](../../commit/symbol-navigation/spec.md#requirement-a-menu-key-opens-one-menu)).

#### Scenario: The menu from the mouse and the keyboard
- **WHEN** the user right-clicks a row, or presses the context menu key or Shift+F10 on it
- **THEN** the menu opens with Review (↵), Approve…, Formal Approve, Request Changes…, Open Pull Request (O), Copy Pull Request Link and Copy Branch Name
  [@test] tests/e2e/review-requests/review-requests.spec.ts (`should open a pull request on GitHub from its button, a ⌘-click and its menu`, `should move with the arrows, review with Enter and open the menu from the keyboard`)

#### Scenario: The release of the context menu key
- **GIVEN** the context menu key opened the menu of a row
- **WHEN** the key goes up, the focus in the menu by then
- **THEN** the release opens no menu of the engine beside it
  [@test] src/lib/menu-key.test.ts (`prevents the release of the context menu key once, wherever it lands in the page, and no other release`)

### Requirement: Card: A write of the menu opens the review window for it

A write MUST open the review window for it, since a review is on the commit the user saw: Request Changes… with its
comment form, Approve and Safe Push… with its confirmation, Approve… with the focus on Approve once the pull request
is fetched. Formal Approve alone MUST run at once, on the head GitHub shows
([Formal Approve](#requirement-reviews-formal-approve-approves-at-once-with-the-comment-of-a-formal-approval)).

#### Scenario: Request Changes… of the menu
- **WHEN** the user chooses Request Changes… in the menu of a row
- **THEN** the review window opens with its comment form
  [@test] tests/e2e/review-requests/review-requests.spec.ts (`should request changes with a comment whose letters are no keys of the review, and keep the draft for the pull request`)

#### Scenario: Approve and Safe Push… of the menu
- **WHEN** the user chooses Approve and Safe Push… in the menu of a row
- **THEN** the review window opens with its confirmation
  [@test] tests/e2e/review-requests/review-requests.spec.ts (`should not Safe Push a pull request that got commits since the user reviewed it`)

#### Scenario: Approve… of the menu
- **WHEN** the user chooses Approve… in the menu of a row
- **THEN** the review window opens with the focus on Approve once the pull request is fetched

## ADDED Requirements

### Requirement: Reviews: Formal Approve approves at once, with the comment of a formal approval

Formal Approve (`formal-approve`) MUST be offered where Rust offers Approve, with its blockers (closed, own, the head
approved, a frame nobody checked), and approve at once, with no review of the changes asked first: one `POST
repos/<owner>/<name>/pulls/<n>/reviews` with `{"event": "APPROVE", "commit_id": <id>, "body": "Formally approved. If a
review or discussion is needed, contact me in Slack."}` (`SubmitReview` with that body). In the menu of a row (Your
Turn, Reviews) it MUST approve the head GitHub shows, without the review window, and only on the actions Rust decided
of the pull request; while a write of the pull request runs it MUST be disabled with "Wait for GitHub to answer". In
the review window it MUST be an item of "⋯" on the commit the window shows, disabled as Approve is; while it runs,
Approve shows the spinner. Its description MUST say what it posts on which commit ("Approves 01234567 at once, with the
comment …"); its toast and its Activity entry "Formally approved #123".

#### Scenario: Formal Approve of the row menu
- **WHEN** the user chooses Formal Approve in the menu of a row
- **THEN** one `POST` approves the head GitHub shows with the comment of a formal approval, and no review window opens
- **AND** the toast says "Formally approved #101", and the request leaves the card
  [@test] tests/e2e/review-requests/review-requests.spec.ts (`should formally approve from the row menu at once, with the comment of a formal approval`)
  [@test] crates/remote-facts/src/pull_request_writes_test.rs (`an_approval_posts_its_comment`)
  [@test] src/stores/review-requests.test.ts (`formally approves with the comment of a formal approval, and says so`)

#### Scenario: Formal Approve of the review window
- **WHEN** the user chooses Formal Approve in "⋯" of the review window
- **THEN** the commit the window shows is approved with the comment, Approve says "Approved", and Formal Approve is disabled
  [@test] tests/e2e/review-requests/review-requests.spec.ts (`should formally approve the commit the review shows from its "⋯"`)

#### Scenario: Offered and refused as Rust decides
- **WHEN** Rust doesn't offer it, refuses it (own, closed, the head approved, a frame nobody checked), or a write of the pull request runs
- **THEN** it is absent or disabled with the reason; the row offers none while the session has no actions of the pull request
  [@test] src/lib/review-request-actions.test.ts (`offers Formal Approve where Rust offers it, at once from the row on the head GitHub shows, disabled as Rust refuses it and while a write runs`)

#### Scenario: Activity says it is formal
- **WHEN** Activity records a review with the comment of a formal approval
- **THEN** it says "Formally approved #7"
  [@test] src/presenters/activity.test.ts (`says the close the user asked and a review, not the closes of a merged robot`)
