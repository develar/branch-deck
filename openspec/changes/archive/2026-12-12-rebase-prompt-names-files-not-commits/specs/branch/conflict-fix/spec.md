## MODIFIED Requirements

### Requirement: App: Without a fix the callout offers a prompt for an agent

Without a fix the callout MUST offer "Copy Prompt for Agent": the conflict, the explanation, the files and brd's
trial builds (`brd check --fix`, `brd check --plan`), with a `brd group` only after the user approves. The prompt names
the brd command once, in its first paragraph, then `brd`.

#### Scenario: The prompt with brd
- **GIVEN** a conflict without a fix
- **WHEN** the user clicks "Copy Prompt for Agent"
- **THEN** the prompt has the conflict, the explanation, the files and brd's trial builds (`brd check --fix`, `brd check --plan`)
- **AND** a `brd group` only after the user approves
- **AND** the brd command once, then `brd`
  [@test] src/lib/conflict-fix.test.ts (`hands a conflict without a fix to brd's trial builds and asks before a rewrite`)

#### Scenario: The prompt without brd
- **GIVEN** no `brd`
- **WHEN** the user copies the prompt
- **THEN** it asks the agent to show its change before a rewrite
  [@test] src/lib/conflict-fix.test.ts (`works without brd`)
