//! The protocol host-link: one hello and one request per connection, over TLS 1.3 (openspec/specs/cli/host/spec.md, "The link").
//!
//! Each connection starts with `Request::Hello` and its `Reply::Hello`, so a client learns at once that the agent speaks
//! another schema. Then the client sends one more request. The replies of each request are listed on it. Any request
//! can be answered by `Reply::Refused` instead.
//!
//! A request that waits, for a slot, for a lock or for git, gets `Reply::Heartbeat` every `HEARTBEAT_SECONDS` before its
//! last reply. A client resets its read deadline at each heartbeat, so a short deadline holds for every request.
//!
//! A run lives on the agent, not on the connection. `Request::Start` answers at once, and `Request::Follow` reads the
//! output from an offset, so a client that lost its connection follows again from the last offset it saw.
//!
//! A change that an older end cannot read raises `SCHEMA_VERSION`. A new optional field that an older end ignores stays
//! within the schema, such as `Piece::partial`: the older end reads the message as before. The hello,
//! `Request::Upgrade`, `Reply::Upgraded` and `VersionLine` keep their shapes, so the agent of a host takes the next
//! binary over the link

use crate::profile::HostProfile;
use crate::refusal::{Code, Refusal};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use sync_utils::cores::Cores;
use sync_utils::host_ref_name::is_host_ref_name;

/// The schema of the protocol. A change that an older end cannot read raises it. The hello of another schema refuses
/// with `schema`
pub const SCHEMA_VERSION: u32 = 1;

/// The TCP port of `brd-host serve`
pub const DEFAULT_PORT: u16 = 7742;

/// The executable name of the remote-runs client and agent
pub const HOST_NAME: &str = "brd-host";
/// The name of the previous executable, for safe migration
pub const LEGACY_HOST_NAME: &str = "bd-host";
/// The label of the `LaunchAgent` that starts `brd-host serve` on a macOS host
pub const LAUNCHD_LABEL: &str = "com.jetbrains.brd-host";
/// The previous label, for removing a `LaunchAgent` written by `bd-host setup`
pub const LEGACY_LAUNCHD_LABEL: &str = "com.jetbrains.bd-host";
/// The user unit of systemd that starts `brd-host serve` on a Linux host
pub const SYSTEMD_UNIT: &str = "brd-host.service";
/// The brd-host of the Linux package of Branch Deck (deb and rpm), which `setup` and `upgrade` take for a Linux host
/// when the client is a binary of another platform
pub const PACKAGE_BINARY: &str = "/usr/bin/brd-host";

/// How often the agent sends `Reply::Heartbeat` while a request waits or a followed run is quiet
pub const HEARTBEAT_SECONDS: u64 = 15;

/// How long the supervisor of a run waits for the pack of its commit, see `Request::Start`
pub const PACK_WAIT_SECONDS: u64 = 30 * 60;

/// How long the supervisor of a run waits for the next chunk of the pack of its commit. A client sends a chunk at least
/// every `HEARTBEAT_SECONDS` on the connection of the pack, an empty one while it builds the pack. So a client that is
/// gone ends the wait of its run in this time, and its host slot goes back
pub const PACK_STALL_SECONDS: u64 = 120;

/// How long an agent that answered `Reply::Upgraded` waits for its other requests to end before it exits, so that
/// launchd starts the new binary. A follow does not count: its client connects again
pub const UPGRADE_DRAIN_SECONDS: u64 = 20;

/// How long the watchdog of an upgrade waits for the new binary to listen, after the drain, before it restores the
/// previous binary and restarts the agent
pub const UPGRADE_WATCHDOG_SECONDS: u64 = 60;

/// The largest binary of `Request::Upgrade`
pub const MAX_BINARY: u64 = 256 * 1024 * 1024;

/// The largest object that an agent without `feature::ARTIFACT_TREES` takes, uncompressed. A later agent has no such
/// limit: the budget of its store and the free space of its volume bound an object
pub const MAX_OBJECT: u64 = 2 * 1024 * 1024 * 1024;

/// The most files of an artifact set in a start (`RunSpec::artifacts`), which an agent without
/// `feature::ARTIFACT_TREES` takes; a later one gets the set as a listing of its own (`ArtifactSet::listing`)
pub const MAX_ARTIFACTS: usize = 4096;

/// The most bytes of the JSON of a set in a start, so the start stays below the limit of a message
/// (`channel::MAX_MESSAGE`) with its command and its other fields
const MAX_INLINE_SET: usize = 768 * 1024;

/// The largest listing of an artifact set, which the agent reads into its memory: some million files
pub const MAX_LISTING: u64 = 256 * 1024 * 1024;

/// The most objects that a client names in one `Request::HaveObjects`, so the request and its answer stay below the limit
/// of a message
pub const MAX_ASKED_OBJECTS: usize = 8192;

/// How long the supervisor of a run waits for the objects of its artifact set in all, see `RunSpec::artifacts`
pub const OBJECTS_WAIT_SECONDS: u64 = 30 * 60;

/// How long the supervisor of a run waits without a new object of its set or a chunk of one that travels. A client
/// sends the objects that the host lacks right after the start, so a client that is gone ends the wait in this time
pub const OBJECTS_STALL_SECONDS: u64 = 120;

