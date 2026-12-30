//! The object store of the artifact sets of the runs (openspec/specs/cli/host/spec.md, "Artifacts"; docs/design/host-runs.md,
//! "Artifacts"): `~/.cache/brd-host/objects/<sha256>`, one file of the mode 0400 per content, whose time of change is
//! its last use. brd-host knows nothing of what the files are; a client names them by the SHA-256 of their content.
//!
//! - `Request::HaveObjects` answers the objects that the store lacks, and a hit counts as a use (`Store::missing`).
//! - `Request::PutObject` and `Request::PutObjects` make room first (`Store::make_room`): past the budget `branchdeck.hostObjectCacheMaxSize` of
//!   the global git config of the host (20 GiB by default), and while the volume would keep less free space than
//!   `branchdeck.leaseMinFree` with the new object, it evicts the objects used longest ago that no run that goes on
//!   names. Then the zstd stream decompresses into a staged file per object in `.staging/`, so two clients may send one
//!   object at once, and the objects go into the store by a rename once the size and the SHA-256 of each are the ones of
//!   the request (`Batch`). One flush of the disk covers all objects of a request, as a flush per file of a tree of
//!   thousands would take minutes.
//! - A set of any size names its files in a listing, an object of its own that comes first: the runs that go on keep the
//!   listing and the objects that it names (`in_use`).
//! - The phase `artifacts` of a supervisor (`lay_out`) waits for the objects of the set of its run, then copies each into
//!   `runs/<run>/artifacts/<path>` with `std::fs::copy`, a clone on APFS: a run that writes its copy changes no object,
//!   which a hard link would. The links of the set come last, so no file is written through one. The end of the run removes the tree.
//! - A trim deletes the objects that no run that goes on names (`Store::trim`), and the disk report counts the store
//!   (`Store::report`)

use crate::files::{HashedFile, private_dir, remove_entry, write_private};
use crate::home::Home;
use crate::run::{ExitRecord, RunDir, Runs};
use crate::watch::Watch;
use host_link::digest::is_sha256;
use host_link::proto::{ArtifactObject, ArtifactSet};
use host_link::refusal::{Code, Refusal};
use lease_pool::free_space::available_bytes;
use pool_disk::report::ObjectsReport;
use pool_disk::trim_report::TrimmedObjectsReport;
use std::collections::{BTreeSet, HashSet, VecDeque};
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use sync_utils::fs_retry;
use sync_utils::size::{format_size, parse_size};

/// The budget of the store without `branchdeck.hostObjectCacheMaxSize`: some eight test sets of Branch Deck
pub(crate) const DEFAULT_MAX_SIZE: u64 = 20 << 30;

/// The mode of an object: the agent user reads it, and nothing writes it
const OBJECT_MODE: u32 = 0o400;

/// The directory of the staged files of the uploads, in the store
const STAGING: &str = ".staging";

/// A staged file older than this belongs to an upload that a stop of the agent cut: the cleanup removes it
const STALE_STAGING: Duration = Duration::from_hours(1);

/// The longest wait of the phase `artifacts` for a change of the store, which bounds the time until it sees a stall or
/// a stop
const RECHECK: Duration = Duration::from_secs(1);

/// A wait for more objects than this looks at the store at most every [`LOOK_PAUSE`]: each look reads the state of every
/// missing object, and each object that lands wakes the wait
const MANY_MISSING: usize = 256;
const LOOK_PAUSE: Duration = Duration::from_millis(100);

/// The count of the staged files of this process, so two uploads never share a name
static STAGINGS: AtomicU64 = AtomicU64::new(0);

/// The bytes of the uploads of this process that made room and are not in the store yet, so two uploads at once do not
/// both count the same free bytes; one lock for the room and the reserve
static RESERVED: Mutex<u64> = Mutex::new(0);

/// The limits of the store on this host
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Limits {
  /// `branchdeck.hostObjectCacheMaxSize`, else [`DEFAULT_MAX_SIZE`]
  pub(crate) max_bytes: u64,
  /// `branchdeck.leaseMinFree`, else 0
  pub(crate) min_free: u64,
}

