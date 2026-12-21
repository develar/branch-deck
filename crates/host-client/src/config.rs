//! The files of the client in its directory, `~/.config/brd-host/` by default (openspec/specs/cli/host/spec.md, "The files"): the
//! identity of the client, one host file per alias in `hosts/<alias>.json` with the way to its agent (`Via`), one set of hosts per name in
//! `sets/<name>.json` (`brd-host set`), the last base of each affinity in `bases/<alias>/<affinity>`, and where each run
//! of the last 7 days went in `runs/<run>.json` (`RunOrigin`), by which `wait`, `follow` and the others find the host
//! and the checkout of a run from its id alone. Each directory has the mode 0700 and each file 0600, written whole through a rename
//! (`sync_utils::private_file`), so a reader never sees a part

use crate::setup_hint;
use host_link::identity::{Fingerprint, Identity, create_private_dir};
use host_link::profile::HostProfile;
use host_link::proto::is_run_id;
use host_link::refusal::{Code, Refusal};
use serde::{Deserialize, Serialize};
use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

/// What the client knows of one host: the pin of its agent and where it answered last
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostFile {
  /// The ssh alias that `setup` used, and the name of this file
  pub alias: String,
  /// The fingerprint of the agent. A connection to an agent that shows another certificate fails
  pub fingerprint: Fingerprint,
  pub port: u16,
  /// The host name of the alias from `ssh -G`, which the client resolves when no cached address answers
  pub hostname: String,
  /// The addresses that answered, the last one that answered first
  pub addresses: Vec<SocketAddr>,
  /// The main repository on the host. A leading `~/` is the home directory of the agent
  pub repo: String,
  /// How a connection reaches the agent; left out for `tcp`, so the file of a host over TCP keeps its shape
  #[serde(default, skip_serializing_if = "Via::is_tcp")]
  pub via: Via,
}

/// How the client reaches the agent of a host
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Via {
  /// Over TCP to the cached addresses and the addresses of the host name, or through the relay of `nc`
  #[default]
  Tcp,
  /// Through `ssh -W 127.0.0.1:<port> <alias>`, for a network that resets TLS on the port of the agent. TLS and the pins
  /// stay end to end: ssh carries only the encrypted bytes
  Ssh,
}

impl Via {
  pub const fn is_tcp(&self) -> bool {
    matches!(self, Self::Tcp)
  }
}

/// A set of hosts, `sets/<name>.json`: a run to its name goes to the member that the estimates of the members choose
/// (`crate::choose`). The file of a set, not the host file, says how a member takes runs, as `write_host` writes the
/// host file whole and a client of an older build would drop a field there
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct HostSet {
  /// The name of the set and of its file
  pub name: String,
  /// The members in the order of the fallback: a tie of the rank goes to the earlier one, and the first one may take
  /// any run
  pub members: Vec<SetMember>,
}

/// A member of a set of hosts
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SetMember {
  /// The alias of its host file
  pub alias: String,
  /// It takes a run only at once, or refuses it with `busy` and the run goes to the next member: a machine that a
  /// person works on, which keeps no queue (`RunSpec::admit_now`)
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub idle_only: bool,
}

/// Where a run of this client went, `runs/<run>.json`: the alias of the host that took it, the member of a set too, and
/// the root of the checkout (or working directory for `--no-repo`) that started it, whose records finish it
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunOrigin {
  pub alias: String,
  pub checkout: PathBuf,
  /// Whether the run was started with `--no-repo`, so its run files live in `client-runs/` instead of a git directory
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub no_repo: bool,
}

/// What the client cached from the last hello of one host, `profiles/<alias>.json`.
/// Kept apart from `hosts/<alias>.json` so `write_host` and older clients never drop it
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachedProfile {
  pub os: String,
  pub arch: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub version: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub profile: Option<HostProfile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
  dir: PathBuf,
}

impl Config {
  pub const fn new(dir: PathBuf) -> Self {
    Self { dir }
  }