/// What an agent does beyond the base of `SCHEMA_VERSION`, named in its hello, in `brd-host version` and in the line of
/// `brd-host check`. A client checks a feature before it sends its request
pub mod feature {
  /// `Request::Upgrade`, and the commands `check` and `watchdog`: on macOS and Linux, where launchd or systemd starts
  /// the new binary
  pub const UPGRADE: &str = "upgrade";
  /// The agent runs under systemd on Linux: `setup --agent` writes and starts its user unit, and an upgrade restarts it
  pub const SYSTEMD: &str = "systemd";
  /// `Request::UpgradeFromPackage`: the agent takes the brd-host of the package of its host, `PACKAGE_BINARY`, through
  /// the checks of an upgrade. Only on Linux, whose package of Branch Deck puts brd-host there
  pub const PACKAGE_UPGRADE: &str = "package_upgrade";
  /// `Request::Disk`: what the pools of the host hold on disk
  pub const DISK: &str = "disk";
  /// `Request::Trim`: the trim of the pools of the host, which has no `brd`
  pub const TRIM: &str = "trim";
  /// `RunSpec::heavy`: the heavy runs of the host run one at a time, and `Reply::Runs` names the heavy turn
  pub const HEAVY: &str = "heavy";
  /// `RunSpec::exclusive`: a measurement takes a quiet host, and while it runs the other runs wait
  pub const EXCLUSIVE: &str = "exclusive";
  /// `Request::Stats`: the summary of the history of the ended runs of the host
  pub const STATS: &str = "stats";
  /// `Request::Estimate`, `RunSpec::admit_now` and the run of `Request::Runs`: the hint of a host for the choice of a set
  /// of hosts, and the start of a member that takes a run only at once
  pub const ESTIMATE: &str = "estimate";
  /// `RunSpec::measure_as` and `EstimateAsk::measure_as`: the measures of a run are those of a class that the client
  /// names, not of its command
  pub const MEASURE_AS: &str = "measure_as";
  /// `RunSpec::group`: the heavy queue takes turns between the groups that the clients name; an older agent ignores
  /// the field and queues first come first
  pub const GROUP: &str = "group";
  /// `RunSpec::priority`, `EstimateAsk::priority`, `Request::Prioritize` and the supersede of a waiting run of another
  /// commit with the same measures (`RunSpec::commit`): a priority orders the runs of one group of the heavy queue, and
  /// an agent of a later build lets a low run yield to the runs of other groups, with no new field
  pub const PRIORITY: &str = "priority";
  /// `Request::Withdraw`: the checkout of a heavy run that waits in the queue takes it out, and it ends with `withdrawn`
  pub const WITHDRAW: &str = "withdraw";
  /// `Request::Watch`: one connection says the state of a run until its end, for `brd-host wait`, in place of a
  /// connection of `Request::Runs` every 5 s
  pub const WATCH: &str = "watch";
  /// `RunSpec::pin` and `Request::Unpin`: a slot of the host pinned to the checkout of a lease, which its runs wait for
  /// and which a run of another checkout takes only when no idle slot without a pin is left, and `pin` of `[host]`
  pub const PIN: &str = "pin";
  /// `RunSpec::artifacts`, `Request::HaveObjects` and `Request::PutObject`: a run over prebuilt files of its client, which
  /// the agent keeps by their SHA-256 and lays out for the run as `BD_HOST_ARTIFACTS`. An older agent would close the
  /// connection on the requests and run the command without the files, so the client sends neither to it
  pub const ARTIFACTS: &str = "artifacts";
  /// `ArtifactSet::listing`, `ArtifactSet::links`, `ArtifactSet::dirs` and `Request::PutObjects`: a set of any size, whose
  /// listing is an object of its own, with its links and its empty directories, and many small objects in one stream
  pub const ARTIFACT_TREES: &str = "artifact_trees";
  /// `Request::TakesFiles`: a client asks when its run takes the files of its set, which a measurement of the host holds
  /// back. An older agent takes them at any time
  pub const ARTIFACT_HOLD: &str = "artifact_hold";
  /// `Reply::Hello::profile`: the hardware facts and optional user profile of the host (`~/.config/brd-host/agent/profile.toml`)
  pub const PROFILE: &str = "profile";
  /// `RunSpec::no_repo` and `RunSpec::cwd`: a run on the host without a repository, pack or host slot
  pub const NO_REPO: &str = "no_repo";
  /// `RunSpec::background`: a long command that yields its cores to every other run, holds all its
  /// processes to its end, and of which one runs per key
  pub const BACKGROUND: &str = "background";
}

/// The weights of a background run (`RunSpec::background`), as `cpu.weight` of the kernel has them
pub const fn is_background_weight(weight: u16) -> bool {
  weight >= 1 && weight <= 10_000
}