impl Limits {
  /// The limits of the global git config of the host, one `git config` in the cache directory, which is in no
  /// repository; a size that does not parse keeps the default and says so in `said`
  pub(crate) fn of_host(home: &Home, said: &mut Vec<String>) -> Self {
    let config = crate::repo::git()
      .ok()
      .and_then(|git| git_ops::lease_slot::lease_config(&git, &home.cache_dir().to_string_lossy()).ok());
    let mut size = |key: &str, value: Option<&String>, default: u64| match value.map(|value| parse_size(value)) {
      Some(Ok(size)) => size,
      Some(Err(why)) => {
        said.push(format!("{key}: {why}; the store keeps {}", format_size(default)));
        default
      }
      None => default,
    };
    Self {
      max_bytes: size(
        "branchdeck.hostObjectCacheMaxSize",
        config.as_ref().and_then(|config| config.host_object_cache_max_size.as_ref()),
        DEFAULT_MAX_SIZE,
      ),
      min_free: size("branchdeck.leaseMinFree", config.as_ref().and_then(|config| config.min_free.as_ref()), 0),
    }
  }
}

/// One object of the store
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
  pub(crate) sha256: String,
  pub(crate) bytes: u64,
  /// Its last use: the time of change of its file
  pub(crate) used: SystemTime,
}

/// The object store of a home
#[derive(Clone, Debug)]
pub(crate) struct Store {
  dir: PathBuf,
}

impl Store {
  pub(crate) fn of(home: &Home) -> Self {
    Self { dir: home.objects_dir() }
  }

  /// The file of the object `sha256`
  pub(crate) fn path(&self, sha256: &str) -> PathBuf {
    self.dir.join(sha256)
  }

  fn staging_dir(&self) -> PathBuf {
    self.dir.join(STAGING)
  }

  /// Whether the store has the object `sha256`
  pub(crate) fn has(&self, sha256: &str) -> bool {
    is_sha256(sha256) && self.path(sha256).is_file()
  }

  /// The objects of `sha256s` that the store lacks, in their order; each hit counts as a use. A name that is no SHA-256
  /// refuses with `bad_request`
  pub(crate) fn missing(&self, sha256s: &[String]) -> Result<Vec<String>, Refusal> {
    if let Some(bad) = sha256s.iter().find(|sha256| !is_sha256(sha256)) {
      return Err(Refusal::new(Code::BadRequest, format!("{bad:?} is not a SHA-256 of 64 lower-case hex digits")));
    }
    Ok(sha256s.iter().filter(|sha256| !self.touch(sha256)).cloned().collect())
  }

  /// Counts a use of the object `sha256`: its time of change is now. Answers whether the store has it
  fn touch(&self, sha256: &str) -> bool {
    File::open(self.path(sha256)).and_then(|file| file.set_modified(SystemTime::now())).is_ok()
  }

  /// The objects of the store; a file whose name is no SHA-256 is none
  pub(crate) fn entries(&self) -> Vec<Entry> {
    let Ok(read) = fs::read_dir(&self.dir) else {
      return Vec::new();
    };
    read
      .filter_map(Result::ok)
      .filter_map(|entry| {
        let sha256 = entry.file_name().to_str().filter(|name| is_sha256(name))?.to_owned();
        let metadata = entry.metadata().ok().filter(fs::Metadata::is_file)?;
        Some(Entry {
          sha256,
          bytes: metadata.len(),
          used: metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        })
      })
      .collect()
  }

  /// What the store holds, with its budget, for the disk report
  pub(crate) fn report(&self, limits: Limits) -> ObjectsReport {
    let entries = self.entries();
    ObjectsReport {
      objects: entries.len() as u64,
      bytes: entries.iter().map(|entry| entry.bytes).sum(),
      max_bytes: limits.max_bytes,
    }
  }

  /// Deletes the objects that no run of `keep` names, or with `plan` only counts them
  pub(crate) fn trim(&self, keep: &HashSet<String>, plan: bool) -> TrimmedObjectsReport {
    let _room = RESERVED.lock().unwrap_or_else(PoisonError::into_inner);
    let mut report = TrimmedObjectsReport { removed: 0, freed_bytes: 0 };
    for entry in self.entries().into_iter().filter(|entry| !keep.contains(&entry.sha256)) {
      if plan || fs_retry::remove_file(self.path(&entry.sha256)).is_ok() {
        report.removed += 1;
        report.freed_bytes += entry.bytes;
      }
    }
    report
  }

