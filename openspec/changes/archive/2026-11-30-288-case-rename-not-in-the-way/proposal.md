# Proposal

## Why

On a file system that ignores the case (APFS, NTFS by default), an upstream rename that changes only the case of a
name (`dir/Foo.kt` to `dir/foo.kt`) was `uncommitted_overlap` on the new name with a clean working tree: the lookup of
the new name finds the tracked file under the old one, and the check took it for a local file in the way, though the
update itself deletes it (#288).

## What Changes

- The check of an update takes an added path as free when what the file system finds there is the very entry of a path
  the update deletes whose name differs only in the ASCII case: the same device and inode on Unix, with one link.
- A local file at the new name still blocks: a change of the tracked file where the case is ignored, an untracked file
  of its own elsewhere.

Capabilities: `repository/update-project`.
