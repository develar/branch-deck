## MODIFIED Requirements

### Requirement: Conflict and blocked dialog: A conflict prompt stays a few kilobytes

A conflict prompt MUST stay a few kilobytes however large the conflict: it is a map, not the record; brd names the
files and the upstream commits of each round, git the rest.

#### Scenario: A conflict of hundreds of files
- **GIVEN** a conflict of hundreds of files with 50 upstream commits each
- **WHEN** the prompt is copied, with brd or without
- **THEN** it stays a few kilobytes
  [@test] src/lib/agent-prompt.test.ts (`with brd, names the first conflict with its first files`, `without brd, names the first conflict and its first files`)

### Requirement: Conflict and blocked dialog: No list of a prompt leaves out only one

No list of a prompt MUST leave out only one: one more than its limit is given whole (`cutList`), so the prompt never
says "… and 1 more files".

#### Scenario: A list one longer than its limit
- **WHEN** a list of the prompt is one longer than its limit: 21 files, 51 paths
- **THEN** it is given whole (`cutList`), and the prompt never says "… and 1 more files"
  [@test] src/lib/agent-prompt.test.ts (`never counts one where the item would stand: a list one longer than its limit is given whole`)

### Requirement: Conflict and blocked dialog: Without brd the prompt names the first conflict and its files

Without a brd command, the conflict prompt MUST contain the first conflict ("First conflict: my commit <id> <subject>,
where the rebase stops first", with `git log --reverse --oneline <base>..<head>` for the other commits) and the files
of the first conflict ("Files of the first conflict", at most 20, then "… and <n> more files: `git status` names them
when the rebase stops") with `git log --oneline <base>..<upstream> -- <path>` for the upstream commits of a file; it
names no commit of a file and describes no upstream commit: git tells them.

#### Scenario: The first conflict without brd
- **WHEN** the prompt of a conflict without brd is copied
- **THEN** it says "First conflict: my commit <id> <subject>, where the rebase stops first", with `git log --reverse --oneline <base>..<head>` for the other commits
  [@test] src/lib/agent-prompt.test.ts (`names the first commit that conflicts and how to list the others`)

#### Scenario: The files of the first conflict
- **WHEN** the files of the first conflict are known
- **THEN** the prompt lists them under "Files of the first conflict", with `git log --oneline <base>..<upstream> -- <path>` for the upstream commits of a file
- **AND** it names no commit of a file and describes no upstream commit
  [@test] src/lib/agent-prompt.test.ts (`names the likely conflicting files and where their upstream commits are`)

#### Scenario: A wide conflict without brd
- **WHEN** the first conflict has more than 20 files
- **THEN** the prompt lists 20 files, then "… and <n> more files: `git status` names them when the rebase stops"
  [@test] src/lib/agent-prompt.test.ts (`without brd, names the first conflict and its first files`)

#### Scenario: The conflicting files are unknown
- **WHEN** the conflicting files are unknown
- **THEN** the prompt leaves out the file list
  [@test] src/lib/agent-prompt.test.ts (`leaves out the file list when the conflicting files are unknown`)

## REMOVED Requirements

### Requirement: Conflict and blocked dialog: Without brd the prompt lists 20 files and 3 commits a side

**Reason**: the commits of each file are git's to tell when the rebase stops; the prompt lists the files only

**Migration**: `Conflict and blocked dialog: Without brd the prompt names the first conflict and its files`

### Requirement: Conflict and blocked dialog: Without brd each upstream commit is described once

**Reason**: `git log --oneline <base>..<upstream> -- <path>` lists the upstream commits of a file; the prompt describes none

**Migration**: `Conflict and blocked dialog: Without brd the prompt names the first conflict and its files`

### Requirement: Conflict and blocked dialog: Without brd each file names the commits of both sides

**Reason**: the commits of each file are git's to tell when the rebase stops

**Migration**: `Conflict and blocked dialog: Without brd the prompt names the first conflict and its files`