  /// Makes room for an object of `size` bytes and reserves it: past `limits.max_bytes`, and while the volume would keep
  /// less than `limits.min_free` with it, the objects used longest ago that `keep` does not name go. The objects of
  /// `keep` stay over the budget, as a run that goes on waits for them. Answers the reserve with the objects that went;
  /// a volume that has no room even then refuses with `agent_error`
  pub(crate) fn make_room(&self, size: u64, limits: Limits, keep: &HashSet<String>) -> Result<(Reserve, Vec<Entry>), Refusal> {
    // the free space of the volume of the store, which a first object finds missing
    private_dir(&self.dir).map_err(|error| Refusal::new(Code::AgentError, format!("cannot make {}: {error}", self.dir.display())))?;
    let mut reserved = RESERVED.lock().unwrap_or_else(PoisonError::into_inner);
    let all = self.entries();
    let mut held: u64 = all.iter().map(|entry| entry.bytes).sum::<u64>() + *reserved;
    let mut entries: Vec<Entry> = all.into_iter().filter(|entry| !keep.contains(&entry.sha256)).collect();
    entries.sort_by_key(|entry| entry.used);
    let mut free = available_bytes(&self.dir);
    let mut evicted = Vec::new();
    let short = |held: u64, free: Option<u64>| held.saturating_add(size) > limits.max_bytes || free.is_some_and(|free| free < limits.min_free.saturating_add(size));
    let mut oldest = entries.into_iter();
    while short(held, free) {
      let Some(entry) = oldest.next() else {
        break;
      };
      if fs_retry::remove_file(self.path(&entry.sha256)).is_ok() {
        held = held.saturating_sub(entry.bytes);
        free = free.map(|free| free.saturating_add(entry.bytes));
        evicted.push(entry);
      }
    }
    if let Some(free) = free.filter(|free| *free < limits.min_free.saturating_add(size)) {
      return Err(Refusal::new(
        Code::AgentError,
        format!(
          "no room for an object of {} in {}: the volume has {} free, and keeps {} (`branchdeck.leaseMinFree`); the objects of the runs that go on stay",
          format_size(size),
          self.dir.display(),
          format_size(free),
          format_size(limits.min_free)
        ),
      ));
    }
    *reserved += size;
    Ok((Reserve { size }, evicted))
  }

  /// A staged file for the object `sha256` of `size` bytes, after the room for it
  fn stage(&self, sha256: &str, size: u64) -> io::Result<Upload> {
    let path = self
      .staging_dir()
      .join(format!("{sha256}.{}-{}", std::process::id(), STAGINGS.fetch_add(1, Ordering::Relaxed)));
    let file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?;
    Ok(Upload {
      path,
      target: self.path(sha256),
      sha256: sha256.to_owned(),
      size,
      file: Some(HashedFile::new(file, size)),
    })
  }

  /// The uploads of `objects`, whose contents come one after another in one stream, after the room of `reserve`
  pub(crate) fn batch(&self, objects: Vec<ArtifactObject>, reserve: Reserve) -> Result<Batch, Refusal> {
    let staging = self.staging_dir();
    private_dir(&staging).map_err(|error| Refusal::new(Code::AgentError, format!("cannot make {}: {error}", staging.display())))?;
    let mut batch = Batch {
      store: self.clone(),
      objects: objects.into(),
      current: None,
      checked: Vec::new(),
      failed: None,
      _reserve: reserve,
    };
    // the staged file of the first object says at once that an upload goes on
    batch.take(&[])?;
    Ok(batch)
  }

  /// The set of the listing `listing`, which the store has
  fn read_listing(&self, listing: &ArtifactObject) -> Result<ArtifactSet, Refusal> {
    let path = self.path(&listing.sha256);
    let json = fs::read(&path).map_err(|error| Refusal::new(Code::AgentError, format!("cannot read the listing {}: {error}", path.display())))?;
    ArtifactSet::from_listing(&json).map_err(|problem| Refusal::new(Code::BadRequest, format!("the listing of the artifact set of the run: {problem}")))
  }

  /// Removes the staged files older than [`STALE_STAGING`], which a stop of the agent left. Answers a line for each
  pub(crate) fn sweep_staging(&self, now: SystemTime) -> Vec<String> {
    let Ok(read) = fs::read_dir(self.staging_dir()) else {
      return Vec::new();
    };
    read
      .filter_map(Result::ok)
      .filter(|entry| {
        entry
          .metadata()
          .and_then(|metadata| metadata.modified())
          .is_ok_and(|modified| now.duration_since(modified).unwrap_or_default() > STALE_STAGING)
      })
      .filter(|entry| fs_retry::remove_file(entry.path()).is_ok())
      .map(|entry| format!("removed the staged object {}, which a stop of the agent left", entry.path().display()))
      .collect()
  }

