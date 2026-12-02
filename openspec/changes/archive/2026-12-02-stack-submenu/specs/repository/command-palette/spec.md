## MODIFIED Requirements

### Requirement: Sources: The actions of the branch are the items of its menu

The commands of the branch at hand MUST be the items of its menu ([Branch Row](../../branch/branch-row/spec.md#branch-menu),
`getBranchContextMenuItems`, which presents the actions Rust decides: `domain_policy::actions`), the same names,
disabled with the same reasons; an item of a submenu is named with it, but an item "Stack ›" only gathers is named as
it is, one of its section "Whole Stack" with the section ("Whole Stack › Review Whole Stack"). A key of the row is no
key of the window: none is hinted.

#### Scenario: The items of the branch menu
- **WHEN** the palette lists the actions of the branch at hand
- **THEN** they are the items of its menu, the same names, disabled with the same reasons
- **AND** an item of a submenu is named with it ("Patronus › Dry Run", "Copy › Copy Branch Name")
- **AND** an item of "Stack ›" is named as it is ("Take Out of Stack", "Unstack from login"), one of its section with the section
- **AND** no key is hinted
  [@test] src/lib/command-palette.test.ts (`offers the actions of the branch at hand as its menu has them, an item of a submenu named with it, of Stack › by its own name, disabled with the reason`)

#### Scenario: An action runs as its menu item does
- **WHEN** the user runs an action of the focused branch
- **THEN** it runs as its menu item does: Review Changes opens its review
  [@test] tests/e2e/command-palette/command-palette.spec.ts (`should offer the actions of the focused branch as its menu does and run one: Review Changes opens its review`)
