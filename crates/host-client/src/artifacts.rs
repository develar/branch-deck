//! The artifact set of a run (openspec/specs/cli/host/spec.md, "run: --artifacts sends prebuilt files"; docs/design/host-runs.md,
//! "Artifacts"): `brd-host run --artifacts <path>` names files of the client, such as a directory with the build of an
//! app or the test binaries of a build, which the command on the host finds in `BD_HOST_ARTIFACTS`. brd-host knows
//! nothing of what they are.
//!
//! - **The path** is a directory, whose content is the set, or a manifest: a JSON array of `{"path": "<path in the
//!   set>", "file": "<local file or directory>"}`, a relative file below the directory of the manifest, so a set is
//!   assembled straight from `target/` without a copy (`Artifacts::read`). A directory keeps its symbolic links as they
//!   are and its empty directories.
//! - **The hash**: each file by its SHA-256, on threads of their own, before the start.
//! - **The set in the start**: an agent of the feature `artifact_trees` gets the SHA-256 of its listing alone, and the
//!   listing as the first object, so a set has no limit; an older agent gets the set itself, within its limits
//!   (`Artifacts::of_start`, `ArtifactSet::needs_trees`).
//! - **The hold** (`Client::until_files_are_taken`): an agent of the feature `artifact_hold` says when the run takes its
//!   files, so an upload never runs beside a measurement of the host.
//! - **The upload** (`Client::send_objects`), beside the pack after the start: `Request::HaveObjects` names the objects
//!   of the set, and those that the host lacks go in parcels, [`UPLOADS`] at a time, each on a connection of its own as
//!   one zstd -3 stream from the blocking pool. A parcel holds many small files, as a connection per file of a tree of
//!   thousands costs more than its content. A host that has an object never gets it again, so a set after a one-file
//!   edit sends only the binaries that the edit linked again.
//! - **The fit** (`Artifacts::fits`): an agent without the feature `artifacts`, or without `artifact_trees` for a set
//!   that needs it, refuses with `predates`; a set with native binaries of the platform of the client and none of the
//!   platform of the host with `platform`. Scripts and data go to any host. The client refuses before it sends anything
//!   else

use crate::Client;
use crate::host::{AgentInfo, Host};
use crate::run::is_link;
use futures_util::StreamExt as _;
use host_link::channel::CHUNK;
use host_link::digest::{Sha256, sha256_file};
use host_link::proto::{ArtifactFile, ArtifactLink, ArtifactObject, ArtifactSet, MAX_ASKED_OBJECTS, Reply, Request, feature};
use host_link::refusal::{Code, Refusal};
use serde::Deserialize;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use sync_utils::size::format_size;
use sync_utils::span::in_current_span;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep, timeout_at};

/// How many parcels of objects go to the host at a time, each on a connection of its own
pub(crate) const UPLOADS: usize = 4;

/// A parcel takes objects until it has this many bytes; a larger object goes alone
const PARCEL_BYTES: u64 = 64 * 1024 * 1024;

/// The most objects of a parcel, so its request stays below the limit of a message
const PARCEL_OBJECTS: usize = 2048;

/// How often the upload says how far it is
const PROGRESS_EVERY: Duration = Duration::from_secs(10);

/// How long a run may take to take its files before the client says that a measurement holds them back
const HOLD_SAID_AFTER: Duration = Duration::from_secs(2);

/// The level of zstd on the link: 5.5 times smaller for a test binary, at some 300 MB/s of one core
const ZSTD_LEVEL: i32 = 3;

/// How many compressed chunks of one parcel wait for their send
const CHUNKS: usize = 4;

/// One entry of the manifest
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
  path: String,
  file: PathBuf,
}

