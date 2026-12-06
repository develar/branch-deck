# Proposal

## Why

An agent that changes an older commit of its own made the fixup with raw git: `git commit --fixup` (whose
`fixup! (prefix) X` groups into the right branch only by its marker) or `commit --amend` and `rebase -i --autosquash`,
which does not see a `(prefix) fixup!` and rewrites the history around brd. `brd reword` and `brd fold --expect-head`
refused a revision (`HEAD~1`), so an agent first looked up the id.

## What Changes

- `brd fixup <commit>` commits what the index stages, on HEAD, as `(prefix) fixup! <subject>` of its target, the
  `(prefix)` of the target (by its id when an older commit has the same subject; a fixup named is its final target),
  with no write of the index or the working tree; `--fold` folds it into its target at once; `--dry-run` and
  `--expect-head` as for its siblings. In a lease, of the commits its home branch lacks, on the detached HEAD too.
- `brd reword <commit>`, `brd fold --expect-head` and `brd fixup` take a revision (`HEAD`, `HEAD~1`), resolved once with
  one `rev-parse` before the command; an id `brd status` printed needs no process.

Capabilities: `commit/fixups`, `cli/agent-cli`.