  /// The last change of a staged file of one of `sha256s`: a chunk of it that came
  fn last_chunk(&self, sha256s: &HashSet<&str>) -> Option<SystemTime> {
    fs::read_dir(self.staging_dir())
      .ok()?
      .filter_map(Result::ok)
      .filter(|entry| {
        entry
          .file_name()
          .to_str()
          .and_then(|name| name.split_once('.'))
          .is_some_and(|(sha256, _)| sha256s.contains(sha256))
      })
      .filter_map(|entry| entry.metadata().and_then(|metadata| metadata.modified()).ok())
      .max()
  }
}

/// The objects that the runs of `home` that go on name, in their start or in the listing of their set: the store keeps
/// them over its budget and a trim
pub(crate) fn in_use(home: &Home) -> HashSet<String> {
  let store = Store::of(home);
  Runs::new(home.runs_dir())
    .list()
    .iter()
    .filter(|run| matches!(run.exit(), Ok(None)))
    .filter_map(|run| run.spec().ok()?.artifacts)
    .flat_map(|set| {
      // a listing that is on its way names nothing yet: the client sends it before the objects of the set
      let listed = set.listing.as_ref().and_then(|listing| store.read_listing(listing).ok()).unwrap_or_default();
      let listing = set.listing.map(|listing| listing.sha256);
      set.files.into_iter().chain(listed.files).map(|file| file.sha256).chain(listing)
    })
    .collect()
}

/// The room of one upload in [`RESERVED`], given back when it drops: after the rename into the store, which counts the
/// object then, or after a refusal
#[derive(Debug)]
pub(crate) struct Reserve {
  size: u64,
}

impl Drop for Reserve {
  fn drop(&mut self) {
    let mut reserved = RESERVED.lock().unwrap_or_else(PoisonError::into_inner);
    *reserved = reserved.saturating_sub(self.size);
  }
}

/// An object that arrives into its staged file, which hashes what it takes. The staged file goes when the value drops,
/// unless [`Upload::store`] renamed it into the store
struct Upload {
  path: PathBuf,
  target: PathBuf,
  sha256: String,
  size: u64,
  /// `None` once the check took it
  file: Option<HashedFile>,
}

impl Upload {
  /// Hands the staged file to the disk; another size or SHA-256 than those of the request refuses with `bad_request`
  fn check(&mut self) -> Result<(), Refusal> {
    let (written, digest) = self
      .file
      .take()
      .map_or_else(|| Ok((0, String::new())), |file| file.finish_with(crate::sys::hand_to_disk))
      .map_err(|error| self.failed(&error))?;
    if written != self.size {
      return Err(Refusal::new(
        Code::BadRequest,
        format!("the object {} has {written} bytes, not the {} of the request", self.sha256, self.size),
      ));
    }
    if digest != self.sha256 {
      return Err(Refusal::new(
        Code::BadRequest,
        format!("the object of {} bytes has the SHA-256 {digest}, not the {} of the request", self.size, self.sha256),
      ));
    }
    Ok(())
  }

  /// Renames the checked staged file into the store
  fn store(mut self) -> Result<(), Refusal> {
    fs::set_permissions(&self.path, Permissions::from_mode(OBJECT_MODE)).map_err(|error| self.failed(&error))?;
    fs_retry::rename(&self.path, &self.target).map_err(|error| self.failed(&error))?;
    self.path = PathBuf::new();
    Ok(())
  }

  fn failed(&self, error: &io::Error) -> Refusal {
    Refusal::new(Code::AgentError, format!("cannot write the object {}: {error}", self.sha256))
  }
}

impl Write for Upload {
  fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
    self.file.as_mut().map_or(Ok(bytes.len()), |file| file.write(bytes))
  }

  fn flush(&mut self) -> io::Result<()> {
    self.file.as_mut().map_or(Ok(()), HashedFile::flush)
  }
}

impl Drop for Upload {
  fn drop(&mut self) {
    if !self.path.as_os_str().is_empty() {
      let _ = fs_retry::remove_file(&self.path);
    }
  }
}