/// The features of an agent of this build on this platform: `disk`, `trim`, `heavy`, `exclusive`, `stats`, `estimate`,
/// `measure_as`, `group`, `priority`, `withdraw`, `watch`, `pin`, `artifacts`, `artifact_trees`, `artifact_hold`, `profile`,
/// `no_repo` and `background` everywhere, `upgrade` on macOS and Linux, `systemd` and `package_upgrade` on Linux
pub fn features() -> Vec<&'static str> {
  let mut features = vec![
    feature::DISK,
    feature::TRIM,
    feature::HEAVY,
    feature::EXCLUSIVE,
    feature::STATS,
    feature::ESTIMATE,
    feature::MEASURE_AS,
    feature::GROUP,
    feature::PRIORITY,
    feature::WITHDRAW,
    feature::WATCH,
    feature::PIN,
    feature::ARTIFACTS,
    feature::ARTIFACT_TREES,
    feature::ARTIFACT_HOLD,
    feature::PROFILE,
    feature::NO_REPO,
    feature::BACKGROUND,
  ];
  if cfg!(any(target_os = "macos", target_os = "linux")) {
    features.insert(0, feature::UPGRADE);
  }
  if cfg!(target_os = "linux") {
    features.extend([feature::SYSTEMD, feature::PACKAGE_UPGRADE]);
  }
  features
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "snake_case")]
pub enum Request {
  /// The first message of each connection. Reply: `Reply::Hello`, or `Reply::Refused` with `schema`
  Hello { schema_version: u32, client_version: String },
  /// Which of `commits` the repository has as commit objects. Reply: `Reply::Have`
  Have { repo: String, commits: Vec<String> },
  /// A thin pack follows as a byte stream. The agent writes it into the repository and points the ref of `target` at
  /// `commit`: `refs/branch-deck/host/run/<id>` or `refs/branch-deck/host/base/<name>` (`lease_pool::host_refs`).
  /// Reply: `Reply::Packed`.
  ///
  /// A base is the commit that later packs of the client are thin against, such as its master. The agent keeps it
  /// until the next pack to the same name, or until no pack moved it for 14 days
  Pack { repo: String, commit: String, target: PackTarget },
  /// Starts a run. Reply: `Reply::Started` as soon as the run has its directory.
  ///
  /// A start can come before the pack of its commit. The supervisor then takes the slot while the pack travels, and
  /// waits for the pack before the checkout, up to `PACK_WAIT_SECONDS`, and up to `PACK_STALL_SECONDS` without a chunk
  /// of it. A cancel ends that wait too. A commit that the host has already needs no pack, and the supervisor does not
  /// wait for it
  Start(RunSpec),
  /// The output of a run from the byte offset `offset` of its log. Replies: `Reply::Output` and `Reply::Heartbeat`
  /// while the run goes on, then `Reply::Phases`, then `Reply::Exit`, or `Reply::Refused` when the run failed before or
  /// without an exit code of its command
  Follow { run: String, offset: u64 },
  /// Asks the supervisor of a run to interrupt it: SIGINT to the process group of the command, then SIGKILL after the
  /// grace time, or no command at all when the run has not started it yet. Reply: `Reply::Done` as soon as the
  /// supervisor has the request. The run ends later, and `Request::Follow` shows its end
  Cancel { run: String },
  /// The files that the run staged. Replies: `Reply::File` each followed by its bytes, then `Reply::Fetched`
  Fetch { run: String },
  /// Forgets an ended run: its stage, its outputs and its changes go, and the agent keeps its end and the tail of its log
  /// for `Request::Runs` and `Request::Follow`. Reply: `Reply::Done`
  Forget { run: String },
  /// The runs that the agent keeps, the forgotten ones too, as many as one message holds; with `run`, only that one (feature `feature::ESTIMATE`; an
  /// older agent ignores the field and answers every run). Reply: `Reply::Runs`
  Runs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    run: Option<String>,
  },
  /// The lend table of each repository that the agent served. Reply: `Reply::Slots`
  Slots,
  /// What the pools of the host hold on disk (`pool_disk`, as `brd lease disk --all` reports it), `fresh`: every slot
  /// walked again. Replies: `Reply::Heartbeat` while the agent walks, then `Reply::Disk`. Feature `feature::DISK`
  Disk {
    #[serde(default, skip_serializing_if = "is_false")]
    fresh: bool,
  },
  /// The trim of every pool of the host (`lease_pool::host_slots::trim`, as `brd lease trim` runs it): the free slots
  /// past `max`, else `branchdeck.leaseMaxSlots` of each repository; `plan` only says what would go. Replies:
  /// `Reply::Heartbeat` while the agent deletes, then `Reply::Trimmed`. Feature `feature::TRIM`
  Trim {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max: Option<usize>,
    #[serde(default, skip_serializing_if = "is_false")]
    plan: bool,
  },
  /// The summary of the runs of the host that ended in the last `days` days (`lease_pool::host_history::aggregate`): the
  /// history of the agent and the ended runs that it still keeps, summed on the host, so only the summary travels.
  /// Replies: `Reply::Heartbeat` while the agent reads, then `Reply::Stats`. Feature `feature::STATS`
  Stats { days: u32 },
  /// Replaces the binary that the `LaunchAgent` or the systemd unit names. The new binary follows as a byte stream of
  /// `size` bytes whose SHA-256 is `sha256` (64 lower-case hex digits). Replies: `Reply::Heartbeat` while the agent
  /// checks the binary, then `Reply::Upgraded`. Feature `feature::UPGRADE`.
  ///
  /// After the reply the agent waits up to `UPGRADE_DRAIN_SECONDS` for its other requests, and exits, so that launchd
  /// or systemd starts the new binary. A watchdog restores the previous binary when the new one does not listen within
  /// `UPGRADE_WATCHDOG_SECONDS` after that. A run goes on, because its supervisor has a session of its own.
  ///
  /// `force` takes a binary of a lower version too
  Upgrade {
    size: u64,
    sha256: String,
    #[serde(default, skip_serializing_if = "is_false")]
    force: bool,
  },
  /// Replaces the binary that the service of the agent runs with a copy of `PACKAGE_BINARY` of the host, through the
  /// checks, the previous binary and the watchdog of `Request::Upgrade`: for a client whose own binary is of another
  /// platform.
  /// Replies: `Reply::Heartbeat` while the agent copies and checks the binary, then `Reply::Upgraded`. Its
  /// `previous_sha256` is its `sha256` when the agent runs the build of the package already and the request has no
  /// `force`: then nothing changes, and the agent stays. Feature `feature::PACKAGE_UPGRADE`
  UpgradeFromPackage {
    #[serde(default, skip_serializing_if = "is_false")]
    force: bool,
  },
  /// What a run of `EstimateAsk` would meet on the host now, a hint for the choice of a member of a set of hosts: read
  /// without a lock, and nothing changes. Reply: `Reply::Estimate`. Feature `feature::ESTIMATE`
  Estimate(EstimateAsk),
  /// Gives a heavy run that waits in the queue of the host the priority `priority` inside its group, which orders the
  /// runs of its group again (`lease_pool::host_turn::prioritize`), and a low one yields from then on to the runs of
  /// other groups that join; a holder changes nothing. Reply: `Reply::Done`, or
  /// `Reply::Refused` with `unknown_run` for a run that the turn does not name. Feature `feature::PRIORITY`
  Prioritize { run: String, priority: Priority },
  /// Takes a heavy run that waits in the queue of the host out of it, for the checkout `affinity` that started it
  /// (`lease_pool::host_turn::withdraw`): its supervisor ends it with `withdrawn`, `reason` in its message, and nothing
  /// of it runs. Reply: `Reply::Done`; `Reply::Refused` with `not_withdrawable` for a run that holds the turn or ran,
  /// or of another checkout, and with `unknown_run` for a run that the agent does not keep. Feature `feature::WITHDRAW`
  Withdraw {
    run: String,
    affinity: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
  },
  /// The state of the run `run` on one connection until its end: `Reply::Runs` of the run and the heavy turn at once,
  /// then again at each change of the files of the run and at least every `WATCH_SECONDS`, the last one of its end,
  /// after which the agent closes the connection. `Reply::Refused` with `unknown_run` for a run that the agent does not
  /// keep. Each reply is a contact of a client with the run. Feature `feature::WATCH`
  Watch { run: String },
  /// Takes the pin of the checkout `affinity` from its slot in every repository of the host, at the end of its lease
  /// (`lease_pool::host_slots::unpin`). Reply: `Reply::Done`. Feature `feature::PIN`
  Unpin { affinity: String },
  /// When the run `run` of an artifact set takes the files of its set: at once, or after the measurement that holds or
  /// drains the host. The client sends none before. Replies: `Reply::Heartbeat` while the run waits, then `Reply::Done`;
  /// `artifacts_missing` when the run ended before. Feature `feature::ARTIFACT_HOLD`
  TakesFiles { run: String },
  /// Which of the objects `sha256s` (SHA-256 of their content, 64 lower-case hex digits each) the object store of the
  /// host lacks. A hit counts as a use of the object, so the budget of the store evicts it last. Reply:
  /// `Reply::Objects`. Feature `feature::ARTIFACTS`
  HaveObjects { sha256s: Vec<String> },
  /// One object for the store of the host: a zstd stream of its content follows as a byte stream, `size` bytes of the
  /// SHA-256 `sha256` once decompressed, at most `MAX_OBJECT` without `feature::ARTIFACT_TREES`. The agent decompresses into a staged file of its own,
  /// checks the size and the SHA-256, and renames it into the store, so two clients may send the same object at once.
  /// An object that the store has already is read to its end and dropped. Replies: `Reply::Heartbeat` while the agent
  /// makes room, then `Reply::Done`. Feature `feature::ARTIFACTS`
  PutObject { sha256: String, size: u64 },
  /// Many objects for the store of the host, such as the small files of a tree: one zstd stream follows as a byte stream,
  /// the contents of `objects` one after another in their order. The agent checks each object as `PutObject` does and
  /// stores them all at the end of the stream, or none: one that does not match refuses the request. Replies as those
  /// of `PutObject`. Feature `feature::ARTIFACT_TREES`
  PutObjects { objects: Vec<ArtifactObject> },
}

