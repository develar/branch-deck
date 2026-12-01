## ADDED Requirements

### Requirement: Invocation: The app binary and `brd` raise their open-files limit first

The app binary, whatever it runs (the app, `brd`, `branch-deck cli`, `branch-deck ide`), and the console `brd.exe`
MUST raise their soft open-files limit before any thread and any git starts: to 65536, or to the hard limit (on macOS
also `kern.maxfilesperproc`) when that is lower; a higher limit MUST stay. Every git inherits it, so a push in a
repository of many packs has a pipe for its `pack-objects` under the 256 of launchd. A limit that can't be raised MUST
NOT stop the start.

#### Scenario: The app starts under launchd
- **WHEN** the app binary or `brd.exe` starts with a soft limit of 256
- **THEN** its soft limit, and the one of every git it starts, is 65536 or the lower hard limit
  [@test] crates/sync-utils/src/open_files_test.rs (`the_soft_open_files_limit_goes_up_to_the_target_or_the_hard_limit`)
  [@test] crates/sync-utils/src/open_files_test.rs (`the_target_is_the_open_files_limit_or_the_lower_hard_limit`)
