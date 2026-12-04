## MODIFIED Requirements

### Requirement: slots: --shrink gives the slots past a limit back in its own process

`--shrink <n>` MUST give the host slots past `n` back to the pool in its own process
(`lease_pool::host_slots::shrink`), also without a running `serve`, and keep `n`, with its time, as the limit of
later fills. The table MUST say that the host keeps at most that many slots (a lent slot past it stays) and that a
fill adds none past it, with the age of the shrink and the command that raises it; `limit` stays the word of the slot
limit of the pool (`brd-host disk`).

#### Scenario: A shrink without the agent
- **WHEN** `brd-host slots --local --shrink <n>` runs, also without a running `serve`
- **THEN** the host slots past `n` go back to the pool
- **AND** `n` stays the limit of later fills
  [@test] crates/bd-host/tests/cli.rs (`slots_shows_the_lend_table_and_shrinks_it_without_the_agent`)

#### Scenario: The line of the limit
- **WHEN** `brd-host slots` shows a table with the limit of a shrink
- **THEN** its first line says `the host keeps at most <n> slots (a fill adds none past it; kept by the shrink of <age>
  ago; `brd-host slots --local -C <repo> --shrink N` on the host raises it)`, and `kept by a shrink` for a limit of a
  build before, which kept no time
  [@test] crates/host-agent/src/table_test.rs (`the_limit_of_a_shrink_says_when_the_shrink_set_it_and_how_to_raise_it`, `the_lines_of_a_table_name_the_limit_the_queue_and_each_slot`)
