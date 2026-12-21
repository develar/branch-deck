use super::*;
use crate::config::{Config, HostFile, HostSet, SetMember, Via};
use crate::testkit::{FakeAgent, FakeProcesses, Hello, MemoryNet, Script, UNHURRIED, build};
use host_link::profile::HostProfile;
use host_link::proto::feature;
use host_link::refusal::Code;
use pretty_assertions::assert_eq;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::Instant;

fn make_client(config: Config, net: Arc<MemoryNet>, processes: &FakeProcesses) -> Client<'_> {
  Client::new(config, build(), processes, &|_| {}, &|| 0)
    .with_net(crate::Net::Memory(net))
    .with_timing(UNHURRIED)
}

fn noop_script() -> Arc<Script> {
  Arc::new(|_, _| Box::pin(async {}))
}

/// `for_each_host` polls hosts concurrently (total time is max, not sum) and preserves deterministic alias order even
/// when a later alias finishes first.
#[tokio::test(start_paused = true)]
async fn for_each_host_runs_in_parallel_and_preserves_order() {
  let aliases = vec!["alpha".to_owned(), "beta".to_owned(), "gamma".to_owned()];
  let started = Instant::now();
  let results = for_each_host(&aliases, async |alias| {
    let delay = match alias {
      "alpha" => Duration::from_millis(300),
      "beta" => Duration::from_millis(50),
      _ => Duration::from_millis(150),
    };
    tokio::time::sleep(delay).await;
    if alias == "beta" {
      Err(Refusal::new(Code::Unreachable, "beta is down"))
    } else {
      Ok(format!("ok:{alias}"))
    }
  })
  .await;

  assert_eq!(started.elapsed(), Duration::from_millis(300), "all hosts ran concurrently");
  assert_eq!(results.len(), 3);
  assert_eq!(results[0], ("alpha".to_owned(), Ok("ok:alpha".to_owned())));
  assert_eq!(results[1].0, "beta");
  assert_eq!(results[1].1.as_ref().unwrap_err().code, Code::Unreachable);
  assert_eq!(results[2], ("gamma".to_owned(), Ok("ok:gamma".to_owned())));
}

/// `hosts_cached` reads sets and cached/uncached hosts locally without touching the network.
#[tokio::test(start_paused = true)]
async fn hosts_cached_reads_sets_and_profiles_without_network() {
  let dir = tempfile::tempdir().unwrap();
  let config = Config::new(dir.path().to_path_buf());
  let identity = config.identity().unwrap();
  let net = Arc::new(MemoryNet::default());
  let processes = FakeProcesses::default();

  let studio_agent = FakeAgent::start_on(Arc::clone(&net), &identity, Hello::default(), noop_script());
  config
    .write_host(&HostFile {
      alias: "studio".to_owned(),
      fingerprint: studio_agent.identity.fingerprint(),
      port: studio_agent.address.port(),
      hostname: "studio.local".to_owned(),
      addresses: vec![studio_agent.address],
      repo: "~/projects/idea-1".to_owned(),
      via: Via::Tcp,
    })
    .unwrap();
  config
    .write_host(&HostFile {
      alias: "app30".to_owned(),
      fingerprint: studio_agent.identity.fingerprint(),
      port: 7742,
      hostname: "app30.example".to_owned(),
      addresses: vec![],
      repo: "~/projects/idea-1".to_owned(),
      via: Via::Ssh,
    })
    .unwrap();
  config
    .write_set(&HostSet {
      name: "any".to_owned(),
      members: vec![
        SetMember {
          alias: "studio".to_owned(),
          idle_only: false,
        },
        SetMember {
          alias: "app30".to_owned(),
          idle_only: true,
        },
      ],
    })
    .unwrap();
  let studio_profile = HostProfile {
    cores: Some(24),
    memory_mib: Some(196_608),
    summary: Some("Mac Studio".to_owned()),
    capabilities: vec!["macos".to_owned()],
    notes: Some("keep /Volumes/ssd mounted".to_owned()),
  };
  config
    .write_profile(
      "studio",
      &CachedProfile {
        os: "macos".to_owned(),
        arch: "aarch64".to_owned(),
        version: Some("0.37.0".to_owned()),
        profile: Some(studio_profile.clone()),
      },
    )
    .unwrap();

  let client = make_client(config, net, &processes);
  let report = client.hosts(false).await;
  assert_eq!(report.schema, REPORT_SCHEMA);
  assert_eq!(report.sets.len(), 1);
  assert_eq!(report.sets[0].name, "any");
  // sorted by alias: app30, studio
  assert_eq!(report.hosts.len(), 2);
  assert_eq!(report.hosts[0].alias, "app30");
  assert_eq!(report.hosts[0].via, Via::Ssh);
  assert_eq!(report.hosts[0].os, None);
  assert_eq!(report.hosts[0].profile, None);
  assert_eq!(report.hosts[0].refusal, None);

  assert_eq!(report.hosts[1].alias, "studio");
  assert_eq!(report.hosts[1].os.as_deref(), Some("macos"));
  assert_eq!(report.hosts[1].arch.as_deref(), Some("aarch64"));
  assert_eq!(report.hosts[1].profile.as_ref(), Some(&studio_profile));
  assert_eq!(report.hosts[1].refusal, None);
  assert_eq!(studio_agent.requests().len(), 0, "cached mode made no network calls");
}

