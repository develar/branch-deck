//! Parallel multi-host fan-out (`for_each_host`) and host/set inventory (`brd-host hosts [--refresh] [--json]`).
//!
//! By default `Client::hosts(false)` reads only local configuration (`hosts/`, `sets/`, `profiles/`) with zero network
//! traffic. With `refresh = true` it probes every registered host concurrently with `hello`, updating `profiles/<alias>.json`
//! on each answer and recording `refusal` for unreachable hosts without interrupting the rest.

use crate::Client;
use crate::config::{CachedProfile, HostFile, HostSet, Via};
use crate::host::AgentInfo;
use crate::report::REPORT_SCHEMA;
use futures_util::future::join_all;
use host_link::profile::HostProfile;
use host_link::refusal::Refusal;
use serde::{Deserialize, Serialize};

/// Runs `ask` against every alias in `aliases` concurrently on the current runtime, preserving the order of `aliases`.
pub async fn for_each_host<T>(aliases: &[String], ask: impl AsyncFn(&str) -> Result<T, Refusal>) -> Vec<(String, Result<T, Refusal>)> {
  let futures = aliases.iter().map(|alias| async { (alias.clone(), ask(alias).await) });
  join_all(futures).await
}

/// The inventory of registered host sets and hosts (`brd-host hosts [--refresh] [--json]`)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HostsReport {
  pub schema: u32,
  pub sets: Vec<HostSet>,
  pub hosts: Vec<HostEntry>,
}

/// One registered host in `HostsReport`
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HostEntry {
  pub alias: String,
  pub hostname: String,
  pub repo: String,
  #[serde(default, skip_serializing_if = "Via::is_tcp")]
  pub via: Via,
  /// OS reported by the agent's hello (fresh or cached)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub os: Option<String>,
  /// CPU architecture reported by the agent's hello (fresh or cached)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub arch: Option<String>,
  /// Agent version reported by the agent's hello (fresh or cached)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub version: Option<String>,
  /// Hardware facts and operator profile (fresh or cached)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub profile: Option<HostProfile>,
  /// Error from `--refresh` or a corrupt host file; cached fields above remain when available
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub refusal: Option<Refusal>,
}

impl HostEntry {
  fn from_host_and_cache(alias: String, host: Result<HostFile, Refusal>, cached: Option<CachedProfile>) -> Self {
    let (hostname, repo, via, refusal) = match host {
      Ok(file) => (file.hostname, file.repo, file.via, None),
      Err(error) => (String::new(), String::new(), Via::Tcp, Some(error)),
    };
    let (os, arch, version, profile) = match cached {
      Some(cached) => (Some(cached.os), Some(cached.arch), cached.version, cached.profile),
      None => (None, None, None, None),
    };
    Self {
      alias,
      hostname,
      repo,
      via,
      os,
      arch,
      version,
      profile,
      refusal,
    }
  }

  fn apply_hello(&mut self, info: AgentInfo) {
    self.os = Some(info.os);
    self.arch = Some(info.arch);
    self.version = Some(info.version);
    self.profile = info.profile;
    self.refusal = None;
  }
}

impl Client<'_> {
  /// Returns the registered sets and hosts from local configuration and cached profiles without network traffic.
  pub fn hosts_cached(&self) -> HostsReport {
    let sets = self.config.sets();
    let hosts = self
      .config
      .aliases()
      .into_iter()
      .map(|alias| {
        let host = self.config.read_host(&alias);
        let cached = self.config.read_profile(&alias);
        HostEntry::from_host_and_cache(alias, host, cached)
      })
      .collect();
    HostsReport {
      schema: REPORT_SCHEMA,
      sets,
      hosts,
    }
  }

  /// Probes every registered host in parallel with `hello` (updating `profiles/<alias>.json`) and returns the report.
  /// An unreachable host keeps any previously cached metadata and records its `refusal` without stopping the others.
  pub async fn hosts_refreshed(&self) -> HostsReport {
    let sets = self.config.sets();
    let aliases = self.config.aliases();
    let answers = for_each_host(&aliases, async |alias| self.hello(alias).await).await;
    let hosts = answers
      .into_iter()
      .map(|(alias, answer)| {
        let host = self.config.read_host(&alias);
        let cached = self.config.read_profile(&alias);
        let mut entry = HostEntry::from_host_and_cache(alias, host, cached);
        match answer {
          Ok(info) => entry.apply_hello(info),
          Err(refusal) => entry.refusal = Some(refusal),
        }
        entry
      })
      .collect();
    HostsReport {
      schema: REPORT_SCHEMA,
      sets,
      hosts,
    }
  }

  /// Returns registered sets and hosts, either from the local cache (`refresh = false`) or by probing all hosts in
  /// parallel (`refresh = true`).
  pub async fn hosts(&self, refresh: bool) -> HostsReport {
    if refresh { self.hosts_refreshed().await } else { self.hosts_cached() }
  }
}

#[cfg(test)]
#[path = "hosts_test.rs"]
mod hosts_test;