/// An artifact set with the local file of each object, hashed
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Artifacts {
  pub set: ArtifactSet,
  /// The local file of each object of the set
  files: HashMap<String, PathBuf>,
  /// The JSON of the set, which an agent of the feature `artifact_trees` gets as an object
  listing: Arc<[u8]>,
  /// Why an agent without that feature cannot take the set
  needs_trees: Option<String>,
  /// The platforms of the native binaries of the set
  native: HashSet<Platform>,
  /// How long the hash took
  pub hashed: Duration,
}

/// A system and a processor, as `std::env::consts` names them
type Platform = (&'static str, &'static str);

impl Artifacts {
  /// The set of the directory or the manifest at `path`, each file hashed on the threads of the machine. A path that
  /// cannot be read, a manifest that is not of its shape, an entry that is no file, link or directory, and a set that
  /// cannot be laid out (`ArtifactSet::problem`) refuse with `usage`
  pub fn read(path: &Path) -> Result<Self, Refusal> {
    let started = std::time::Instant::now();
    let usage = |what: String| Refusal::new(Code::Usage, format!("--artifacts {}: {what}", path.display()));
    let mut tree = Tree::default();
    if path.is_dir() {
      tree.add_dir("", path).map_err(usage)?;
    } else {
      let text = std::fs::read(path).map_err(|error| usage(format!("cannot read it: {error}")))?;
      let entries: Vec<Entry> = serde_json::from_slice(&text).map_err(|error| usage(format!("neither a directory nor a JSON array of {{\"path\", \"file\"}}: {error}")))?;
      let base = path.parent().unwrap_or_else(|| Path::new("."));
      for entry in entries {
        let local = base.join(&entry.file);
        if local.is_dir() {
          tree.add_dir(&entry.path, &local).map_err(usage)?;
        } else {
          tree.files.push((entry.path, local));
        }
      }
    }
    let (paths, locals): (Vec<String>, Vec<PathBuf>) = tree.files.into_iter().unzip();
    let hashed = hash_all(&locals).map_err(usage)?;
    let mut files = HashMap::new();
    let mut native = HashSet::new();
    let set = ArtifactSet {
      files: paths
        .into_iter()
        .zip(locals)
        .zip(hashed)
        .map(|((path, local), hashed)| {
          files.insert(hashed.sha256.clone(), local);
          native.extend(hashed.native);
          ArtifactFile {
            path,
            sha256: hashed.sha256,
            size: hashed.size,
            executable: hashed.executable,
          }
        })
        .collect(),
      links: tree.links,
      dirs: tree.dirs,
      listing: None,
    };
    if let Some(problem) = set.problem() {
      return Err(usage(problem));
    }
    Ok(Self {
      listing: set.to_json().into(),
      needs_trees: set.needs_trees(),
      set,
      files,
      native,
      hashed: started.elapsed(),
    })
  }

  /// Refuses an agent that cannot take the set: without the feature `artifacts`, or without `artifact_trees` for a set
  /// that needs it, with `predates`; on a platform that none of the native binaries of the set is of, while some are of
  /// that of this client, with `platform`
  pub(crate) fn fits(&self, alias: &str, agent: &AgentInfo) -> Result<(), Refusal> {
    let knows = |feature: &str| agent.features.iter().any(|known| known == feature);
    if !knows(feature::ARTIFACTS) {
      return Err(Refusal::new(
        Code::Predates,
        format!("the agent on {alias} predates artifact sets, so it would run the command without the files of --artifacts: `brd-host upgrade {alias}` sends this build"),
      ));
    }
    if let Some(why) = self.needs_trees.as_ref().filter(|_| !knows(feature::ARTIFACT_TREES)) {
      return Err(Refusal::new(
        Code::Predates,
        format!("the agent on {alias} predates the set of --artifacts: {why}; `brd-host upgrade {alias}` sends this build, which takes a set of any size"),
      ));
    }
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let of_host = |platform: &Platform| *platform == (agent.os.as_str(), agent.arch.as_str());
    if !of_host(&(os, arch)) && self.native.contains(&(os, arch)) && !self.native.iter().any(of_host) {
      return Err(Refusal::new(
        Code::Platform,
        format!(
          "{alias} is {} {}, and the binaries of --artifacts are of this client, {os} {arch}: they would not run there",
          agent.os, agent.arch
        ),
      ));
    }
    Ok(())
  }

