//! The processes of a slot that its repository declares (`[slot]` of `.branchdeck.toml`, openspec/specs/cli/lease/spec.md):
//! a daemon that a tool of the repository starts in the slot and that serves only it, which a return, the get of a free
//! slot, a reclaim and a trim ask to exit as they ask a Bazel server (`servers`), and a daemon that only kept the working
//! directory of the command that started it, or that exits by itself, which keeps no slot busy (`ignore`).
//!
//! ```toml
//! [slot]
//! servers = [{ program = "language-daemon", args = ["serve"] }]
//! ignore = [{ program = "user-host", args = ["run"] }]
//! ```
//!
//! A rule names a program by the file name of its `argv[0]` (its command name when the argv can't be read) and a prefix
//! of its arguments, never a pattern of the command line: a search for the text of a rule in the slot (`rg`, `tail`) is
//! no server. A process with a controlling terminal (a shell of the user) or whose start is unknown is never one, nor
//! ignored. The table is read from the main worktree of the repository only, never from a slot, whose file the last
//! lease may have changed: a commit that lands changes it. A table that does not parse is a warning and declares
//! nothing; another table of the file stays unread, as `lease_clean` leaves this one.

use crate::lease_clean::{BRANCH_DECK_FILE, read_parsed};
use anyhow::{Result, anyhow, bail};
use std::path::Path;
use sync_utils::process_scan::ProcessInfo;
use tracing::warn;

/// The table of `.branchdeck.toml`
const TABLE: &str = "slot";

/// A program and the first of its arguments
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessRule {
  /// The file name of `argv[0]`
  pub program: String,
  /// The arguments that follow it first, in order; none matches any
  pub args: Vec<String>,
}

impl ProcessRule {
  /// Whether `process` runs the program with these arguments first, has no controlling terminal and a known start
  pub fn matches(&self, process: &ProcessInfo) -> bool {
    if process.terminal || process.started.is_none() {
      return false;
    }
    let Some((program, args)) = process.argv.split_first() else {
      return self.args.is_empty() && process.name == self.program;
    };
    Path::new(program).file_name().is_some_and(|name| *name == *self.program) && args.starts_with(&self.args)
  }

  /// The rule as one line, as an output names it: `program arg…`
  pub fn describe(&self) -> String {
    let mut line = self.program.clone();
    for arg in &self.args {
      line.push(' ');
      line.push_str(arg);
    }
    line
  }
}

/// The `[slot]` table: the servers of a slot and the processes that keep none busy
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlotConfig {
  pub servers: Vec<ProcessRule>,
  pub ignore: Vec<ProcessRule>,
}

/// What a rule of the table makes of a process of a slot
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Declared<'a> {
  Server(&'a ProcessRule),
  Ignored(&'a ProcessRule),
}

impl SlotConfig {
  /// The table of the main worktree of the repository of `git_common_dir`, with why it declares nothing when it does not
  /// parse; empty for a bare repository and without the file
  pub fn of_pool(git_common_dir: &Path) -> (Self, Option<String>) {
    let Some(checkout) = crate::trim::main_worktree(git_common_dir) else {
      return (Self::default(), None);
    };
    match read_parsed(&checkout.join(BRANCH_DECK_FILE), parse_slot_config) {
      Ok(config) => (config.unwrap_or_default(), None),
      Err(error) => {
        let warning = format!("{error:#}");
        warn!(checkout = %checkout.display(), error = %warning, "the [slot] table declares nothing");
        (Self::default(), Some(warning))
      }
    }
  }

  /// The rule that makes `process` a server of its slot or one that keeps it not busy; a server rule first
  pub fn declared(&self, process: &ProcessInfo) -> Option<Declared<'_>> {
    if let Some(rule) = self.servers.iter().find(|rule| rule.matches(process)) {
      return Some(Declared::Server(rule));
    }
    self.ignore.iter().find(|rule| rule.matches(process)).map(Declared::Ignored)
  }

  /// The rule of `servers` that `process` matches
  pub fn server(&self, process: &ProcessInfo) -> Option<&ProcessRule> {
    match self.declared(process)? {
      Declared::Server(rule) => Some(rule),
      Declared::Ignored(_) => None,
    }
  }

  /// Whether `process` keeps no slot busy (`ignore`)
  pub fn ignores(&self, process: &ProcessInfo) -> bool {
    matches!(self.declared(process), Some(Declared::Ignored(_)))
  }
}

/// The `[slot]` table of the text of a `.branchdeck.toml`; empty without one. An unknown key, a rule that is no table,
/// an unknown key of a rule, or a `program` that is empty or holds a path is an error
pub fn parse_slot_config(text: &str) -> Result<SlotConfig> {
  let mut table: toml::Table = text.parse()?;
  let Some(slot) = table.remove(TABLE) else { return Ok(SlotConfig::default()) };
  let toml::Value::Table(slot) = slot else { bail!("`{TABLE}` is not a table") };
  if let Some(key) = slot.keys().find(|key| *key != "servers" && *key != "ignore") {
    bail!("unknown key {TABLE}.{key}; [{TABLE}] has only `servers` and `ignore`");
  }
  Ok(SlotConfig {
    servers: rules(&slot, "servers")?,
    ignore: rules(&slot, "ignore")?,
  })
}

fn rules(slot: &toml::Table, key: &str) -> Result<Vec<ProcessRule>> {
  let Some(value) = slot.get(key) else { return Ok(Vec::new()) };
  let toml::Value::Array(items) = value else { bail!("{TABLE}.{key} is not an array") };
  items
    .iter()
    .enumerate()
    .map(|(index, item)| rule(item).map_err(|error| anyhow!("{TABLE}.{key}[{index}]: {error}")))
    .collect()
}

fn rule(item: &toml::Value) -> Result<ProcessRule> {
  let toml::Value::Table(rule) = item else {
    bail!("a rule is a table: {{ program = \"name\", args = [\"first\"] }}")
  };
  if let Some(key) = rule.keys().find(|key| *key != "program" && *key != "args") {
    bail!("unknown key {key}; a rule has only `program` and `args`");
  }
  let Some(toml::Value::String(program)) = rule.get("program") else {
    bail!("`program` is a string")
  };
  if program.is_empty() || program.contains(['/', '\\']) {
    bail!("`program` {program:?} is the file name of a program, without a directory");
  }
  let args = match rule.get("args") {
    None => Vec::new(),
    Some(toml::Value::Array(args)) => args
      .iter()
      .map(|arg| match arg {
        toml::Value::String(arg) => Ok(arg.clone()),
        _ => Err(anyhow!("`args` holds strings only")),
      })
      .collect::<Result<_>>()?,
    Some(_) => bail!("`args` is an array of strings"),
  };
  Ok(ProcessRule { program: program.clone(), args })
}

#[cfg(test)]
#[path = "slot_config_test.rs"]
mod slot_config_test;