  /// `.config/brd-host` in the home directory `home`
  pub fn in_home(home: &Path) -> Self {
    Self::new(home.join(".config").join("brd-host"))
  }

  /// The configuration of the user of this process
  pub fn of_user() -> Result<Self, Refusal> {
    std::env::home_dir()
      .filter(|home| !home.as_os_str().is_empty())
      .map(|home| Self::in_home(&home))
      .ok_or_else(|| Refusal::new(Code::Config, "this process has no home directory for ~/.config/brd-host"))
  }

  pub fn dir(&self) -> &Path {
    &self.dir
  }

  /// The identity of this client, made at the first call
  pub fn identity(&self) -> Result<Identity, Refusal> {
    Identity::load_or_create(&self.dir).map_err(|error| Refusal::new(Code::Config, format!("cannot read or make the client identity in {}: {error}", self.dir.display())))
  }

  /// The aliases of the host files (`hosts/<alias>.json`), sorted: every host that `setup` made ready
  pub fn aliases(&self) -> Vec<String> {
    self.json_names("hosts")
  }

  /// The names of the host sets (`sets/<name>.json`), sorted
  pub fn set_names(&self) -> Vec<String> {
    self.json_names("sets")
  }

  /// Every readable host set (`sets/<name>.json`), sorted by name
  pub fn sets(&self) -> Vec<HostSet> {
    self.set_names().into_iter().filter_map(|name| self.read_set(&name).ok().flatten()).collect()
  }

  /// Valid alias/set stems of `<sub >/*.json`, sorted
  fn json_names(&self, sub: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(self.dir.join(sub))
      .into_iter()
      .flatten()
      .flatten()
      .filter_map(|entry| entry.file_name().to_str()?.strip_suffix(".json").map(str::to_owned))
      .filter(|name| check_alias(name).is_ok())
      .collect();
    names.sort();
    names
  }

  pub fn host_path(&self, alias: &str) -> PathBuf {
    self.dir.join("hosts").join(format!("{alias}.json"))
  }

  pub fn read_host(&self, alias: &str) -> Result<HostFile, Refusal> {
    check_alias(alias)?;
    let path = self.host_path(alias);
    let text = match std::fs::read_to_string(&path) {
      Ok(text) => text,
      Err(error) if error.kind() == io::ErrorKind::NotFound => {
        return Err(Refusal::new(
          Code::NoHost,
          format!(
            "no host file {} and no set of hosts {} for {alias}; {}, and `brd-host set {alias} <alias>…` makes a set of hosts of that name",
            path.display(),
            self.set_path(alias).display(),
            setup_hint(alias)
          ),
        ));
      }
      Err(error) => return Err(Refusal::new(Code::BadHostFile, format!("cannot read {}: {error}", path.display()))),
    };
    let host: HostFile = serde_json::from_str(&text).map_err(|error| Refusal::new(Code::BadHostFile, format!("{} is not a host file: {error}", path.display())))?;
    if host.alias != alias {
      return Err(Refusal::new(
        Code::BadHostFile,
        format!("{} names the alias {:?}, not {alias:?}", path.display(), host.alias),
      ));
    }
    Ok(host)
  }

  /// Writes the host file whole, through a rename
  pub fn write_host(&self, host: &HostFile) -> Result<(), Refusal> {
    check_alias(&host.alias)?;
    let path = self.host_path(&host.alias);
    let mut text = serde_json::to_string_pretty(host).map_err(|error| Refusal::new(Code::Config, format!("cannot write {}: {error}", path.display())))?;
    text.push('\n');
    write_private(&path, &text)
  }

  pub fn set_path(&self, name: &str) -> PathBuf {
    self.dir.join("sets").join(format!("{name}.json"))
  }