/// The longest time between two replies of `Request::Watch`
pub const WATCH_SECONDS: u64 = 5;

/// The longest reason of `Request::Withdraw`, in characters
pub const WITHDRAW_REASON_CHARS: usize = 300;

/// The priority of a heavy run inside its group (`brd-host run --priority`, `brd-host prioritize`): it orders the runs of
/// its group in the heavy queue; a high or normal one never moves a run of another group, and a low one yields to the
/// runs of other groups that join, at most 8 times (`lease_pool::host_turn::turn_place`, an agent of a later build)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
  High,
  #[default]
  Normal,
  Low,
}

/// The run that `Request::Estimate` asks about
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EstimateAsk {
  /// The main repository on the host, as `RunSpec::repo`
  pub repo: String,
  /// The affinity of the run, as `RunSpec::affinity`
  pub affinity: String,
  /// The commit that the run would ship, or HEAD of the checkout
  pub commit: String,
  pub command: Vec<String>,
  pub fetch: Vec<String>,
  /// The run is heavy: it waits for the heavy turn of the host
  #[serde(default, skip_serializing_if = "is_false")]
  pub heavy: bool,
  /// The class of the measures of the run, as `RunSpec::measure_as` (feature `feature::MEASURE_AS`; the client asks no
  /// older agent with it)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub measure_as: Option<String>,
  /// The group of the run in the heavy queue, as `RunSpec::group`: the estimate places it by the turns of the groups.
  /// An older agent ignores it and estimates the place of the end, where it queues the run
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub group: Option<String>,
  /// The priority of the run inside its group, a low one yielding to the runs of other groups, as `RunSpec::priority`
  /// (feature `feature::PRIORITY`; an older agent ignores it)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub priority: Option<Priority>,
}

/// What the host tells of a run of `Request::Estimate`
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Estimate {
  /// The repository has the commit, so no pack travels
  pub has_commit: bool,
  /// A host slot served this affinity last, and keeps the outputs of its last run
  pub warm: bool,
  /// The cores of the host that the heavy runs share (`branchdeck.hostCores`)
  pub cores: u32,
  /// The cores that the last runs of the command used; `None` without a measure of it on this host
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub expected_cores: Option<Cores>,
  /// How long the command ran in its last runs; `None` without a measure of it on this host
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub expected_wall_ms: Option<u64>,
  /// When the run would take the heavy turn, by the runs that hold it or wait before it whose length is known
  pub start_in_ms: u64,
  /// The runs that hold the turn or wait before it whose length is unknown
  pub unknown_ahead: u32,
  /// `std::env::consts::OS` of the agent
  pub os: String,
  /// The host slots that the host keeps for the runs of the repository, the smaller of `branchdeck.hostSlots` and the
  /// limit of the last shrink: 0 takes no run (`no_slots`); `None` from an agent before it, or a limit that cannot be
  /// read
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub slots: Option<u32>,
}

/// The ref of the host that a pack moves: the ref of a run, or a base of a client. Its JSON is `{"run": "<id>"}` or
/// `{"base": "<name>"}`, never a ref name, so a client cannot name another ref of the host
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackTarget {
  /// The id of a run, which keeps the commit until the give-back of the run
  Run(String),
  /// The name of a base: the affinity of the client
  Base(String),
}

impl PackTarget {
  /// The id or the name
  pub fn name(&self) -> &str {
    match self {
      Self::Run(name) | Self::Base(name) => name,
    }
  }

  /// Whether the id or the name has the rules of a host ref name (`is_host_ref_name`)
  pub fn is_valid(&self) -> bool {
    is_host_ref_name(self.name())
  }
}

