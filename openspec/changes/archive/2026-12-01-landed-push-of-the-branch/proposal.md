# Proposal

## Why

A push of the branch itself (`git push origin master` of the commits as they are) lands them, and the archive marks
their virtual branches Merged with New, but the Landed island, Activity and `brd sync` said nothing: the sync compared
with the previous one only when HEAD moved too, and only an update moves HEAD. So the same landing was news or silence
by when the syncs ran, and a tester could not get the island from a local repository by a push. Update Project after
such a push, before a sync, recorded its place and lost the push for good.

## What Changes

- A sync reports what landed since the previous sync whenever the merge base moved: an update here or elsewhere, a push
  of the branch itself (HEAD stays, the upstream comes onto it). Amend, reword and squash keep the merge base and still
  report nothing.
- Update Project compares with the previous record before it records its own, so what landed before it and no sync saw
  is in the report too.
- An own commit of no branch that the upstream has as it is (the same object: the user pushed it) is no news: it is
  left out of the report. Commits of a branch and the copies a robot or a rebase made are reported as before.

Capabilities: `repository/landed-commits`.