  /// The set of hosts `name`, or `None` when it has no file
  pub fn read_set(&self, name: &str) -> Result<Option<HostSet>, Refusal> {
    check_alias(name)?;
    let path = self.set_path(name);
    let text = match std::fs::read_to_string(&path) {
      Ok(text) => text,
      Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
      Err(error) => return Err(Refusal::new(Code::BadHostFile, format!("cannot read {}: {error}", path.display()))),
    };
    let set: HostSet = serde_json::from_str(&text).map_err(|error| Refusal::new(Code::BadHostFile, format!("{} is not a set of hosts: {error}", path.display())))?;
    if set.name != name || set.members.is_empty() {
      return Err(Refusal::new(
        Code::BadHostFile,
        format!("{} names the set {:?} or no member, not the members of {name:?}", path.display(), set.name),
      ));
    }
    Ok(Some(set))
  }

  /// Writes the set of hosts whole, through a rename: its name is no alias of a host file, and each member is one, once
  pub fn write_set(&self, set: &HostSet) -> Result<(), Refusal> {
    check_alias(&set.name)?;
    if self.host_path(&set.name).exists() {
      return Err(Refusal::new(
        Code::Usage,
        format!(
          "{} is the alias of a host file ({}), so it cannot name a set",
          set.name,
          self.host_path(&set.name).display()
        ),
      ));
    }
    if set.members.is_empty() {
      return Err(Refusal::new(Code::Usage, format!("the set {} needs a member", set.name)));
    }
    for (index, member) in set.members.iter().enumerate() {
      self.read_host(&member.alias)?;
      if set.members[..index].iter().any(|earlier| earlier.alias == member.alias) {
        return Err(Refusal::new(Code::Usage, format!("the set {} names {} twice", set.name, member.alias)));
      }
    }
    let path = self.set_path(&set.name);
    let mut text = serde_json::to_string_pretty(set).map_err(|error| Refusal::new(Code::Config, format!("cannot write {}: {error}", path.display())))?;
    text.push('\n');
    write_private(&path, &text)
  }

  /// The set of hosts that `name` of a command line names: none when `name` has a host file, which comes first, or no
  /// set; a name of neither then refuses as an alias does, by its host file
  pub fn set_of(&self, name: &str) -> Result<Option<HostSet>, Refusal> {
    if check_alias(name).is_err() || self.host_path(name).exists() {
      return Ok(None);
    }
    self.read_set(name)
  }

  fn run_path(&self, run: &str) -> PathBuf {
    self.dir.join("runs").join(format!("{run}.json"))
  }

  /// The directory of local run files for `--no-repo` runs: `~/.config/brd-host/client-runs/`
  pub fn client_runs_dir(&self) -> PathBuf {
    self.dir.join("client-runs")
  }

  /// Notes where the run `run` went, before its start; the notes older than 7 days go first
  pub fn write_run(&self, run: &str, origin: &RunOrigin) -> Result<(), Refusal> {
    if !is_run_id(run) {
      return Err(Refusal::new(Code::Usage, format!("{run:?} cannot name a run")));
    }
    prune_older_than(&self.dir.join("runs"), crate::record::KEEP, &[]);
    let path = self.run_path(run);
    let mut text = serde_json::to_string_pretty(origin).map_err(|error| Refusal::new(Code::Config, format!("cannot write {}: {error}", path.display())))?;
    text.push('\n');
    write_private(&path, &text)
  }

  /// Where the run `run` went, or `None` when this client noted nothing of it, or nothing that it can read
  pub fn run_origin(&self, run: &str) -> Option<RunOrigin> {
    if !is_run_id(run) {
      return None;
    }
    let origin: RunOrigin = serde_json::from_str(&std::fs::read_to_string(self.run_path(run)).ok()?).ok()?;
    check_alias(&origin.alias).is_ok().then_some(origin)
  }

  /// The file of the base that the last base sync of `affinity` sent to the host of `alias`
  fn base_path(&self, alias: &str, affinity: &str) -> PathBuf {
    self.dir.join("bases").join(alias).join(affinity)
  }

