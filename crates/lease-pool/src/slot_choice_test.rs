use crate::lease::Slot;
use crate::slot_choice::{next_free, sort_for_get};
use pretty_assertions::assert_eq;

/// A free slot `name`, returned as the `returned`-th of its pool, that `series` worked in last
fn slot(name: &str, returned: Option<u64>, series: Option<&str>) -> Slot {
  Slot {
    name: name.to_string(),
    path: format!("/pool/{name}"),
    dirty: false,
    dirty_check: None,
    clean_proof: None,
    returned,
    returned_at: returned,
    lease: None,
    series: series.map(str::to_string),
    reclaimed: None,
  }
}

/// The names of `slots` in the order a get of `series` takes them
fn order<'a>(slots: &'a [Slot], series: Option<&str>) -> Vec<&'a str> {
  let mut order: Vec<usize> = (0..slots.len()).collect();
  sort_for_get(&mut order, slots, series);
  order.into_iter().map(|index| slots[index].name.as_str()).collect()
}

fn next<'a>(slots: &'a [Slot], series: Option<&str>) -> Option<&'a str> {
  next_free(slots.iter(), series).map(|slot| slot.name.as_str())
}

/// A get of a series takes the slots of its own name, the one returned last first, before every fresher slot; then it
/// takes what a get of no series takes: the slots no series worked in, the one returned last first and the ones never
/// returned in the order they joined, then the slots of other series, the one returned longest ago first
#[test]
fn a_get_takes_the_slot_of_its_series_then_the_slot_that_costs_the_least() {
  let slots = [
    slot("never-1", None, None),
    slot("other-old", Some(1), Some("fix-12")),
    slot("own-old", Some(2), Some("fix-1")),
    slot("plain-old", Some(3), None),
    slot("own-new", Some(4), Some("fix-1")),
    slot("never-2", None, None),
    slot("plain-new", Some(5), None),
    slot("other-new", Some(6), Some("fix-2")),
  ];
  assert_eq!(
    order(&slots, Some("fix-1")),
    ["own-new", "own-old", "plain-new", "plain-old", "never-1", "never-2", "other-old", "other-new"]
  );
  assert_eq!(
    order(&slots, None),
    ["plain-new", "plain-old", "never-1", "never-2", "other-old", "own-old", "own-new", "other-new"]
  );
  assert_eq!(order(&slots, Some("fix-3")), order(&slots, None), "a series without a slot is a get of no series");
}

/// The shrink and the eviction keep the slot of the series of the get, else the slot no series worked in that was
/// returned last; where only other series have slots, the one returned last, whose series is the most likely to come
/// back. A dirty slot comes after every clean one
#[test]
fn the_slot_kept_for_the_next_get_is_the_one_of_its_series_else_the_warmest() {
  let old = slot("a", Some(1), Some("fix-1"));
  let new = slot("b", Some(2), Some("fix-2"));
  let plain = slot("plain", Some(0), None);
  let pool = [old.clone(), new.clone(), plain];
  assert_eq!(next(&pool, Some("fix-1")), Some("a"));
  assert_eq!(next(&pool, None), Some("plain"));
  assert_eq!(next(&[old.clone(), new.clone()], None), Some("b"));
  let dirty = Slot { dirty: true, ..old };
  assert_eq!(next(&[dirty, new], Some("fix-1")), Some("b"));
}
