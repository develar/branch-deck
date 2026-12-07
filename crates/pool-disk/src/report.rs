//! The disk report as JSON, one shape for every reader: the output of `brd lease disk` (`lease_disk` of `brd schema`),
//! the reply of the agent of `bd-host` to `Request::Disk`, which `bd-host disk` prints, and what the app reads of both
//! (the Disk window). `DiskReport::of` writes it from the walk (`DiskUsage`)

use crate::step::walk_words;
use crate::{BaseUsage, DirUsage, DiskUsage, SlotWalk};
use lease_pool::lease::SlotState;
use lease_pool::lease_clean::describe_size;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// What the pools of the report hold on disk: the pool of the repository, or every pool of the machine
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DiskReport {
  /// The free bytes of the volume; omitted where the system does not tell
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub free_bytes: Option<u64>,
  /// `branchdeck.leaseMinFree`, in bytes: below it a get, and the keeper of a host, free space
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub min_free: Option<u64>,
  /// The pools of the report: of the repository, or every pool of the machine
  pub pools: Vec<PoolReport>,
  /// The Bazel output bases whose slot is gone: a trim deletes them
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub orphans: Vec<BaseReport>,
  /// The bytes of every slot and orphan
  pub bytes: u64,
  /// How long the walks took
  pub ms: u64,
  /// The object store of the artifact sets of a host of `brd-host` (`host_agent::objects`); omitted by `brd lease disk`
  /// and by an agent before it
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub objects: Option<ObjectsReport>,
}