  /// The commit that `write_base` recorded, or `None` when the file is missing or holds no commit
  pub fn base(&self, alias: &str, affinity: &str) -> Option<String> {
    if !is_run_id(alias) || !is_run_id(affinity) {
      return None;
    }
    let text = std::fs::read_to_string(self.base_path(alias, affinity)).ok()?;
    let commit = text.trim();
    let hex = commit.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    (hex && matches!(commit.len(), 40 | 64)).then(|| commit.to_owned())
  }

  /// Records the commit of the base of `affinity` on the host of `alias`, so the next run asks the host about it
  pub fn write_base(&self, alias: &str, affinity: &str, commit: &str) -> Result<(), Refusal> {
    check_alias(alias)?;
    if !is_run_id(affinity) {
      return Err(Refusal::new(Code::Usage, format!("the affinity {affinity:?} cannot name a file")));
    }
    write_private(&self.base_path(alias, affinity), &format!("{commit}\n"))
  }

  /// The cached profile file of `alias`: `profiles/<alias>.json`
  pub fn profile_path(&self, alias: &str) -> PathBuf {
    self.dir.join("profiles").join(format!("{alias}.json"))
  }

  /// The cached profile of `alias`, or `None` when missing, invalid alias, or unreadable/corrupt JSON
  pub fn read_profile(&self, alias: &str) -> Option<CachedProfile> {
    check_alias(alias).ok()?;
    let text = std::fs::read_to_string(self.profile_path(alias)).ok()?;
    serde_json::from_str(&text).ok()
  }

  /// Writes `profiles/<alias>.json` (0600) only when its content actually changed; returns whether the file was written
  pub fn write_profile(&self, alias: &str, cached: &CachedProfile) -> Result<bool, Refusal> {
    check_alias(alias)?;
    if self.read_profile(alias).as_ref() == Some(cached) {
      return Ok(false);
    }
    let path = self.profile_path(alias);
    let mut text = serde_json::to_string_pretty(cached).map_err(|error| Refusal::new(Code::Config, format!("cannot write {}: {error}", path.display())))?;
    text.push('\n');
    write_private(&path, &text)?;
    Ok(true)
  }
}

/// Removes files in `dir` whose modification time is at least `max_age` old. When `suffixes` is non-empty, only files
/// whose name ends with one of `suffixes` are removed
pub(crate) fn prune_older_than(dir: &Path, max_age: std::time::Duration, suffixes: &[&str]) {
  for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
    let old = entry
      .metadata()
      .and_then(|metadata| metadata.modified())
      .ok()
      .and_then(|modified| modified.elapsed().ok())
      .is_some_and(|age| age >= max_age);
    if !old {
      continue;
    }
    if suffixes.is_empty() || {
      let name = entry.file_name();
      let name = name.to_string_lossy();
      suffixes.iter().any(|suffix| name.ends_with(suffix))
    } {
      let _ = sync_utils::fs_retry::remove_file(entry.path());
    }
  }
}

/// Writes a file of the client: its directories 0700, the file 0600 through a rename. A failure is `config`
pub(crate) fn write_private(path: &Path, text: &str) -> Result<(), Refusal> {
  let cannot = |error: io::Error| Refusal::new(Code::Config, format!("cannot write {}: {error}", path.display()));
  let dir = path.parent().ok_or_else(|| cannot(io::Error::other("the path has no parent directory")))?;
  create_private_dir(dir).map_err(cannot)?;
  sync_utils::private_file::write_private(path, text.as_bytes()).map_err(cannot)
}

/// Refuses an alias that cannot name a host file: `[0-9A-Za-z._-]+`, at most 128 bytes, a letter or a digit first
pub fn check_alias(alias: &str) -> Result<(), Refusal> {
  if is_run_id(alias) {
    Ok(())
  } else {
    Err(Refusal::new(
      Code::Usage,
      format!("the alias {alias:?} cannot name a host file: use letters, digits, `.`, `_` and `-`"),
    ))
  }
}

#[cfg(test)]
#[path = "config_test.rs"]
mod config_test;
