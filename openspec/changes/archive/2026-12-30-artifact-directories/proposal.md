## Why

`--artifacts` was made for the test binaries of a build here: at most 4096 files of 2 GiB each, none of them a directory
or a link. Sessions now send whole builds of an IDE. On 2026-12-30 one packed two `IDEA.app` into archives of 5.6 GB, got
the refusal of the size, cut them into parts and joined them on the host; on 2026-12-16 one cut the manifest of a Maven
repository of 12189 files into three runs. An archive also loses the dedupe by file: two builds of 11.2 GB hold 6.3 GB of
content. On 2026-12-26 a git bundle, which is data, was refused for a Linux host as a file of macOS.

## What Changes

- `run --artifacts` takes a directory, and a manifest may name one: links, executable bits and empty directories stay.
- The listing of a set is an object of its own, so a set has no limit of size or count (feature `artifact_trees`); an
  older agent gets a set within its limits as before, else `predates`.
- `PutObjects` sends many small objects in one stream, and one flush of the disk covers them.
- `platform` refuses only a set whose native binaries do not run on the host.
- A long upload says every 10 s how far it is.

## Impact

- `cli/host`; `crates/host-link`, `crates/host-client`, `crates/host-agent`, `crates/bd-host`; Host Runs, the guide and
  the skill.