/// What one run does. The JSON of a field after `fetch` is optional, and its default is left out
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
  clippy::struct_excessive_bools,
  reason = "the wire shape of a run: each flag is an optional field that an older end ignores, not a state of the run"
)]
pub struct RunSpec {
  /// The id that the client chose: `<epoch ms>-<pid>`. It names the run directory and the ref of the pack of the run,
  /// so it has the rules of a host ref name (`is_run_id`)
  pub run: String,
  /// The main repository on the host. A leading `~/` is the home directory of the agent
  pub repo: String,
  /// The affinity of the lend: `checkout-<12 hex>` of the client checkout by default. A run prefers the host slot that
  /// its affinity used last
  pub affinity: String,
  /// The commit to check out in the slot
  pub commit: String,
  /// The command and its arguments, run in the root of the slot
  pub command: Vec<String>,
  /// Directories relative to the slot root, such as `out/bt-runs`. Each entry that the command adds to one goes to the
  /// stage of the run, for `Request::Fetch`
  pub fetch: Vec<String>,
  /// The niceness of the prepare steps and the command, 0 to 19; one below the niceness of the agent keeps the agent's.
  /// `None` keeps the niceness of the agent
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub nice: Option<u8>,
  /// Stage the outputs that `[host]` of the commit names, for `Request::Fetch`. The agent removes each output before the
  /// command, so only the outputs of this run come back. Without it the agent leaves the outputs alone
  #[serde(default, skip_serializing_if = "is_false")]
  pub outputs: bool,
  /// Stage the changes that the command made to the files of the slot, as a patch for `git apply`, for
  /// `Request::Fetch`
  #[serde(default, skip_serializing_if = "is_false")]
  pub changes: bool,
  /// A heavy run: `heavy` of `[host]` of the commit names its command, or `brd-host run --heavy`. Before its lend the
  /// run takes the heavy turn of the host, so the heavy runs of the host run one at a time (feature `feature::HEAVY`;
  /// an older agent ignores it)
  #[serde(default, skip_serializing_if = "is_false")]
  pub heavy: bool,
  /// A measurement that needs a quiet host (`brd-host run --exclusive`, heavy too): it takes the heavy turn of a quiet
  /// host without another holder, and while it holds, the new runs that are not heavy wait for its end before their lend
  /// (feature `feature::EXCLUSIVE`; the client refuses the run on an older agent)
  #[serde(default, skip_serializing_if = "is_false")]
  pub exclusive: bool,
  /// Admit the run at once or refuse it: a member of a set that takes runs only at once (`idle_only`). The supervisor
  /// takes the heavy turn in one look under its lock, or the run ends with `busy` before its lend, and the start answers
  /// `busy` then (feature `feature::ESTIMATE`; the client sends it to no older agent)
  #[serde(default, skip_serializing_if = "is_false")]
  pub admit_now: bool,
  /// The class of the measures of a heavy run (`brd-host run --measure-as`, heavy too): the heavy turn reads and keeps
  /// the measures of the class, not of the command (`heavy::measure_key`), so a command whose text changes every run
  /// gets a measure. A name of `heavy::is_measure_class` (feature `feature::MEASURE_AS`; the client refuses the run on an
  /// older agent)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub measure_as: Option<String>,
  /// The group of the run in the heavy queue (`brd-host run --group`, `BRD_HOST_GROUP`): the queue takes turns between
  /// groups, first come first inside one; `None`: its group is its affinity. A name of `heavy::is_group_name` (feature
  /// `feature::GROUP`; the client sends it to no older agent, which queues the run first come first). `brd-host run`
  /// sends the session that holds the lease of the checkout when the user names none
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub group: Option<String>,
  /// The priority of a heavy run inside its group, a low one yielding to the runs of other groups (`brd-host run
  /// --priority`); `None` keeps the priority of the run it
  /// supersedes, else normal (feature `feature::PRIORITY`; the client refuses a named priority on an older agent)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub priority: Option<Priority>,
  /// The pin of a slot to the checkout of the run, as the client names its lease (`the lease <holder>`): the run of a
  /// lease of a repository of `pin = true` in `[host]`, without `--no-pin`. The run takes the slot that its checkout
  /// pinned, waiting for it while another run of the checkout has it; a run of another checkout takes it while it is idle
  /// only when no idle slot without a pin is left, and the pin goes (`lease_pool::host_slots::lend`; feature
  /// `feature::PIN`, which the client asks of the agent)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub pin: Option<String>,
  /// The prebuilt files of the client that the command runs over (`brd-host run --artifacts`): before its heavy turn and
  /// its lend the supervisor waits for their objects in the store of the host, in the phase `artifacts`, up to
  /// `OBJECTS_WAIT_SECONDS` and up to `OBJECTS_STALL_SECONDS` without a new object, then copies them into the run
  /// directory, which the command finds in `BD_HOST_ARTIFACTS` (feature `feature::ARTIFACTS`; the client sends it to
  /// no older agent, which would run the command without them)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub artifacts: Option<ArtifactSet>,
  /// Run without a repository, pack or host slot (`brd-host run <host> --no-repo [--cwd <dir>]`): the command runs in
  /// `cwd` (or the host user's home directory when `cwd` is `None`), keeping the login environment, heavy turn,
  /// `--artifacts` and `--fetch` (feature `feature::NO_REPO`; an older agent refuses with `predates`)
  #[serde(default, skip_serializing_if = "is_false")]
  pub no_repo: bool,
  /// Working directory on the host for a `--no-repo` run (`~` / `~/...` expanded against the host home, or an absolute
  /// path); `None` runs in the host user's home directory. Rejected when `no_repo` is false
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cwd: Option<String>,
  /// A background run (`brd-host run --background <weight> [--key <key>]`): a long command that takes no turn and has no
  /// limit of time, whose cores hold back no heavy run, as they are the ones that no other run asks for, and whose
  /// processes all end with it. Only with `no_repo` (feature `feature::BACKGROUND`; the client refuses the run on an
  /// older agent, which would interrupt it after 2 h). In a box, as a start is the largest request by far
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub background: Option<Box<BackgroundRun>>,
}

/// What a background run (`RunSpec::background`) is among the others of its host
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackgroundRun {
  /// Its weight among the background runs, 1 to 10000 ([`is_background_weight`])
  pub weight: u16,
  /// What it is about: one run of a key goes on at a time, and the start of another refuses with `key_busy` and names
  /// it. A name of `heavy::is_group_name`
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key: Option<String>,
}

/// The prebuilt files of a run, each by the SHA-256 of its content: an object of the store of the host. A set travels
/// either in the start, or as the object `listing`, which holds the JSON of the set
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactSet {
  #[serde(default)]
  pub files: Vec<ArtifactFile>,
  /// The symbolic links of the set, made after its files (feature `feature::ARTIFACT_TREES`, as the two below)
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub links: Vec<ArtifactLink>,
  /// The directories of the set that hold nothing
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub dirs: Vec<String>,
  /// The object with the JSON of the whole set, at most `MAX_LISTING` bytes; the other fields are empty then. The client
  /// sends it before the objects that it names, so the store keeps them for the run
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub listing: Option<ArtifactObject>,
}

/// One object of the store of a host, as a request names it
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactObject {
  /// The SHA-256 of its content, 64 lower-case hex digits
  pub sha256: String,
  pub size: u64,
}

/// One symbolic link of an artifact set
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactLink {
  /// The path in the set, as that of an [`ArtifactFile`]
  pub path: String,
  /// What the link holds, as it is on the client
  pub target: String,
}

