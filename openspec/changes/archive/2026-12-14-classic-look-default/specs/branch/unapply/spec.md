## MODIFIED Requirements

### Requirement: The Unapplied card: The card lists the unapplied branches out of the branch table

The app MUST list them in the Unapplied card, after the branch table and the Parked card, before the archived
branches, open by default, its rows out of the branch table but in its look: the name, the subject, the Remote cell as
the Status of a branch row ("not pushed", "up to date", "2 commits to push", "remote differs"), and its commits below an
expanded row.

#### Scenario: An unapplied branch in its card
- **WHEN** the repository has an unapplied branch
- **THEN** the Unapplied card lists it, out of the branch table, with its name, its subject and its Remote cell
- **AND** its commits show below its row when it is expanded, and a help popover says what an unapplied branch is
- **AND** its rows look as those of the branch table: in the classic look a line between them and the column heads
  shown, in the IDE look no line and the heads for screen readers only; the Remote cell muted after a dot in the push
  colour
  [@test] tests/e2e/unapplied-branches/unapplied-branches.spec.ts (`should list an unapplied branch in its own card with its commits, out of the branch table`)