/// What the object store of the artifact sets of a host holds, and its budget
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ObjectsReport {
  pub objects: u64,
  pub bytes: u64,
  /// `branchdeck.hostObjectCacheMaxSize`, in bytes: past it a new object evicts the ones used longest ago
  pub max_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PoolReport {
  pub git_common_dir: String,
  /// The main worktree of the repository
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub repository: Option<String>,
  /// How many slots a trim keeps (`branchdeck.leaseMaxSlots`, else 10)
  pub max_slots: usize,
  /// The free slots a trim would delete now
  pub past_limit: usize,
  /// The bytes of its slots
  pub bytes: u64,
  pub slots: Vec<SlotReport>,
  /// The output bases of the main worktree: no trim deletes them
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub checkout_bases: Vec<BaseReport>,
  #[serde(default, skip_serializing_if = "is_zero")]
  pub trash_bytes: u64,
  /// What the notes of its leases and of the holders without a lease hold (`brd lease notes`, `brd notes`); a trim
  /// deletes those of returned leases and of holders unused past `branchdeck.leaseNotesKeep`
  #[serde(default, skip_serializing_if = "is_zero")]
  pub notes_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SlotReport {
  pub slot: String,
  pub path: String,
  pub state: SlotState,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub holder: Option<String>,
  /// The number of its last return in the pool, higher for a later one
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub returned: Option<u64>,
  /// The bytes of its worktree, its build directories and its output bases
  pub bytes: u64,
  /// What its worktree holds of its own beside its build directories: on macOS the blocks no APFS clone shares
  #[serde(default)]
  pub worktree_bytes: u64,
  /// The directories its clean rules name, each with its bytes
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub build: Vec<DirReport>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub output_bases: Vec<BaseReport>,
  /// Unix seconds of the walk the bytes come from
  pub measured_at: u64,
  /// The bytes come from `disk/`, not from a walk of this call
  pub cached: bool,
  /// Where the bytes come from, and why the slot was walked in full; omitted by the agent of a host before 1.20
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub walk: Option<SlotWalk>,
  /// The parts walked or read again for `walk: parts`
  #[serde(default, skip_serializing_if = "is_zero_parts")]
  pub parts: u32,
  /// A free slot past the limit that a trim deletes now, unless a process works in it then
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub trims_next: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DirReport {
  pub path: String,
  pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BaseReport {
  pub path: String,
  pub workspace: String,
  pub bytes: u64,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "the signature of `skip_serializing_if`")]
const fn is_zero(bytes: &u64) -> bool {
  *bytes == 0
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "the signature of `skip_serializing_if`")]
const fn is_zero_parts(parts: &u32) -> bool {
  *parts == 0
}

fn base(base: &BaseUsage) -> BaseReport {
  BaseReport {
    path: base.path.clone(),
    workspace: base.workspace.clone(),
    bytes: base.bytes,
  }
}

fn dir(dir: &DirUsage) -> DirReport {
  DirReport {
    path: dir.path.clone(),
    bytes: dir.bytes,
  }
}

impl DiskReport {
  /// The report of a host of `bd-host disk` in lines for a person, `machine` its name: the free space and the minimum,
  /// each pool with its bytes, its slots and its limit, the output bases of the main worktree and the orphans. A host
  /// has no `bd`: the lines name the keeper and `bd-host trim`
  pub fn lines(&self, machine: &str) -> Vec<String> {
    let mut lines = vec![match (self.free_bytes, self.min_free) {
      (Some(free), Some(min)) => format!("{machine}: {} free, the keeper frees space below {}", describe_size(free), describe_size(min)),
      (Some(free), None) => format!("{machine}: {} free, no minimum (`branchdeck.leaseMinFree`): the keeper frees nothing", describe_size(free)),
      (None, _) => format!("{machine}: the free space is unknown"),
    }];
    for pool in &self.pools {
      let name = pool.repository.as_deref().unwrap_or(&pool.git_common_dir);
      let past = if pool.past_limit == 0 {
        String::new()
      } else {
        format!(", {} free past it", pool.past_limit)
      };
      lines.push(format!(
        "  {name}: {} in {} slot(s), limit {}{past}",
        describe_size(pool.bytes),
        pool.slots.len(),
        pool.max_slots
      ));
      let bases: u64 = pool.checkout_bases.iter().map(|base| base.bytes).sum();
      if bases > 0 {
        lines.push(format!("    the Bazel output bases of the main worktree: {}", describe_size(bases)));
      }
      for slot in &pool.slots {
        let source = match slot.walk {
          Some(walk) => walk_words(walk, slot.parts),
          None if slot.cached => "cached".to_owned(),
          None if slot.measured_at == 0 => "uncached".to_owned(),
          None => "measured".to_owned(),
        };
        lines.push(format!("    {}: {} ({source}, {})", slot.slot, describe_size(slot.bytes), measured_age(slot.measured_at)));
      }
    }
    if !self.orphans.is_empty() {
      let bytes: u64 = self.orphans.iter().map(|base| base.bytes).sum();
      lines.push(format!("  {} output base(s) of gone slots: {} (`bd-host trim`)", self.orphans.len(), describe_size(bytes)));
    }
    if let Some(objects) = &self.objects {
      lines.push(format!(
        "  the objects of the artifact sets: {} in {} object(s), at most {} (`branchdeck.hostObjectCacheMaxSize`)",
        describe_size(objects.bytes),
        objects.objects,
        describe_size(objects.max_bytes)
      ));
    }
    lines.push(format!("  measured in {} ms", self.ms));
    lines
  }

  pub fn of(usage: &DiskUsage) -> Self {
    let pools: Vec<PoolReport> = usage
      .pools
      .iter()
      .map(|pool| PoolReport {
        git_common_dir: pool.git_common_dir.clone(),
        repository: pool.repository.clone(),
        max_slots: pool.max_slots,
        past_limit: pool.past_limit(),
        bytes: pool.bytes(),
        slots: pool
          .slots
          .iter()
          .map(|slot| SlotReport {
            slot: slot.name.clone(),
            path: slot.path.clone(),
            state: slot.state,
            holder: slot.holder.clone(),
            returned: slot.returned,
            bytes: slot.bytes(),
            worktree_bytes: slot.worktree,
            build: slot.build.iter().map(dir).collect(),
            output_bases: slot.output_bases.iter().map(base).collect(),
            measured_at: slot.measured_at,
            cached: slot.cached,
            walk: Some(slot.walk),
            parts: slot.parts,
            trims_next: slot.trims_next,
          })
          .collect(),
        checkout_bases: pool.checkout_bases.iter().map(base).collect(),
        trash_bytes: pool.trash_bytes,
        notes_bytes: pool.notes_bytes,
      })
      .collect();
    let orphans: Vec<BaseReport> = usage.orphans.iter().map(base).collect();
    Self {
      free_bytes: usage.free_bytes,
      min_free: usage.min_free,
      bytes: pools.iter().map(|pool| pool.bytes).sum::<u64>() + orphans.iter().map(|base| base.bytes).sum::<u64>(),
      pools,
      orphans,
      ms: u64::try_from(usage.elapsed.as_millis()).unwrap_or(u64::MAX),
      objects: None,
    }
  }
}

fn measured_age(measured_at: u64) -> String {
  if measured_at == 0 {
    return "not measured".to_owned();
  }
  let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs());
  let seconds = now.saturating_sub(measured_at);
  if seconds < 60 {
    "just now".to_owned()
  } else if seconds < 3600 {
    format!("{}m ago", seconds / 60)
  } else if seconds < 86400 {
    format!("{}h ago", seconds / 3600)
  } else {
    format!("{}d ago", seconds / 86400)
  }
}

#[cfg(test)]
#[path = "report_test.rs"]
mod report_test;