/// The objects of one request, whose contents come one after another: each goes into a staged file of its own, or
/// nowhere when the store has it. The first failure stays here and the rest of the stream is dropped, so the client gets
/// the refusal and not a broken connection
pub(crate) struct Batch {
  store: Store,
  /// The objects whose content did not start yet
  objects: VecDeque<ArtifactObject>,
  /// The object whose content comes, with the count of its bytes to come; no upload for one that the store has
  current: Option<(Option<Upload>, u64)>,
  /// The staged objects that came whole
  checked: Vec<Upload>,
  failed: Option<Refusal>,
  _reserve: Reserve,
}

impl Batch {
  /// Stores every object of the request once all of them came as it names them, else none
  pub(crate) fn finish(mut self) -> Result<(), Refusal> {
    if let Some(refusal) = self.failed {
      return Err(refusal);
    }
    self.take(&[])?;
    if let Some((upload, left)) = self.current {
      // the check of a part names the bytes that came
      upload.map_or(Ok(()), |mut upload| upload.check())?;
      return Err(Refusal::new(Code::BadRequest, format!("the stream ends {left} bytes before the end of its last object")));
    }
    if let Some(last) = self.checked.last() {
      // the one flush of the disk, after each staged file was handed to it
      File::open(&last.path).and_then(|file| file.sync_all()).map_err(|error| last.failed(&error))?;
    }
    self.checked.into_iter().try_for_each(Upload::store)
  }

  /// Takes the next `bytes` of the stream, and each empty object that comes before a content
  fn take(&mut self, mut bytes: &[u8]) -> Result<(), Refusal> {
    loop {
      if self.current.is_none()
        && let Some(object) = self.objects.pop_front()
      {
        let upload = if self.store.has(&object.sha256) {
          None
        } else {
          let staged = self.store.stage(&object.sha256, object.size);
          Some(staged.map_err(|error| Refusal::new(Code::AgentError, format!("cannot stage the object {}: {error}", object.sha256)))?)
        };
        self.current = Some((upload, object.size));
      }
      let Some((upload, left)) = &mut self.current else {
        return if bytes.is_empty() {
          Ok(())
        } else {
          Err(Refusal::new(Code::BadRequest, "the stream goes on after its last object"))
        };
      };
      let count = usize::try_from(*left).unwrap_or(usize::MAX).min(bytes.len());
      if let Some(upload) = upload {
        upload.write_all(&bytes[..count]).map_err(|error| upload.failed(&error))?;
      }
      bytes = &bytes[count..];
      *left -= count as u64;
      if *left > 0 {
        return Ok(());
      }
      if let Some((Some(mut upload), _)) = self.current.take() {
        upload.check()?;
        self.checked.push(upload);
      }
    }
  }
}

impl Write for Batch {
  fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
    if self.failed.is_none() {
      self.failed = self.take(bytes).err();
    }
    Ok(bytes.len())
  }

  fn flush(&mut self) -> io::Result<()> {
    Ok(())
  }
}

/// The zstd stream of a request into its batch: the first error of the decompression stays here, and the rest of the
/// stream is read and dropped
pub(crate) struct Decoding {
  decoder: Option<zstd::stream::write::Decoder<'static, Batch>>,
  failed: Option<io::Error>,
}

impl Decoding {
  pub(crate) fn new(batch: Batch) -> Result<Self, Refusal> {
    let decoder = zstd::stream::write::Decoder::new(batch).map_err(|error| Refusal::new(Code::AgentError, format!("cannot start the decompression: {error}")))?;
    Ok(Self {
      decoder: Some(decoder),
      failed: None,
    })
  }

  /// The batch after the whole stream, or the refusal of the first error of the decompression
  pub(crate) fn finish(mut self) -> Result<Batch, Refusal> {
    let refused = |error: &io::Error| Refusal::new(Code::BadRequest, format!("the zstd stream of the object does not decompress: {error}"));
    if let Some(error) = &self.failed {
      return Err(refused(error));
    }
    let mut decoder = self.decoder.take().ok_or_else(|| Refusal::new(Code::AgentError, "the decompression ended twice"))?;
    decoder.flush().map_err(|error| refused(&error))?;
    Ok(decoder.into_inner())
  }
}

impl Write for Decoding {
  fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
    if self.failed.is_none()
      && let Some(decoder) = &mut self.decoder
      && let Err(error) = decoder.write_all(bytes)
    {
      self.failed = Some(error);
      self.decoder = None;
    }
    Ok(bytes.len())
  }

  fn flush(&mut self) -> io::Result<()> {
    Ok(())
  }
}

