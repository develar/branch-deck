## MODIFIED Requirements

### Requirement: Chip: The Status cell shows the chip after the status text

The Status cell of a branch row MUST show the chip in its second column, after the status text
([Branch Row](../branch-row/spec.md)): the pull request icon and `#760`. In the IDE look the chip is the flat chip of
IntelliJ with a stripe in the tone of the pull request in place of the icon (`destructive` for failing checks, the
primary for an open one waiting for its review), a structural swap of the look. A branch without a pull request MUST
show nothing.

#### Scenario: A branch with a pull request and one without
- **WHEN** the branch table shows a branch with a pull request and one without
- **THEN** the Status cell of the first shows the pull request icon and `#760` after the status text
- **AND** the second shows nothing
  [@test] tests/e2e/pull-requests/pull-requests.spec.ts (`should show each pull request state in the status cell`)

#### Scenario: The chip in each look
- **WHEN** a branch has a pull request whose checks fail, in the classic look, then in the IDE look
- **THEN** its chip shows the pull request icon before the number in the classic look
- **AND** a stripe in the destructive tone and no icon in the IDE look, the stripe of an approved one in the success tone
  [@test] tests/e2e/pull-requests/pull-requests.spec.ts (`should show the icon of the pull request before its number in the classic look and the stripe of its tone in the IDE look`)
