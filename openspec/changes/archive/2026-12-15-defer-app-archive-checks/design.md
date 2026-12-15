# Deferred archive checks

The sync core hands unrelated archive work to the app through a one-shot channel.
The app runs it after the foreground sync. The work retains the baseline commit read by that sync.
Metadata-required checks stay in the foreground because stack and landing decisions need them.

The session actor owns each background reporter. A new run or a closed session cancels its token.
Only the current token can update archive rows. A result cannot restore a deleted archive.
Pending names keep their loading state after foreground Sync ends. Missing results become unchecked when the background scan ends.

Detection workers send results through a bounded channel. One collector reports each at once and writes the notes every
16 results and at the end, so a short scan keeps the one write of the process budget and a long one survives the end of
the process but for its last results. The collector drains and writes completed work after a reporter error. This
preserves results without concurrent writes to the notes ref.
