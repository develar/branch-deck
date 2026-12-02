## ADDED Requirements

### Requirement: Row anatomy: Web addresses are links, and a link only opens

A web address (`http://`, `https://`) in a text that links its issue keys (a subject, a body, a note, a toast, a hover)
MUST be a link as written, without the punctuation of the sentence after it or a closing bracket it did not open; an
issue key inside it MUST leave the address whole. A click on such a link MUST open it in the browser and MUST NOT reach
the row, the header or the popup it is in.

#### Scenario: An address in brackets
- **WHEN** a text says "a better fix (https://example.com/review/1)."
- **THEN** `https://example.com/review/1` is a link, the bracket and the dot after it text
  [@test] src/lib/issue-links.test.ts (`links a web address as written, without the punctuation of the sentence after it`, `keeps a bracket the address opened itself`, `leaves an issue key inside an address to the address and links the keys around it`, `leaves what is no web address as text`)

#### Scenario: A link in a popup that keeps its clicks
- **GIVEN** the hover of a landing node, which keeps its clicks from the row under it
- **WHEN** the user clicks the issue link in it
- **THEN** the issue opens in the browser
  [@test] tests/e2e/branch-graph/branch-graph.spec.ts (`should open the issue and the failed Safe Push from the hover of the node, and restart it or copy the prompt there`)
