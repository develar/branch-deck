# Proposal

## Why

The heavy queue takes turns between groups and admits its head by cores. A merge queue (the landing of accio, whose
next ticket waits for this one) then waits behind every gate that holds or waits: on 2026-12-09 a landing run of
high priority waited for 11.7 cores while a gate of another group held 16.5 of the 20 of the Studio, and each
minute of that wait is a minute of every agent whose commits wait to land. A priority orders only inside a group, so
no flag of the run could put it first.

## What Changes

- A host names the classes of measures of its lane (`branchdeck.hostLaneClasses`, patterns such as `accio-land*`): a
  heavy run of such a class (`--measure-as`) joins ahead of every waiting run that is not of the lane, the head too,
  behind the runs of the lane before it, an exclusive head whose drain began, and a run passed 8 times: a run of the
  lane counts a pass of each run it goes ahead of, with the turns, so a stream of lands passes a waiting gate at most 8
  times. No run that is not of the lane joins ahead of it. The keys are read from the global config alone.
- A run of the lane fits up to `branchdeck.hostLaneCores` cores past the cores of the host beside the holders (0 by
  default, below the cores of the host), so a landing need not wait for a gate's tail; it still waits for a holder of
  the whole host and for a measurement. No core is held back for the lane.
- The join line and `brd-host runs` name the lane. The agent decides the lane from its own config, so a client of any
  version gets it; without the keys nothing changes.

Capabilities: `cli/host`.
