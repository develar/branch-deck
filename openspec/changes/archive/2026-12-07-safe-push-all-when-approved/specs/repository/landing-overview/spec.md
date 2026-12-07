## ADDED Requirements

### Requirement: Overview: Safe Push All presses the Safe Push of each unit that waits for the user's groups

While two or more answered units of **Your move** have the step Safe Push When Approved (row 7″: every group whose
approval Patronus names missing is one the user named), the title of Your move MUST offer "Safe Push All (N)". Its press
MUST close the overview and run the Safe Push of each of them, one after another as the press of its row does, and one
toast MUST name the pull requests it marked ("Safe Push When Approved of 2 pull requests"), in place of a toast per mark.

#### Scenario: Two branches wait for the user's group
- **GIVEN** the user named IJPL Code Platform, and two branches miss only its approval
- **WHEN** the user presses Safe Push All (2) in Your move
- **THEN** both pull requests open marked, nothing starts, one toast names both, and both rows wait for the approval
  [@test] tests/e2e/patronus/safe-push-when-approved.spec.ts (`should mark the pull request of every unit of Your move whose step is Safe Push When Approved by Safe Push All of the overview, told in one toast`)
  [@test] src/lib/landing-overview.test.ts (`offers Safe Push All of the answered units of Your move whose step is Safe Push When Approved, in its order`)