  /// The set as the start of a run names it to an agent with the feature `artifact_trees` (`trees`) or without it
  pub(crate) fn of_start(&self, trees: bool) -> ArtifactSet {
    if !trees {
      return self.set.clone();
    }
    ArtifactSet {
      listing: Some(self.listing_object()),
      ..ArtifactSet::default()
    }
  }

  fn listing_object(&self) -> ArtifactObject {
    let mut digest = Sha256::default();
    digest.update(&self.listing);
    ArtifactObject {
      sha256: digest.hex(),
      size: self.listing.len() as u64,
    }
  }
}

/// The files, links and empty directories of a set, before the hash
#[derive(Default)]
struct Tree {
  /// The path in the set and the local file of each file
  files: Vec<(String, PathBuf)>,
  links: Vec<ArtifactLink>,
  dirs: Vec<String>,
}

impl Tree {
  /// Adds the content of the local directory `dir` below `path` of the set, or at its root for an empty `path`. A link
  /// is kept and never followed. The order is by name, so one tree has one listing
  fn add_dir(&mut self, path: &str, dir: &Path) -> Result<(), String> {
    let failed = |error: io::Error| format!("cannot read {}: {error}", dir.display());
    let mut entries: Vec<_> = std::fs::read_dir(dir).and_then(Iterator::collect::<io::Result<_>>).map_err(failed)?;
    entries.sort_by_key(std::fs::DirEntry::file_name);
    if entries.is_empty() && !path.is_empty() {
      self.dirs.push(path.to_owned());
    }
    for entry in entries {
      let local = entry.path();
      let name = entry.file_name();
      let name = name.to_str().ok_or_else(|| format!("the name of {} is no UTF-8", local.display()))?;
      let inner = if path.is_empty() { name.to_owned() } else { format!("{path}/{name}") };
      let kind = entry.file_type().map_err(failed)?;
      if kind.is_dir() {
        self.add_dir(&inner, &local)?;
      } else if kind.is_symlink() {
        let target = std::fs::read_link(&local).map_err(|error| format!("cannot read the link {}: {error}", local.display()))?;
        let target = target
          .into_os_string()
          .into_string()
          .map_err(|target| format!("the target {} of the link {} is no UTF-8", target.display(), local.display()))?;
        self.links.push(ArtifactLink { path: inner, target });
      } else {
        self.files.push((inner, local));
      }
    }
    Ok(())
  }
}

/// What the hash of a file found
#[derive(Clone, Debug)]
struct Hashed {
  sha256: String,
  size: u64,
  executable: bool,
  /// The platforms that the file is a native binary of
  native: Vec<Platform>,
}

/// What the hash knows of each of `files`, in their order: each thread of the machine takes every
/// n-th file, so the large binaries of a set spread over the threads
fn hash_all(files: &[PathBuf]) -> Result<Vec<Hashed>, String> {
  let threads = std::thread::available_parallelism().map_or(4, std::num::NonZero::get).min(files.len().max(1));
  let mut hashed: Vec<Option<Result<Hashed, String>>> = vec![None; files.len()];
  std::thread::scope(|scope| {
    let workers: Vec<_> = (0..threads)
      .map(|first| {
        scope.spawn(in_current_span(move || {
          files
            .iter()
            .enumerate()
            .skip(first)
            .step_by(threads)
            .map(|(index, file)| (index, hash_one(file)))
            .collect::<Vec<_>>()
        }))
      })
      .collect();
    for worker in workers {
      for (index, result) in worker.join().unwrap_or_default() {
        hashed[index] = Some(result);
      }
    }
  });
  hashed.into_iter().map(|result| result.unwrap_or_else(|| Err("a file was not hashed".to_owned()))).collect()
}