/// One file of an artifact set
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactFile {
  /// The path in the set, relative with `/` separators, such as `target/debug/deps/bd_cli-0123`
  pub path: String,
  /// The SHA-256 of its content, 64 lower-case hex digits: the name of its object
  pub sha256: String,
  pub size: u64,
  /// The file gets the executable bit
  #[serde(default, skip_serializing_if = "is_false")]
  pub executable: bool,
}

impl ArtifactSet {
  /// Why the set cannot be laid out, or `None`: a path that is not inside the set (`config::is_inner_path`) or not in its
  /// one form (`a/b`, never `a//b` or `a/`), one path twice or one inside a file or a link, a SHA-256 that is not 64
  /// lower-case hex digits, a link that names nothing, or a listing beside other fields or over `MAX_LISTING`
  pub fn problem(&self) -> Option<String> {
    if let Some(listing) = &self.listing {
      if !self.files.is_empty() || !self.links.is_empty() || !self.dirs.is_empty() {
        return Some("a listing beside the files of the set".to_owned());
      }
      if !crate::digest::is_sha256(&listing.sha256) {
        return Some(format!("{:?} of the listing is not a SHA-256 of 64 lower-case hex digits", listing.sha256));
      }
      return (listing.size > MAX_LISTING).then(|| format!("a listing of {} bytes, more than the {MAX_LISTING} that an agent reads", listing.size));
    }
    if let Some(file) = self.files.iter().find(|file| !crate::digest::is_sha256(&file.sha256)) {
      return Some(format!("{:?} of {} is not a SHA-256 of 64 lower-case hex digits", file.sha256, file.path));
    }
    if let Some(link) = self.links.iter().find(|link| link.target.is_empty() || link.target.contains('\0')) {
      return Some(format!("the link {} names {:?}", link.path, link.target));
    }
    let leaves = || {
      self
        .files
        .iter()
        .map(|file| (file.path.as_str(), "file"))
        .chain(self.links.iter().map(|link| (link.path.as_str(), "link")))
    };
    let dirs = || self.dirs.iter().map(String::as_str);
    if let Some(path) = leaves().map(|(path, _)| path).chain(dirs()).find(|path| !is_set_path(path)) {
      return Some(format!("the path {path:?} is not a relative path inside the set"));
    }
    let mut kinds: HashMap<&str, &str> = HashMap::with_capacity(self.files.len() + self.links.len());
    for (path, kind) in leaves() {
      if kinds.insert(path, kind).is_some() {
        return Some(format!("the path {path} is in the set twice"));
      }
    }
    // each path itself, when it is a directory, and each directory above it
    let above = |path: &str| path.rmatch_indices('/').map(|(at, _)| at).collect::<Vec<_>>();
    for (path, own) in leaves().map(|(path, _)| (path, false)).chain(dirs().map(|path| (path, true))) {
      let parents = above(path).into_iter().map(|at| &path[..at]);
      if let Some((dir, kind)) = own.then_some(path).into_iter().chain(parents).find_map(|dir| Some((dir, *kinds.get(dir)?))) {
        return Some(format!("the path {dir} is a {kind} and a directory of the set"));
      }
    }
    None
  }

  /// Why an agent without `feature::ARTIFACT_TREES` cannot take the set in a start, or `None`
  pub fn needs_trees(&self) -> Option<String> {
    if !self.links.is_empty() {
      return Some(format!("it has {} symbolic links", self.links.len()));
    }
    if !self.dirs.is_empty() {
      return Some(format!("it has {} empty directories", self.dirs.len()));
    }
    if self.files.len() > MAX_ARTIFACTS {
      return Some(format!("it has {} files, more than {MAX_ARTIFACTS}", self.files.len()));
    }
    if let Some(file) = self.files.iter().find(|file| file.size > MAX_OBJECT) {
      return Some(format!("{} has {} bytes, more than {MAX_OBJECT}", file.path, file.size));
    }
    (self.to_json().len() > MAX_INLINE_SET).then(|| format!("the paths of its {} files are too long for one message", self.files.len()))
  }

  /// The JSON of the set, the content of its listing
  pub fn to_json(&self) -> Vec<u8> {
    serde_json::to_vec(self).unwrap_or_default()
  }

  /// The set of the JSON of a listing. A listing that names another one, or a set that cannot be laid out, is an error
  pub fn from_listing(json: &[u8]) -> Result<Self, String> {
    let set: Self = serde_json::from_slice(json).map_err(|error| error.to_string())?;
    if set.listing.is_some() {
      return Err("the listing names another listing".to_owned());
    }
    set.problem().map_or(Ok(set), Err)
  }

  /// The objects of the set, each once, in the order of their first file
  pub fn objects(&self) -> Vec<&str> {
    let mut seen = std::collections::HashSet::new();
    self.files.iter().map(|file| file.sha256.as_str()).filter(|sha256| seen.insert(*sha256)).collect()
  }

  /// The bytes of the files of the set
  pub fn bytes(&self) -> u64 {
    self.files.iter().map(|file| file.size).sum()
  }
}

