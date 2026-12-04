## Why

While the robot on the last commit cancels, a start is refused with "A Safe Push of the last commit is running": not
true, and it does not say what the user waits for.

## What Changes

- `Reason::LastCommit` says whether its robot cancels (`canceling`), set by `domain_policy::reasons::last_commit`; the
  page and `brd` word it "A Safe Push of the last commit is still canceling".
- The frame schema goes to 34: a frame holds the reasons of the view.