fn hash_one(file: &Path) -> Result<Hashed, String> {
  let failed = |error: io::Error| format!("cannot read {}: {error}", file.display());
  let metadata = std::fs::metadata(file).map_err(failed)?;
  if !metadata.is_file() {
    return Err(format!("{} is not a file", file.display()));
  }
  let mut head = Vec::with_capacity(HEAD);
  File::open(file).and_then(|file| file.take(HEAD as u64).read_to_end(&mut head)).map_err(failed)?;
  Ok(Hashed {
    sha256: sha256_file(file).map_err(failed)?,
    size: metadata.len(),
    executable: metadata.permissions().mode() & 0o111 != 0,
    native: native_platforms(&head),
  })
}

/// How much of a file [`native_platforms`] reads: the header of a universal binary of a few processors
const HEAD: usize = 256;

/// The platforms of the native binary that starts with `head`: an ELF file of Linux, a Mach-O file, or a universal one
/// of several processors. Empty for any other file
fn native_platforms(head: &[u8]) -> Vec<Platform> {
  let word = |at: usize| head.get(at..at + 4).and_then(|bytes| <[u8; 4]>::try_from(bytes).ok());
  let mach = |cpu: u32| match cpu {
    0x0100_000c => Some(("macos", "aarch64")),
    0x0100_0007 => Some(("macos", "x86_64")),
    _ => None,
  };
  match word(0) {
    Some([0x7f, b'E', b'L', b'F']) => match head.get(18..20) {
      Some([0x3e, 0]) => vec![("linux", "x86_64")],
      Some([0xb7, 0]) => vec![("linux", "aarch64")],
      _ => Vec::new(),
    },
    Some([0xcf, 0xfa, 0xed, 0xfe]) => word(4).and_then(|cpu| mach(u32::from_le_bytes(cpu))).into_iter().collect(),
    Some([0xca, 0xfe, 0xba, 0xbe]) => {
      // a class file of Java has the same first bytes, then its version, 45 or more
      let count = word(4).map_or(0, u32::from_be_bytes);
      let count = if count < 45 { count as usize } else { 0 };
      (0..count).map_while(|index| word(8 + index * 20)).filter_map(|cpu| mach(u32::from_be_bytes(cpu))).collect()
    }
    _ => Vec::new(),
  }
}

/// Where the content of an object is on this machine
#[derive(Clone, Debug)]
enum Source {
  File(PathBuf),
  /// The listing of the set
  Listing(Arc<[u8]>),
}

/// The objects of one stream, each with its content
type Parcel = Vec<(ArtifactObject, Source)>;

/// The parcels of `objects` in their order: for an agent of the feature `artifact_trees` (`trees`) of up to
/// [`PARCEL_BYTES`], for an older one of one object each
fn parcels_of(objects: Vec<(ArtifactObject, Source)>, trees: bool) -> Vec<Parcel> {
  let mut parcels: Vec<Parcel> = Vec::new();
  let mut bytes = 0u64;
  for (object, source) in objects {
    let size = object.size;
    match parcels.last_mut() {
      Some(parcel) if trees && parcel.len() < PARCEL_OBJECTS && bytes.saturating_add(size) <= PARCEL_BYTES => {
        bytes += size;
        parcel.push((object, source));
      }
      _ => {
        bytes = size;
        parcels.push(vec![(object, source)]);
      }
    }
  }
  parcels
}

/// What the upload of the objects of a set did
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sent {
  pub(crate) objects: usize,
  /// The bytes of the objects that went, before and after zstd
  pub(crate) bytes: u64,
  pub(crate) compressed: u64,
}