/// Whether `path` is a path inside an artifact set in its one form
fn is_set_path(path: &str) -> bool {
  crate::config::is_inner_path(path) && !path.contains('\\') && !path.contains("//") && !path.ends_with('/') && !path.contains('\0')
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reply", rename_all = "snake_case")]
pub enum Reply {
  Hello {
    schema_version: u32,
    agent_version: String,
    /// `std::env::consts::OS` and `ARCH` of the agent
    os: String,
    arch: String,
    /// The features of the agent, see `feature`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    features: Vec<String>,
    /// The SHA-256 of the binary of the agent, see `crate::digest`. An agent that cannot read its binary sends none
    #[serde(default, skip_serializing_if = "Option::is_none")]
    binary_sha256: Option<String>,
    /// The hardware facts and optional user profile of the host, see `crate::profile`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    profile: Option<Box<HostProfile>>,
  },
  Have {
    commits: Vec<String>,
  },
  Packed,
  Started {
    run: String,
  },
  /// One piece of the output of a run: a line without its line end, or a part of a line. `end` is the offset after it
  /// in the log of the run
  Output {
    stream: Stream,
    #[serde(flatten)]
    piece: Piece,
    end: u64,
  },
  Heartbeat {
    elapsed_ms: u64,
  },
  /// How long each step of the run took on the host, in the order of the steps. It comes before the last reply of a
  /// `Follow` of a run that has ended
  Phases {
    phases: Vec<Phase>,
  },
  /// The exit code of the command. A command that a signal ended answers 128 plus the signal number
  Exit {
    code: i32,
  },
  /// One staged file, relative to the slot root with `/` separators. Its bytes follow as a byte stream
  File {
    path: String,
    size: u64,
    executable: bool,
    /// What the file is. A client that set neither `RunSpec::outputs` nor `RunSpec::changes` gets only
    /// `FileKind::Staged`
    #[serde(default, skip_serializing_if = "FileKind::is_staged")]
    kind: FileKind,
  },
  Fetched {
    files: u64,
    bytes: u64,
  },
  Runs {
    runs: Vec<RunInfo>,
    /// The heavy turn of the host without the runs whose process is gone, as `heavy.json` holds it
    /// (`lease_pool::host_turn::HeavyTurn`): JSON here for the reason of `RepositorySlots::table`. An agent without the
    /// feature `feature::HEAVY` sends none
    #[serde(default, skip_serializing_if = "Option::is_none")]
    heavy: Option<serde_json::Value>,
    /// How many ended runs, the first ones by their end, the list leaves out to stay within one message
    /// ([`crate::channel::MAX_MESSAGE`]). A run that goes on is always in it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    left_out: Option<usize>,
  },
  /// The lend table of each repository that the agent served
  Slots {
    repositories: Vec<RepositorySlots>,
  },
  /// The disk report of the host as `pool_disk::report::DiskReport` writes it: this crate reaches no pool, so it stays
  /// JSON here, and `brd-host disk` reads it with the type of `pool-disk`
  Disk {
    report: serde_json::Value,
  },
  /// What the trim of `Request::Trim` deleted, as `pool_disk::trim_report::TrimReport` writes it: JSON here for the
  /// reason of `Reply::Disk`
  Trimmed {
    report: serde_json::Value,
  },
  /// The summary of `Request::Stats` as `lease_pool::host_history::StatsReport` writes it: JSON here for the reason of
  /// `Reply::Disk`
  Stats {
    report: serde_json::Value,
  },
  Done {
    message: String,
  },
  /// The new binary of `Request::Upgrade` or `Request::UpgradeFromPackage` is in place. `previous_sha256` names the
  /// binary that the watchdog restores, and `version` is the version that the new binary printed
  Upgraded {
    previous_sha256: String,
    sha256: String,
    version: String,
  },
  /// The answer of `Request::Estimate`
  Estimate(Estimate),
  /// The answer of `Request::HaveObjects`: the objects that the store of the host lacks, in the order of the request
  Objects {
    missing: Vec<String>,
  },
  /// The agent refuses or the run failed. `code` is a name of `refusal::Code`; a client reads it with
  /// `Refusal::of_agent`, so a code of a newer build is no protocol error
  Refused {
    code: String,
    message: String,
  },
}

/// What a fetched file is
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
  /// A new entry of a `fetch` directory of the run
  #[default]
  Staged,
  /// A file of the output `root`, a path that `[host]` names. The path of the file is `root` or below it. The client
  /// replaces its own copy of `root` with the one of the run
  Output { root: String },
  /// The changes that the command made to the files of the slot, as a patch for `git apply` in the root of a checkout.
  /// The path of the file is a name, not a path of the slot
  Changes,
}

impl FileKind {
  pub const fn is_staged(&self) -> bool {
    matches!(self, Self::Staged)
  }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stream {
  Stdout,
  Stderr,
}

/// One piece of one stream of the output of a run, as `Reply::Output` and the log of the agent carry it: a line without
/// its line end, or a part of a line. The bytes of a stream are the bytes of its pieces in their order, each followed
/// by a line end unless it is `partial`.
///
/// An older client ignores `partial` and `base64`, and writes `text` and a line end. An older agent sends neither, so
/// each of its pieces is a whole line
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
  /// The bytes of the piece. A piece that is not UTF-8 has its lossy text here, and its bytes in `base64`
  pub text: String,
  /// No line end comes after the piece: the next piece of the stream goes on with its line, or the stream ended
  /// without a line end
  #[serde(default, skip_serializing_if = "is_false")]
  pub partial: bool,
  /// The bytes of a piece that is not UTF-8, in standard base64 with padding
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub base64: Option<String>,
}

impl Piece {
  /// The piece of `bytes`; `partial`: no line end comes after them
  pub fn of(bytes: &[u8], partial: bool) -> Self {
    match std::str::from_utf8(bytes) {
      Ok(text) => Self {
        text: text.to_owned(),
        partial,
        base64: None,
      },
      Err(_) => Self {
        text: String::from_utf8_lossy(bytes).into_owned(),
        partial,
        base64: Some(BASE64.encode(bytes)),
      },
    }
  }

  /// The bytes of the piece in its stream: its bytes, then its line end unless it is partial. A piece whose `base64` does
  /// not decode is an error of the protocol
  pub fn into_stream_bytes(self) -> Result<Vec<u8>, String> {
    let mut bytes = match self.base64 {
      Some(base64) => BASE64.decode(base64).map_err(|error| format!("a piece of output whose base64 does not decode: {error}"))?,
      None => self.text.into_bytes(),
    };
    if !self.partial {
      bytes.push(b'\n');
    }
    Ok(bytes)
  }
}

