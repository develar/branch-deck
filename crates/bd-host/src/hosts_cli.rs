//! Multi-host CLI commands and reports (`hosts`, `hello`, `runs`, `disk`, `trim`, `stats`).
//!
//! All multi-host fan-out runs concurrently inside a single Tokio runtime (`host_client::hosts::for_each_host`),
//! preserving deterministic sorted alias order.

use crate::cli::{Out, block_on, client, end_on_interrupt, refuse, say, short, this_build};
use host_client::config::{SetMember, Via};
use host_client::host::AgentInfo;
use host_client::hosts::{HostEntry, HostsReport, for_each_host};
use host_client::phases::run_lines;
use host_client::report::{HelloRefusal, HelloReport, REPORT_SCHEMA};
use host_client::run::HostRuns;
use host_client::{Build, Client, request_exit};
use host_link::profile::HostProfile;
use host_link::proto::Stream;
use host_link::refusal::Refusal;
use serde::Serialize;
use std::fmt::Write as _;

/// `brd-host hosts [--refresh] [--json]`
pub(crate) fn hosts(refresh: bool, json: bool, out: &Out) -> Result<u8, Refusal> {
  let output = |stream: Stream, bytes: &[u8]| out.output(stream, bytes);
  let client = client(&output, &say)?;
  let report = if refresh { block_on(client.hosts_refreshed())? } else { client.hosts_cached() };
  if json {
    out.json(&report);
  } else {
    for line in hosts_lines(&report) {
      out.line(&line);
    }
  }
  if refresh
    && !report.hosts.is_empty()
    && report.hosts.iter().all(|host| host.refusal.is_some())
    && let Some(refusal) = report.hosts.iter().find_map(|host| host.refusal.as_ref())
  {
    return Err(refusal.clone());
  }
  Ok(0)
}

/// Human-readable lines of `brd-host hosts`
pub(crate) fn hosts_lines(report: &HostsReport) -> Vec<String> {
  if report.hosts.is_empty() && report.sets.is_empty() {
    return vec!["no host: `brd-host setup <alias>` makes one ready".to_owned()];
  }
  let mut lines = Vec::new();
  if !report.sets.is_empty() {
    lines.push("sets:".to_owned());
    for set in &report.sets {
      lines.push(format!("  {}: {}", set.name, set_members_text(&set.members)));
    }
  }
  if !report.hosts.is_empty() {
    if !lines.is_empty() {
      lines.push(String::new());
    }
    lines.push("hosts:".to_owned());
    for (index, host) in report.hosts.iter().enumerate() {
      if index > 0 {
        lines.push(String::new());
      }
      lines.extend(host_entry_lines(host));
    }
  }
  lines
}

/// Human-readable member list of a host set, e.g. `studio, local (only at once)`
pub(crate) fn set_members_text(members: &[SetMember]) -> String {
  members
    .iter()
    .map(|member| {
      if member.idle_only {
        format!("{} (only at once)", member.alias)
      } else {
        member.alias.clone()
      }
    })
    .collect::<Vec<_>>()
    .join(", ")
}

fn host_entry_lines(host: &HostEntry) -> Vec<String> {
  let mut header = format!("  {}", host.alias);
  match (&host.os, &host.arch) {
    (Some(os), Some(arch)) => {
      let _ = write!(header, "  {os}/{arch}");
    }
    _ => {
      header.push_str("  (not yet probed — run `brd-host hosts --refresh`)");
    }
  }
  if let Some(profile) = &host.profile
    && let Some(hw) = hardware_summary(profile)
  {
    let _ = write!(header, "  {hw}");
  }
  if !host.hostname.is_empty() {
    let _ = write!(header, "  {}", host.hostname);
  }
  if host.via == Via::Ssh {
    header.push_str(" (via ssh)");
  }
  let mut lines = vec![header];
  if let Some(profile) = &host.profile {
    push_profile_details(&mut lines, profile, "    ");
  }
  if let Some(refusal) = &host.refusal {
    lines.push(format!("    error: {}", refusal.message));
  }
  lines
}

fn hardware_summary(profile: &HostProfile) -> Option<String> {
  let mut parts = Vec::new();
  if let Some(cores) = profile.cores {
    parts.push(format!("{cores} cores"));
  }
  if let Some(memory_mib) = profile.memory_mib {
    parts.push(format_memory_mib(memory_mib));
  }
  (!parts.is_empty()).then(|| parts.join(", "))
}

fn format_memory_mib(memory_mib: u64) -> String {
  if memory_mib >= 1024 {
    format!("{} GiB", memory_mib.saturating_add(512) / 1024)
  } else {
    format!("{memory_mib} MiB")
  }
}