impl Client<'_> {
  /// Waits until the run `run` takes the files of its set, past a measurement of the host, and says so once through
  /// `steps` when it takes longer than a moment. The upload needs this client, so a call of `max` that ends first ends
  /// the run too: `slot_timeout`. A lost link asks again, for at most `reconnect_for` without an answer
  pub(crate) async fn until_files_are_taken(&self, host: &mut Host, run: &str, max: Option<Duration>, steps: &(dyn Fn(&str) + Sync)) -> Result<(), Refusal> {
    let alias = host.alias().to_owned();
    let asked = async {
      let mut backoff = self.timing.first_backoff;
      let mut lost: Option<Instant> = None;
      loop {
        let began = Instant::now();
        match host.request(&Request::TakesFiles { run: run.to_owned() }, self.timing.read).await {
          Ok((channel, reply)) => {
            channel.close().await;
            return match reply {
              Reply::Done { .. } => Ok(()),
              Reply::Refused { code, message } => Err(host.agent_refusal(&code, &message)),
              reply => Err(host.unexpected(&reply)),
            };
          }
          Err(refusal) if is_link(&refusal) => {
            // an ask that lasted longer than the wait before a new one had a link: the time without one starts now
            if began.elapsed() > self.timing.max_backoff {
              lost = None;
              backoff = self.timing.first_backoff;
            }
            if lost.get_or_insert_with(Instant::now).elapsed() >= self.timing.reconnect_for {
              return Err(refusal);
            }
            sleep(backoff).await;
            backoff = (backoff * 2).min(self.timing.max_backoff);
          }
          Err(refusal) => return Err(refusal),
        }
      }
    };
    let mut asked = std::pin::pin!(asked);
    let until = max.map(|max| Instant::now() + max);
    if let Ok(taken) = timeout_at(Instant::now() + HOLD_SAID_AFTER, &mut asked).await {
      return taken;
    }
    steps(&format!(
      "brd-host: the files of the run {run} go once no measurement holds {alias}: `brd-host runs {alias}` names it; this call must stay to send them"
    ));
    let Some(until) = until else { return asked.await };
    timeout_at(until, asked).await.unwrap_or_else(|_| {
      Err(Refusal::new(
        Code::SlotTimeout,
        format!(
          "a measurement held {alias} for the whole --max of this call, so no file went and nothing ran: run it again without `--max` as a command in the background, or later"
        ),
      ))
    })
  }

  /// Sends the objects of `artifacts` that the host lacks, in parcels, [`UPLOADS`] at a time on connections of their own.
  /// To an agent of the feature `artifact_trees` (`trees`) the listing goes first, so the store keeps every object that
  /// it names from then on. `steps` takes the step lines. Ctrl+C stops the upload at the next chunk
  pub(crate) async fn send_objects(&self, host: &mut Host, artifacts: &Artifacts, trees: bool, steps: &(dyn Fn(&str) + Sync)) -> Result<Sent, Refusal> {
    let alias = host.alias().to_owned();
    let read = Arc::new(AtomicU64::new(0));
    if trees {
      let listing = artifacts.listing_object();
      if !self.missing_on(host, std::slice::from_ref(&listing.sha256)).await?.is_empty() {
        let parcel = vec![(listing, Source::Listing(Arc::clone(&artifacts.listing)))];
        self.put_parcel(host, parcel, &Arc::default()).await?;
      }
    }
    let sizes: HashMap<&str, u64> = artifacts.set.files.iter().map(|file| (file.sha256.as_str(), file.size)).collect();
    let objects: Vec<String> = artifacts.set.objects().into_iter().map(str::to_owned).collect();
    let missing: Vec<(ArtifactObject, Source)> = self
      .missing_on(host, &objects)
      .await?
      .into_iter()
      .map(|sha256| {
        let source = Source::File(artifacts.files.get(&sha256).cloned().unwrap_or_default());
        let size = sizes.get(sha256.as_str()).copied().unwrap_or_default();
        (ArtifactObject { sha256, size }, source)
      })
      .collect();
    let bytes: u64 = missing.iter().map(|(object, _)| object.size).sum();
    steps(&format!(
      "> {alias}: send {} of the {} objects of the artifact set, {}; {alias} has the others",
      missing.len(),
      objects.len(),
      format_size(bytes)
    ));
    let mut sent = Sent::default();
    let mut uploads = futures_util::stream::iter(parcels_of(missing, trees).into_iter().map(|parcel| {
      let (mut host, read) = (host.clone(), Arc::clone(&read));
      let (objects, bytes) = (parcel.len(), parcel.iter().map(|(object, _)| object.size).sum::<u64>());
      async move { self.put_parcel(&mut host, parcel, &read).await.map(|compressed| Sent { objects, bytes, compressed }) }
    }))
    .buffer_unordered(UPLOADS);
    let mut progress = tokio::time::interval_at(Instant::now() + PROGRESS_EVERY, PROGRESS_EVERY);
    loop {
      let put = tokio::select! {
        biased;
        put = uploads.next() => put,
        _ = progress.tick() => {
          steps(&format!("> {alias}: sent {} of {}", format_size(read.load(Ordering::Relaxed)), format_size(bytes)));
          continue;
        }
      };
      let Some(put) = put else { break };
      let put = put?;
      sent.objects += put.objects;
      sent.bytes += put.bytes;
      sent.compressed += put.compressed;
    }
    if sent.objects > 0 {
      steps(&format!(
        "> {alias}: sent {} objects, {} as {} of zstd",
        sent.objects,
        format_size(sent.bytes),
        format_size(sent.compressed)
      ));
    }
    Ok(sent)
  }

  /// Which of `objects` the store of the host lacks
  async fn missing_on(&self, host: &mut Host, objects: &[String]) -> Result<Vec<String>, Refusal> {
    let mut missing = Vec::new();
    for sha256s in objects.chunks(MAX_ASKED_OBJECTS) {
      let request = Request::HaveObjects { sha256s: sha256s.to_vec() };
      let (channel, reply) = host.request(&request, self.timing.read).await?;
      channel.close().await;
      match reply {
        Reply::Objects { missing: lacks } => missing.extend(lacks),
        Reply::Refused { code, message } => return Err(host.agent_refusal(&code, &message)),
        reply => return Err(host.unexpected(&reply)),
      }
    }
    Ok(missing)
  }

  /// Sends the objects of `parcel` as one zstd stream, compressed on the blocking pool, and waits for the answer of the
  /// agent. `read` counts the bytes of the contents. Answers the compressed bytes
  async fn put_parcel(&self, host: &mut Host, parcel: Parcel, read: &Arc<AtomicU64>) -> Result<u64, Refusal> {
    let (mut channel, _) = host.connect().await?;
    let request = match parcel.as_slice() {
      [(object, _)] => Request::PutObject {
        sha256: object.sha256.clone(),
        size: object.size,
      },
      parcel => Request::PutObjects {
        objects: parcel.iter().map(|(object, _)| object.clone()).collect(),
      },
    };
    channel.send(&request).await.map_err(|error| host.link_refusal(&error))?;
    let (chunks, mut taken) = mpsc::channel::<io::Result<Vec<u8>>>(CHUNKS);
    let contents = Contents {
      parcel: parcel.into(),
      current: None,
      read: Arc::clone(read),
    };
    // the drop of `taken` on every way out ends the compression at its next chunk
    let _compressing = tokio::task::spawn_blocking(in_current_span(move || compress(contents, &chunks)));
    let mut compressed = 0u64;
    while let Some(chunk) = taken.recv().await {
      if self.interrupted() {
        return Err(Refusal::new(Code::Interrupted, "Ctrl+C stopped the upload of the artifact set"));
      }
      let chunk = chunk.map_err(|error| Refusal::new(Code::Usage, format!("--artifacts: {error}")))?;
      if let Err(error) = channel.send_bytes(&chunk).await {
        return Err(host.refusal_of_failed_write(&mut channel, &error).await);
      }
      compressed += chunk.len() as u64;
    }
    channel.send_end().await.map_err(|error| host.link_refusal(&error))?;
    match host.recv(&mut channel, self.timing.read).await? {
      Reply::Done { .. } => Ok(compressed),
      Reply::Refused { code, message } => Err(host.agent_refusal(&code, &message)),
      reply => Err(host.unexpected(&reply)),
    }
  }
}

