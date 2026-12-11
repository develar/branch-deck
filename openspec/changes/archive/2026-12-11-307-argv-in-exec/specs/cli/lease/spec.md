## ADDED Requirements

### Requirement: Return: A declared server in its exec is told by its argv

The process scan MUST read again the argv of a process of the user that it could not read, as of one in its exec,
until it reads, the process is gone or another one has its pid, or the wait of the scan (1 s in all) runs out. A rule
of `[slot]` MUST then tell the process by its argv, never by the name of its executable while its argv did not read.

#### Scenario: A server in its exec
- **WHEN** a scan reads a process of the slot in its exec, whose argv does not read yet on macOS
- **THEN** the scan reads its argv again until it reads, so a declared server is a server of the slot, not `other`
- **AND** a process that is gone meanwhile is read no more
  [@test] crates/sync-utils/src/process_scan_test.rs (`a_process_whose_argv_does_not_read_in_its_exec_is_read_again`, `a_process_gone_while_its_argv_does_not_read_is_read_no_more`)