/// The limits of the wait of the phase `artifacts`
#[derive(Clone, Copy, Debug)]
pub(crate) struct WaitLimits {
  /// The whole wait
  pub(crate) deadline: Duration,
  /// The wait without a new object of the set or a chunk of one
  pub(crate) stall: Duration,
}

/// The file of a run that takes the files of its artifact set
const TAKES_FILES: &str = "takes_files";

/// How often `Request::TakesFiles` looks at the run directory
const TAKES_POLL: Duration = Duration::from_millis(200);

/// Notes in the run directory that the client may send the files of the set
pub(crate) fn mark_takes_files(run: &RunDir) -> Result<(), Refusal> {
  write_private(&run.path().join(TAKES_FILES), b"").map_err(|error| Refusal::new(Code::AgentError, format!("cannot note that the run takes its files: {error}")))
}

/// Waits until the run takes the files of its set ([`mark_takes_files`]); `artifacts_missing` when it ended before, with
/// the words of its own refusal
pub(crate) async fn until_files_are_taken(run: &RunDir) -> Result<(), Refusal> {
  loop {
    if run.path().join(TAKES_FILES).exists() {
      return Ok(());
    }
    if let Ok(Some(end)) = run.exit() {
      let why = match end {
        ExitRecord::Refused { refused } => format!(": {}", refused.message),
        ExitRecord::Code { .. } => String::new(),
      };
      return Err(Refusal::new(
        Code::ArtifactsMissing,
        format!("the run ended before it took the files of its artifact set{why}"),
      ));
    }
    tokio::time::sleep(TAKES_POLL).await;
  }
}

/// The phase `artifacts` of a run: waits for the objects of `set` in the store, those of its listing after the listing,
/// then copies each into its path under `run/artifacts/`, each directory with the mode 0700, each file 0600, or 0700
/// when it is executable, and counts a use of each object. The wait ends with `artifacts_missing` at the deadline of
/// `limits`, or after its stall time without a new object of the set and a chunk of one. Answers `false` when `stop`
/// ended the wait. A wait longer than `say_after` says so once
pub(crate) fn lay_out(
  home: &Home,
  run: &RunDir,
  set: &ArtifactSet,
  limits: WaitLimits,
  stop: &dyn Fn() -> bool,
  say: &mut dyn FnMut(&str),
  say_after: Duration,
) -> Result<bool, Refusal> {
  let store = Store::of(home);
  for dir in [store.dir.clone(), store.staging_dir()] {
    private_dir(&dir).map_err(|error| Refusal::new(Code::AgentError, format!("cannot make {}: {error}", dir.display())))?;
  }
  let mut wait = Wait {
    // the watch comes before the first look, so no object that lands between a look and a wait is lost
    watch: Watch::new(&[&store.dir, &store.staging_dir()]),
    store: &store,
    limits,
    stop,
    started: Instant::now(),
    say_after: Some(say_after),
  };
  let listed;
  let set = match &set.listing {
    None => set,
    Some(listing) => {
      if !wait.for_objects(&[(&listing.sha256, listing.size)], "the listing of the artifact set", say)? {
        return Ok(false);
      }
      store.touch(&listing.sha256);
      listed = store.read_listing(listing)?;
      &listed
    }
  };
  let mut seen = HashSet::new();
  let objects: Vec<(&str, u64)> = set
    .files
    .iter()
    .filter(|file| seen.insert(file.sha256.as_str()))
    .map(|file| (file.sha256.as_str(), file.size))
    .collect();
  if !wait.for_objects(&objects, "the artifact set", say)? {
    return Ok(false);
  }
  copy_tree(&store, set, &run.artifacts_path())?;
  say(&format!(
    "laid out the {} files of the artifact set, {}, in {}",
    set.files.len(),
    format_size(set.bytes()),
    run.artifacts_path().display()
  ));
  Ok(true)
}

/// The wait of the phase `artifacts` for objects in the store, one deadline for the listing of a set and its objects
struct Wait<'a> {
  watch: Watch,
  store: &'a Store,
  limits: WaitLimits,
  stop: &'a dyn Fn() -> bool,
  started: Instant,
  /// `None` once the wait said that it waits
  say_after: Option<Duration>,
}