/// The contents of a parcel, one after another. A file that is not as the hash found it ends the read with an error that
/// names it, so the host gets no other bytes than those of the object
struct Contents {
  parcel: VecDeque<(ArtifactObject, Source)>,
  current: Option<Content>,
  /// The count of the bytes of all parcels of the upload
  read: Arc<AtomicU64>,
}

/// The content of one object, with its bytes to come and the digest of those that came
struct Content {
  reader: Box<dyn Read + Send>,
  left: u64,
  digest: Sha256,
  sha256: String,
  name: String,
}

impl Content {
  fn open(object: ArtifactObject, source: Source) -> io::Result<Self> {
    let (reader, name): (Box<dyn Read + Send>, String) = match source {
      Source::File(path) => {
        let name = path.display().to_string();
        let file = File::open(&path).map_err(|error| io::Error::new(error.kind(), format!("cannot read {name}: {error}")))?;
        (Box::new(file), name)
      }
      Source::Listing(json) => (Box::new(io::Cursor::new(json)), "the listing of the set".to_owned()),
    };
    Ok(Self {
      reader,
      left: object.size,
      digest: Sha256::default(),
      sha256: object.sha256,
      name,
    })
  }

  fn changed(name: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("{name} changed after its hash, so nothing ran"))
  }
}

