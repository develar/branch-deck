## 1. Retried checks and robot actions

- [x] 1.1 Reuse the failing-check rule to retain the last failed attempt when the current retry has not failed yet.
- [x] 1.2 Offer Start in Air and both prompts for a running robot with a failing check, and include those facts in the action inputs.
- [x] 1.3 Cover the retried attempt and action policy with Rust tests.

## 2. Failing-check card

- [x] 2.1 Format remaining attempts, short test names and separate failure details; link a check to its failed build when available.
- [x] 2.2 Cover formatting and the build link, Start in Air and Copy Prompt for Agent in the card.

## 3. Specifications

- [x] 3.1 Update the Patronus and safe-push-failure-prompt requirements and archive this change with their test links.