impl Wait<'_> {
  /// Waits until the store has `objects`, which are of `what`. Answers `false` when the stop ended the wait
  fn for_objects(&mut self, objects: &[(&str, u64)], what: &str, say: &mut dyn FnMut(&str)) -> Result<bool, Refusal> {
    let mut last_new = SystemTime::now();
    let mut missing: Vec<(&str, u64)> = objects.iter().copied().filter(|(sha256, _)| !self.store.has(sha256)).collect();
    while !missing.is_empty() {
      if (self.stop)() {
        return Ok(false);
      }
      let before = missing.len();
      missing.retain(|(sha256, _)| !self.store.has(sha256));
      if missing.len() < before {
        last_new = SystemTime::now();
      }
      if missing.is_empty() {
        break;
      }
      let names: HashSet<&str> = missing.iter().map(|(sha256, _)| *sha256).collect();
      let quiet_since = self.store.last_chunk(&names).map_or(last_new, |chunk| chunk.max(last_new));
      let quiet = quiet_since.elapsed().unwrap_or_default();
      let failure = if self.started.elapsed() >= self.limits.deadline {
        Some(format!("did not come in {} s", self.limits.deadline.as_secs_f64()))
      } else if quiet >= self.limits.stall {
        Some(format!("did not come, and none came for {} s, so its client is gone", self.limits.stall.as_secs_f64()))
      } else {
        None
      };
      if let Some(failure) = failure {
        let bytes: u64 = missing.iter().map(|(_, size)| size).sum();
        return Err(Refusal::new(
          Code::ArtifactsMissing,
          format!(
            "{} of the {} objects of {what} of the run ({}) {failure}: nothing ran",
            missing.len(),
            objects.len(),
            format_size(bytes)
          ),
        ));
      }
      if self.say_after.is_some_and(|after| self.started.elapsed() > after) {
        self.say_after = None;
        say(&format!("waiting for {} of the {} objects of {what}", missing.len(), objects.len()));
      }
      if missing.len() > MANY_MISSING {
        std::thread::sleep(LOOK_PAUSE.min(self.limits.stall));
      }
      self.watch.wait(RECHECK.min(self.limits.stall).min(self.limits.deadline));
    }
    Ok(true)
  }
}

/// Copies each file of `set` from its object into `root`, a clone where the file system has one, then makes its empty
/// directories and last its links, so no file is written through a link
fn copy_tree(store: &Store, set: &ArtifactSet, root: &Path) -> Result<(), Refusal> {
  let failed = |what: &Path, error: io::Error| Refusal::new(Code::AgentError, format!("cannot lay out {}: {error}", what.display()));
  remove_entry(root).map_err(|error| failed(root, error))?;
  private_dir(root).map_err(|error| failed(root, error))?;
  // each directory of the set once, made below the root with the mode 0700
  let mut dirs: BTreeSet<PathBuf> = BTreeSet::new();
  let mut make_dirs = |path: &Path| {
    let mut dir = root.to_path_buf();
    path.components().try_for_each(|part| {
      dir.push(part);
      if dirs.insert(dir.clone()) {
        private_dir(&dir).map_err(|error| failed(&dir, error))
      } else {
        Ok(())
      }
    })
  };
  let parent = |path: &str| PathBuf::from(path.rsplit_once('/').map_or("", |(dir, _)| dir));
  for file in &set.files {
    let target = root.join(&file.path);
    make_dirs(&parent(&file.path))?;
    fs::copy(store.path(&file.sha256), &target).map_err(|error| failed(&target, error))?;
    let mode = if file.executable { 0o700 } else { 0o600 };
    fs::set_permissions(&target, Permissions::from_mode(mode)).map_err(|error| failed(&target, error))?;
    store.touch(&file.sha256);
  }
  for dir in &set.dirs {
    make_dirs(Path::new(dir))?;
  }
  for link in &set.links {
    make_dirs(&parent(&link.path))?;
  }
  for link in &set.links {
    let path = root.join(&link.path);
    symlink(&link.target, &path).map_err(|error| failed(&path, error))?;
  }
  Ok(())
}

/// Removes the tree of the artifact set of an ended run, if it has one
pub(crate) fn remove_tree(run: &RunDir) -> io::Result<bool> {
  let tree = run.artifacts_path();
  if fs::symlink_metadata(&tree).is_err() {
    return Ok(false);
  }
  remove_entry(&tree).map(|()| true)
}

#[cfg(test)]
#[path = "objects_test.rs"]
mod objects_test;
