## ADDED Requirements

### Requirement: Landing: Safe Push When Approved names the groups whose approval starts a Safe Push

"Safe Push When Approved" SHALL be on both tabs: "Start by itself once approved by", the code-owner groups
comma-separated as Patronus names them (`branchdeck.autoSafePushGroups`), empty by default: nothing starts by itself. A
write MUST sync: the next step reads it with the route into master.

#### Scenario: The groups written and read
- **WHEN** the groups are written
- **THEN** they are one line, each trimmed, and the config of an operation reads them; an empty list unsets it
  [@test] crates/sync-core/src/repository_config_test.rs (`the_groups_whose_approval_starts_a_safe_push_are_one_line_and_the_snapshot_reads_them`)