impl Read for Contents {
  fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
    loop {
      if self.current.is_none() {
        let Some((object, source)) = self.parcel.pop_front() else {
          return Ok(0);
        };
        self.current = Some(Content::open(object, source)?);
      }
      if let Some(content) = self.current.take_if(|content| content.left == 0) {
        if content.digest.hex() != content.sha256 {
          return Err(Content::changed(&content.name));
        }
        continue;
      }
      let Some(content) = &mut self.current else { continue };
      let most = usize::try_from(content.left).unwrap_or(usize::MAX).min(buffer.len());
      let count = match content.reader.read(&mut buffer[..most]) {
        Ok(0) if most > 0 => return Err(Content::changed(&content.name)),
        Err(error) if error.kind() != io::ErrorKind::Interrupted => {
          return Err(io::Error::new(error.kind(), format!("cannot read {}: {error}", content.name)));
        }
        read => read?,
      };
      content.digest.update(&buffer[..count]);
      content.left -= count as u64;
      self.read.fetch_add(count as u64, Ordering::Relaxed);
      return Ok(count);
    }
  }
}

/// Reads `contents` through zstd into chunks of at most [`CHUNK`] bytes for `chunks`, up to its end or the drop of the
/// receiver. A read that fails ends the chunks with its error
fn compress(contents: Contents, chunks: &mpsc::Sender<io::Result<Vec<u8>>>) {
  let mut encoder = match zstd::stream::read::Encoder::new(contents, ZSTD_LEVEL) {
    Ok(encoder) => encoder,
    Err(error) => {
      let _ = chunks.blocking_send(Err(error));
      return;
    }
  };
  loop {
    let mut chunk = vec![0u8; CHUNK];
    let mut filled = 0;
    while filled < CHUNK {
      match encoder.read(&mut chunk[filled..]) {
        Ok(0) => break,
        Ok(read) => filled += read,
        Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
        Err(error) => {
          let _ = chunks.blocking_send(Err(error));
          return;
        }
      }
    }
    if filled == 0 {
      return;
    }
    chunk.truncate(filled);
    if chunks.blocking_send(Ok(chunk)).is_err() {
      return;
    }
  }
}

#[cfg(test)]
#[path = "artifacts_test.rs"]
pub(crate) mod artifacts_test;
