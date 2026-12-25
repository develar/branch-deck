## ADDED Requirements

### Requirement: The stack bar keeps its place as its selection changes

A press of a segment of the stack bar MUST give the bar its width at once, without an animation: what stands after it (the
robot, the scopes) stays under a pointer that goes to it.

#### Scenario: The robot after a press of a segment
- **WHEN** the user presses the segment of a branch another branch lands, and points at the robot that appears
- **THEN** the robot stands where it appeared, and its details open
  [@test] tests/e2e/branch-review/branch-review.spec.ts (`should show the running Safe Push of a branch built on the branch that lands it, and nothing on a branch it doesn't land`)
