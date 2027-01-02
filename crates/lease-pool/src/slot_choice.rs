//! Which free slot a get takes (openspec/specs/cli/lease/spec.md, "Get: A get of a series takes the slot of that series"). A slot
//! keeps the build output of its last lease, and the pool knows whose work that was without being told: the series the
//! get was placed at (`--at refs/branch-deck/series/<name>`), then the last one the lease parked (`Slot::series`). The
//! next round of the series takes that slot back.
//!
//! Every other get takes what costs the least. First the slot returned last of those no series waits for: its index,
//! fsmonitor daemon and build caches are the warmest and its commit the closest (in idea-1, 1.39 million files, a
//! `status` took 2 s in such a slot and 37 to 317 s in one idle for days, f1c8ee037). Then the slot of the series that
//! was parked longest ago, the one least likely to come back. By the slot returned last alone, the next get took the
//! slot of a series minutes after its round ended: of the 237 later rounds of a day on app30 (2027-01-02) 10 got their
//! own slot back. Replayed over 37 slots, the slot of the series gives 70 of them when the other gets still take the
//! slot returned last, and 190 when they take the one parked longest ago.

use crate::lease::{Slot, is_unfinished};
use std::cmp::Reverse;

/// Whose work a free slot holds, to a get of a series or of none, in the order the get takes them
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Claim {
  /// The series of the get worked in it last
  Own,
  /// No series worked in it last
  Nobody,
  /// Another series worked in it last
  Other,
}

impl Claim {
  fn of(slot: &Slot, series: Option<&str>) -> Self {
    match slot.series.as_deref() {
      None => Self::Nobody,
      Some(name) if series == Some(name) => Self::Own,
      Some(_) => Self::Other,
    }
  }
}

/// Sort `order`, indexes into `slots`, as a get of `series` takes the slots (`lease::reserve`, the clean ones before the
/// dirty ones): its own, then those of no series, each the one returned last first, then those of the other series, the
/// one returned longest ago first. Stable: the slots never returned stay in the order they joined the pool
pub(crate) fn sort_for_get(order: &mut [usize], slots: &[Slot], series: Option<&str>) {
  order.sort_by_key(|&index| {
    let slot = &slots[index];
    let claim = Claim::of(slot, series);
    (claim, (claim == Claim::Other).then_some(slot.returned), Reverse(slot.returned))
  });
}

/// Of the free slots `free`, the one that the shrink and the eviction keep for the next get, of `series` if it has one:
/// the slot that get takes first, clean before dirty. But where only slots of other series are left, the one returned
/// last: the get takes the one returned longest ago, whose output is of little use to it, while the series of the one
/// returned last is the most likely to come back. Never one whose add never finished (`lease::is_unfinished`), which
/// no get takes
pub fn next_free<'a>(free: impl Iterator<Item = &'a Slot>, series: Option<&str>) -> Option<&'a Slot> {
  free
    .filter(|slot| !is_unfinished(slot))
    .min_by_key(|slot| (slot.dirty, Claim::of(slot, series), Reverse(slot.returned)))
}

#[cfg(test)]
#[path = "slot_choice_test.rs"]
mod slot_choice_test;