/// `hosts_refreshed` probes all hosts concurrently, updates cached profiles, and marks unreachable hosts without
/// interrupting the others (preserving any previously cached profile of the unreachable host).
#[tokio::test(start_paused = true)]
async fn hosts_refreshed_updates_reachable_and_marks_unreachable() {
  let dir = tempfile::tempdir().unwrap();
  let config = Config::new(dir.path().to_path_buf());
  let identity = config.identity().unwrap();
  let net = Arc::new(MemoryNet::default());
  let processes = FakeProcesses::default();

  let fresh_profile = HostProfile {
    cores: Some(128),
    memory_mib: Some(773_120),
    summary: Some("Linux server".to_owned()),
    capabilities: vec!["fast-net".to_owned(), "windows-vm".to_owned()],
    notes: Some("ssh winvm".to_owned()),
  };
  let hello = Hello {
    os: "linux".to_owned(),
    arch: "x86_64".to_owned(),
    features: vec![feature::PROFILE.to_owned()],
    profile: Some(fresh_profile.clone()),
    ..Hello::default()
  };
  let app30_agent = FakeAgent::start_on(Arc::clone(&net), &identity, hello, noop_script());
  config
    .write_host(&HostFile {
      alias: "app30".to_owned(),
      fingerprint: app30_agent.identity.fingerprint(),
      port: app30_agent.address.port(),
      hostname: "app30.example".to_owned(),
      addresses: vec![app30_agent.address],
      repo: "~/projects/idea-1".to_owned(),
      via: Via::Tcp,
    })
    .unwrap();

  // Dead host with a previously cached profile
  let dead_addr = "127.0.0.1:1".parse().unwrap();
  config
    .write_host(&HostFile {
      alias: "studio".to_owned(),
      fingerprint: app30_agent.identity.fingerprint(),
      port: 1,
      hostname: "studio.invalid".to_owned(),
      addresses: vec![dead_addr],
      repo: "~/projects/idea-1".to_owned(),
      via: Via::Tcp,
    })
    .unwrap();
  config
    .write_profile(
      "studio",
      &CachedProfile {
        os: "macos".to_owned(),
        arch: "aarch64".to_owned(),
        version: Some("0.37.0".to_owned()),
        profile: Some(HostProfile::hardware_only(Some(24), Some(196_608))),
      },
    )
    .unwrap();

  let client = make_client(config.clone(), net, &processes);
  let report = client.hosts(true).await;

  assert_eq!(report.hosts.len(), 2);
  // app30 succeeded and updated cache
  assert_eq!(report.hosts[0].alias, "app30");
  assert_eq!(report.hosts[0].os.as_deref(), Some("linux"));
  assert_eq!(report.hosts[0].arch.as_deref(), Some("x86_64"));
  assert_eq!(report.hosts[0].profile.as_ref(), Some(&fresh_profile));
  assert_eq!(report.hosts[0].refusal, None);
  assert_eq!(config.read_profile("app30").and_then(|cached| cached.profile), Some(fresh_profile));

  // studio failed, keeps cached fields, and carries its refusal
  assert_eq!(report.hosts[1].alias, "studio");
  assert_eq!(report.hosts[1].os.as_deref(), Some("macos"));
  assert_eq!(report.hosts[1].profile.as_ref().and_then(|profile| profile.cores), Some(24));
  assert!(report.hosts[1].refusal.is_some(), "unreachable host records refusal");
}