/// A run that the agent keeps
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunInfo {
  pub run: String,
  pub affinity: String,
  pub commit: String,
  pub command: Vec<String>,
  pub started_ms: u64,
  /// The end of the run, as epoch milliseconds; `None` while it goes on, and from an older agent
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub ended_ms: Option<u64>,
  /// `None` while the run goes on
  pub exit: Option<i32>,
  /// The steps that have ended so far
  #[serde(default)]
  pub phases: Vec<Phase>,
  /// The `fetch` directories of `RunSpec`
  #[serde(default)]
  pub fetch: Vec<String>,
  /// A client forgot the run (`Request::Forget`): its files are gone, and the agent keeps its end and the tail of its
  /// log
  #[serde(default, skip_serializing_if = "is_false")]
  pub forgotten: bool,
  /// The refusal that ended the run, as `exit.json` keeps it: its code by name, so a code of a later build reads too;
  /// `None` while it goes on, for a run whose command ended, and from an older agent
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub refused: Option<RunRefusal>,
  /// The cores that its command used, by the samples of its supervisor: so far while it runs; `None` before its command
  /// and from an older agent
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cores: Option<RunCores>,
  /// The main repository on the host, `~/` expanded, as the history line and `brd-host stats` name it; `None` from an
  /// older agent
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub repo: Option<String>,
  /// The host slot that the lend gave the run and how it chose it; `None` before the lend, for a run that got no slot,
  /// and from an older agent or supervisor
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub slot: Option<RunSlot>,
  /// The run has an artifact set (`RunSpec::artifacts`), so its first step is `artifacts`, the wait for its files;
  /// `false` from an older agent
  #[serde(default, skip_serializing_if = "is_false")]
  pub artifacts: bool,
  /// The weight and the key of a background run (`RunSpec::background`)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub background: Option<BackgroundRun>,
}

/// The host slot of a run and how its lend chose it, as `slot.json` of the run keeps it
/// (`lease_pool::host_history::SlotRecord`)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunSlot {
  /// The number of the slot
  pub n: u32,
  /// How the lend chose it among the idle slots, by name, so a choice of a later build reads too: `affinity`, the slot
  /// that the affinity of the run used last; `idle`, the one used longest ago, which another affinity used last or no
  /// run did; `yielded`, no idle slot without a pin was left, and the lend took the idle slot of the pin of another
  /// lease used longest ago
  pub choice: String,
  /// The lend came after a wait in the queue of the slots, of any cause: busy slots, runs before it, a fill, an upgrade
  /// of git. It chose by the same rule then
  #[serde(default, skip_serializing_if = "is_false")]
  pub waited: bool,
  /// The files of the slot were cleaned since its last run gave it back: an `affinity` hit whose ignored files are of
  /// no run
  #[serde(default, skip_serializing_if = "is_false")]
  pub cleaned: bool,
  /// Why a lend of `idle` or `yielded` found no idle slot of the affinity, by name: `no_slot`, no slot had the affinity
  /// last; `lent`, its slot was lent to another run of the same checkout; `unavailable`, its slot was not ready for a run
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub missed: Option<String>,
  /// How long the pin that a lend of `yielded` took was idle, in milliseconds
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub yielded_idle_ms: Option<u64>,
}

/// The cores that the command of a run used: its CPU time over its wall time, and the most of one sample
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunCores {
  pub mean: Cores,
  pub peak: Cores,
}

/// The refusal that ended a run: the name of its code and its message
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunRefusal {
  pub code: String,
  pub message: String,
}

/// The lend table of one repository of the host
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepositorySlots {
  /// The main repository on the host
  pub repo: String,
  /// The table as `host-slots.json` of the repository holds it (`lease_pool::host_slots::HostSlots`): this crate
  /// reaches no pool, so the table stays JSON here, and `brd-host slots` reads it with the type of the pool
  pub table: serde_json::Value,
  /// The slots whose run or step is gone by the processes of the host, as the agent judged them there
  /// (`lease_pool::host_slots::is_abandoned`): the pid of a lend is a process of the host, which the client cannot
  /// look up. An older agent sends none, and its client marks no slot
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub abandoned: Vec<u32>,
}

/// One step of a run and its duration: `artifacts`, `heavy`, `git`, `slot`, `pack_wait`, `checkout`, `prepare`, `command`,
/// `stage`. A client adds its own steps, such as `hash`, `pack`, `upload`, `objects` and `fetch`, when it reports a run
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Phase {
  pub name: String,
  pub ms: u64,
}

/// The JSON line of `brd-host version --json` and of `brd-host check --plist <plist>`. An upgrade runs `check` on the new
/// binary before the swap, and reads this line
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionLine {
  /// The version of Branch Deck
  pub version: String,
  /// The schema of the protocol, `SCHEMA_VERSION`
  pub schema: u32,
  #[serde(default)]
  pub features: Vec<String>,
  /// The SHA-256 of the binary, its build id; `None` when the binary cannot be read
  pub sha256: Option<String>,
  /// The state of the `LaunchAgent` for this build, from `check` only: `same`, `changed` or `unknown`
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub plist: Option<String>,
}

impl VersionLine {
  /// The line of this binary of `version`, with the features of this build
  pub fn of_this_build(version: &str, sha256: Option<String>) -> Self {
    Self {
      version: version.to_owned(),
      schema: SCHEMA_VERSION,
      features: features().into_iter().map(str::to_owned).collect(),
      sha256,
      plist: None,
    }
  }
}

impl Request {
  /// The hello of this build of the client
  pub fn hello(client_version: &str) -> Self {
    Self::Hello {
      schema_version: SCHEMA_VERSION,
      client_version: client_version.to_owned(),
    }
  }
}

impl Reply {
  /// The hello of an agent of `agent_version` and the binary `binary_sha256` on the platform of this build, with the
  /// features of this build
  pub fn hello(agent_version: &str, binary_sha256: Option<String>) -> Self {
    Self::hello_with_profile(agent_version, binary_sha256, None)
  }

  /// The hello of an agent with its hardware facts and optional user profile
  pub fn hello_with_profile(agent_version: &str, binary_sha256: Option<String>, profile: Option<HostProfile>) -> Self {
    Self::Hello {
      schema_version: SCHEMA_VERSION,
      agent_version: agent_version.to_owned(),
      os: std::env::consts::OS.to_owned(),
      arch: std::env::consts::ARCH.to_owned(),
      features: features().into_iter().map(str::to_owned).collect(),
      binary_sha256,
      profile: profile.map(Box::new),
    }
  }

  pub fn refused(code: Code, message: impl Into<String>) -> Self {
    Self::Refused {
      code: code.name().to_owned(),
      message: message.into(),
    }
  }

  /// The reply of a refusal
  pub fn of_refusal(refusal: &Refusal) -> Self {
    Self::refused(refusal.code, refusal.message.clone())
  }
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde calls `skip_serializing_if` with a reference")]
const fn is_false(value: &bool) -> bool {
  !*value
}

/// Whether `run` can name a run directory and the ref of the pack of the run: the rules of a host ref name
pub fn is_run_id(run: &str) -> bool {
  is_host_ref_name(run)
}