fn push_profile_details(lines: &mut Vec<String>, profile: &HostProfile, indent: &str) {
  if let Some(summary) = &profile.summary {
    lines.push(format!("{indent}{summary}"));
  }
  if !profile.capabilities.is_empty() {
    lines.push(format!("{indent}capabilities: {}", profile.capabilities.join(", ")));
  }
  if let Some(notes) = &profile.notes {
    let mut note_lines = notes.lines();
    if let Some(first) = note_lines.next() {
      let rest: Vec<&str> = note_lines.collect();
      if rest.is_empty() {
        lines.push(format!("{indent}notes: {first}"));
      } else {
        lines.push(format!("{indent}notes:"));
        lines.push(format!("{indent}  {first}"));
        for line in rest {
          if line.is_empty() {
            lines.push(String::new());
          } else {
            lines.push(format!("{indent}  {line}"));
          }
        }
      }
    }
  }
}

/// `brd-host hello`
pub(crate) fn hello(alias: &str, json: bool, out: &Out) -> Result<u8, Refusal> {
  let output = |stream: Stream, bytes: &[u8]| out.output(stream, bytes);
  // the SHA-256 once the agent answered: a refused hello compares no build
  let answer: Result<(AgentInfo, Build), Refusal> = client(&output, &say).and_then(|client| Ok((block_on(client.hello(alias))??, this_build())));
  match answer {
    Ok((info, build)) => {
      let report = HelloReport::new(alias, &info, &build);
      if json {
        out.line(report.line().trim_end());
      } else {
        out.line(&hello_text(&report));
      }
      Ok(0)
    }
    Err(refusal) if json => {
      out.line(HelloRefusal::new(alias, &refusal).line().trim_end());
      refuse(&refusal);
      Ok(request_exit(&refusal).code())
    }
    Err(refusal) => Err(refusal),
  }
}

pub(crate) fn hello_text(report: &HelloReport) -> String {
  let agent = &report.agent;
  let build = agent.build.as_deref().map_or("an unknown build", short);
  let features = if agent.features.is_empty() { "none".to_owned() } else { agent.features.join(", ") };
  let mut text = format!(
    "brd-host {} (build {build}) answers on {} ({} {}), schema {}, features: {features}",
    agent.version, report.address, agent.os, agent.arch, agent.schema
  );
  if let Some(profile) = &agent.profile {
    if let Some(hw) = hardware_summary(profile) {
      let _ = write!(text, "\nhardware: {hw}");
    }
    let mut details = Vec::new();
    push_profile_details(&mut details, profile, "");
    for line in details {
      let _ = write!(text, "\n{line}");
    }
  }
  if !report.same_build {
    let _ = write!(
      text,
      "\nthis client is brd-host {} (build {}): `brd-host upgrade {}` sends this build",
      report.client.version,
      report.client.build.as_deref().map_or("unknown", short),
      report.alias
    );
  }
  text
}

/// The lines of `brd-host runs` of one host: its runs, how many the list leaves out, then its heavy turn
pub(crate) fn runs_lines(host: &HostRuns, alias: &str) -> Result<Vec<String>, Refusal> {
  let mut lines = run_lines(&host.runs, alias);
  if host.runs.is_empty() {
    lines.insert(0, format!("no runs on {alias}"));
  }
  if let Some(count) = host.left_out {
    lines.push(format!("{count} more runs, which ended before these, are not in the list: it is one message of the agent"));
  }
  match &host.heavy {
    Some(heavy) => lines.extend(host_agent::turn::lines(heavy)?),
    None => lines.push(format!(
      "the agent on {alias} names no heavy turn: it predates heavy runs (`brd-host upgrade {alias}` sends this build), or its log says why it cannot read it"
    )),
  }
  Ok(lines)
}

/// `brd-host runs` across every host in parallel
pub(crate) fn runs_all(json: bool, out: &Out) -> Result<u8, Refusal> {
  each_host(
    None,
    json,
    out,
    &async |client: &Client<'_>, alias: &str| {
      let host = client.runs(alias).await?;
      let mut report = serde_json::json!({ "runs": host.runs, "heavy": host.heavy });
      if let Some(count) = host.left_out {
        report["left_out"] = count.into();
      }
      Ok(report)
    },
    |report, alias| {
      let host = HostRuns {
        runs: serde_json::from_value(report["runs"].clone())?,
        heavy: Some(report["heavy"].clone()).filter(|heavy| !heavy.is_null()),
        left_out: serde_json::from_value(report["left_out"].clone())?,
      };
      let lines = runs_lines(&host, alias).map_err(serde::de::Error::custom)?;
      Ok(std::iter::once(format!("{alias}:")).chain(lines).collect())
    },
  )
}

