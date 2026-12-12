## MODIFIED Requirements

### Requirement: Header: Every branch the robot of the whole stack lands is landing

While the robot of the whole stack runs (of a straight chain the robot of its last branch), canceling included, the
header MUST show it as a row shows the robot of its branch (`RunningRowRobot`, `useWholeStackRobot`): its ring, its
time, the line under it, its actions on hover, a click opening it in Patronus; in place of the count "7 landing", also
of a collapsed island.

#### Scenario: The robot of the whole stack runs
- **WHEN** the robot of the whole stack runs
- **THEN** the header shows its chip, its ring and its time, and no count "7 landing" beside it
- **AND** collapsed, the island shows it too: a click on it opens it in Patronus, its hover names it and offers its actions, whose Cancel cancels it
  [@test] tests/e2e/stack-island/whole-stack.spec.ts (`should show the running robot of the whole stack in the header of its island with its time and actions, in place of its count, collapsed too`)

#### Scenario: Its time
- **GIVEN** the robot of the whole stack runs for 18 minutes, and Safe Pushes took 40 minutes before
- **WHEN** the header shows it
- **THEN** its chip says "18m · ~22m"
  [@test] tests/e2e/stack-island/whole-stack.spec.ts (`should show the running Safe Push of the whole stack after the stack bar of its review, and of each branch of it, which it lands`)

### Requirement: Header: The line says what each running robot lands, without a ring

The line below the name MUST say what each running robot lands, without a ring: the ring of the robot of a branch is on
the count of the branches it lands ("4 landing"), with its time left; the robot of the whole stack has its chip, whose
time the line doesn't repeat ("Safe Push of the whole stack lands 7 branches", "Safe Push of the whole stack is
canceling" while it stops), nor the line of the last branch of a straight chain, whose robot the chip shows.

#### Scenario: The robot of a branch runs
- **WHEN** the robot of runtime runs
- **THEN** the line says "Safe Push of runtime lands 4 branches · ~23m left": the branch and the ones its commit has of those it is built on (`useLandingSpans`)
- **AND** the line shows no ring: the ring is on "4 landing"
  [@test] tests/e2e/stack-island/stack-island.spec.ts (`should say what the stack holds in the header, each state a way to its first branch`)

#### Scenario: The robot of the whole stack runs
- **WHEN** the robot of the whole stack runs
- **THEN** the line says "Safe Push of the whole stack lands 7 branches" ([Whole Stack](../whole-stack/spec.md#the-whole-stack-in-the-app)), without a ring and without its time, which its chip has
  [@test] tests/e2e/stack-island/whole-stack.spec.ts (`should show the running robot of the whole stack in the header of its island with its time and actions, in place of its count, collapsed too`)

#### Scenario: The robot of the whole stack cancels
- **WHEN** the robot of the whole stack is canceled
- **THEN** the line says "Safe Push of the whole stack is canceling", and its chip "Canceling"
  [@test] tests/e2e/stack-island/whole-stack.spec.ts (`should show the running robot of the whole stack in the header of its island with its time and actions, in place of its count, collapsed too`)
