## MODIFIED Requirements

### Requirement: `brd install`: It writes the Pi extension

`brd install` MUST write the [Pi extension](../pi-extension/spec.md) into `extensions/branch-deck/` of `~/.pi/agent` and
of `~/.junie-pi/agent`, each only when that directory exists, and `--uninstall` MUST remove it (`pi_extensions`). A copy
with local edits MUST stay and be named in `pi_extension_errors`, while the rest is installed or removed. After a write,
`pi_extension_note` MUST say that an open session of Pi has the extension only after `/reload`.

#### Scenario: A Pi with an agent directory
- **GIVEN** `~/.junie-pi/agent` and no `~/.pi`
- **WHEN** `brd install` runs, then `brd install --uninstall`
- **THEN** the first writes `index.ts` with its marker for junie-pi alone, and the second removes both
- **AND** the answer of the first has `pi_extension_note`
- **AND** an `index.ts` with local edits stays, and `pi_extension_errors` says so
  [@test] crates/bd-cli/src/install_test.rs (`a_pi_with_an_agent_directory_gets_the_extension_and_keeps_local_edits`)