/// `brd-host disk`: the report of each host (`each_host`)
pub(crate) fn disk(alias: Option<&str>, fresh: bool, json: bool, out: &Out) -> Result<u8, Refusal> {
  each_host(
    alias,
    json,
    out,
    &async |client: &Client<'_>, alias: &str| client.disk(alias, fresh).await,
    |report, alias| serde_json::from_value::<pool_disk::report::DiskReport>(report.clone()).map(|report| report.lines(alias)),
  )
}

/// `brd-host trim`: the trim of each host (`each_host`)
pub(crate) fn trim(alias: Option<&str>, max: Option<usize>, plan: bool, json: bool, out: &Out) -> Result<u8, Refusal> {
  if !plan {
    end_on_interrupt("Ctrl+C, SIGTERM or SIGHUP ends this process; the trim goes on on the host");
  }
  each_host(
    alias,
    json,
    out,
    &async |client: &Client<'_>, alias: &str| client.trim(alias, max, plan).await,
    |report, alias| serde_json::from_value::<pool_disk::trim_report::TrimReport>(report.clone()).map(|report| report.lines(alias)),
  )
}

/// `brd-host stats`: the summary of each host (`each_host`)
pub(crate) fn stats(alias: Option<&str>, days: u32, json: bool, out: &Out) -> Result<u8, Refusal> {
  each_host(
    alias,
    json,
    out,
    &async |client: &Client<'_>, alias: &str| client.stats(alias, days).await,
    host_agent::history::report_lines,
  )
}

/// One request to `alias`, else to every host of the client concurrently in one runtime, its JSON answer printed as
/// `lines` of its report read it; a host that does not answer, or whose agent lacks the feature, names its refusal and
/// the others go on. Exit 0 when one answered, else the exit of the refusal
fn each_host(
  alias: Option<&str>,
  json: bool,
  out: &Out,
  ask: &impl AsyncFn(&Client<'_>, &str) -> Result<serde_json::Value, Refusal>,
  lines: impl Fn(&serde_json::Value, &str) -> serde_json::Result<Vec<String>>,
) -> Result<u8, Refusal> {
  let output = |stream: Stream, bytes: &[u8]| out.output(stream, bytes);
  let client = client(&output, &say)?;
  let aliases = match alias {
    Some(alias) => vec![alias.to_owned()],
    None => host_client::config::Config::of_user()?.aliases(),
  };
  let answers = block_on(for_each_host(&aliases, async |alias| ask(&client, alias).await))?;
  let hosts: Vec<HostAnswer> = answers
    .into_iter()
    .map(|(alias, answer)| match answer {
      Ok(report) => HostAnswer {
        alias,
        report: Some(report),
        refusal: None,
      },
      Err(refusal) => HostAnswer {
        alias,
        report: None,
        refusal: Some(refusal),
      },
    })
    .collect();
  if json {
    out.json(&HostsOutput {
      schema: REPORT_SCHEMA,
      hosts: &hosts,
    });
  } else if hosts.is_empty() {
    out.line("no host: `brd-host setup <alias>` makes one ready");
  } else {
    for host in &hosts {
      match (&host.report, &host.refusal) {
        (Some(report), _) => match lines(report, &host.alias) {
          Ok(lines) => lines.iter().for_each(|line| out.line(line)),
          Err(error) => out.line(&format!("{}: a report this build cannot read: {error}", host.alias)),
        },
        // a host that answers nothing is the error of the command when no other answered, said once
        (None, Some(refusal)) if hosts.iter().any(|host| host.report.is_some()) => out.line(&format!("{}: {}", host.alias, refusal.message)),
        (None, _) => {}
      }
    }
  }
  match hosts.iter().find_map(|host| host.refusal.as_ref()) {
    Some(refusal) if hosts.iter().all(|host| host.report.is_none()) => Err(refusal.clone()),
    _ => Ok(0),
  }
}

/// The answer of one host to `brd-host disk`, `brd-host trim` or `brd-host stats`, or why it has none
#[derive(Serialize)]
struct HostAnswer {
  alias: String,
  /// As `pool_disk::report::DiskReport`, `pool_disk::trim_report::TrimReport` or `lease_pool::host_history::StatsReport`
  /// writes it
  #[serde(skip_serializing_if = "Option::is_none")]
  report: Option<serde_json::Value>,
  #[serde(skip_serializing_if = "Option::is_none")]
  refusal: Option<Refusal>,
}

/// `brd-host disk --json`, `brd-host trim --json` and `brd-host stats --json`
#[derive(Serialize)]
struct HostsOutput<'a> {
  schema: u32,
  hosts: &'a [HostAnswer],
}
