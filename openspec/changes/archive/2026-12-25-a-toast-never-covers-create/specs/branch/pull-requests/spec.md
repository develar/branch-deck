## MODIFIED Requirements

### Requirement: Creating a pull request: A push the user decides is never made for them

A push the user decides MUST NOT be made for them: one that drops commits of the remote branch refuses the plan, and
nothing is created. The dialog MUST say it before its text is written, list the commits, disable Create and "Continue on
GitHub" with the reason, and offer "Replace Remote Commits": the push of the subject alone over the remote head whose
commits it shows, after which the dialog goes on.

#### Scenario: The push would drop commits of the remote branch
- **WHEN** the push of the creation would drop commits of the remote branch
- **THEN** the dialog says "The remote branch of feature-auth has 2 commits that feature-auth lacks: the pull request
  shows them until a push replaces them.", with the commits, and Create is disabled
  [@test] tests/e2e/next-step/next-step.spec.ts (`should say in the dialog, before its text is written, that the push would drop commits of the remote branch, and create nothing over them`)

#### Scenario: The commits are replaced from the dialog
- **WHEN** the user chooses "Replace Remote Commits" in the dialog of the whole stack
- **THEN** its stack branch replaces the remote one, the warning leaves, and Create creates the pull request
- **AND** no toast says the push: it would lie over Create
  [@test] tests/e2e/stack-island/stack-remote-commits.spec.ts (`should say the remote commits in the dialog of the pull request of the stack before its text is written, and create it once they are replaced`)
