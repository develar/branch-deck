//! The artifact set of a run (openspec/specs/cli/host/spec.md, "run: --artifacts sends prebuilt files"; docs/design/host-runs.md,
//! "Artifacts"): `brd-host run --artifacts <manifest.json>` names prebuilt files of the client, such as the test binaries of
//! a build, which the command on the host finds in `BD_HOST_ARTIFACTS`. brd-host knows nothing of what they are.
//!
//! - **The manifest** is a JSON array of `{"path": "<path in the set>", "file": "<local file>"}`, a relative file below
//!   the directory of the manifest, so a set is assembled straight from `target/` without a copy (`Artifacts::read`).
//! - **The hash**: each file by its SHA-256, on threads of their own, before the start: the set travels in
//!   `RunSpec::artifacts`.
//! - **The upload** (`Client::send_objects`), beside the pack after the start: `Request::HaveObjects` names the objects
//!   of the set, and each one that the host lacks goes as `Request::PutObject` on a connection of its own, zstd -3 on
//!   the blocking pool, [`UPLOADS`] at a time. A host that has an object never gets it again, so a set after a
//!   one-file edit sends only the binaries that the edit linked again.
//! - **The fit**: only an agent with the feature `artifacts` (`predates` without it) on the system and the processor of
//!   the client (`platform`) takes such a run (`Artifacts::fits`); the client refuses before it sends anything else

use crate::Client;
use crate::host::{AgentInfo, Host};
use futures_util::StreamExt as _;
use host_link::channel::CHUNK;
use host_link::digest::sha256_file;
use host_link::proto::{ArtifactFile, ArtifactSet, MAX_OBJECT, Reply, Request, feature};
use host_link::refusal::{Code, Refusal};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;
use sync_utils::size::format_size;
use sync_utils::span::in_current_span;
use tokio::sync::mpsc;

/// How many objects go to the host at a time, each on a connection of its own
pub(crate) const UPLOADS: usize = 4;

/// The level of zstd on the link: 5.5 times smaller for a test binary, at some 300 MB/s of one core
const ZSTD_LEVEL: i32 = 3;

/// How many compressed chunks of one object wait for their send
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
  /// How long the hash took
  pub hashed: Duration,
}

impl Artifacts {
  /// The set of the manifest at `manifest`, each file hashed on the threads of the machine. A manifest that cannot be
  /// read or is not of its shape, a file that cannot be read or is over the most of an object, and a set that cannot be
  /// laid out (`ArtifactSet::problem`) refuse with `usage`
  pub fn read(manifest: &Path) -> Result<Self, Refusal> {
    let started = std::time::Instant::now();
    let usage = |what: String| Refusal::new(Code::Usage, format!("--artifacts {}: {what}", manifest.display()));
    let text = std::fs::read(manifest).map_err(|error| usage(format!("cannot read it: {error}")))?;
    let entries: Vec<Entry> = serde_json::from_slice(&text).map_err(|error| usage(format!("not a JSON array of {{\"path\", \"file\"}}: {error}")))?;
    let base = manifest.parent().unwrap_or_else(|| Path::new("."));
    let locals: Vec<PathBuf> = entries.iter().map(|entry| base.join(&entry.file)).collect();
    let hashed = hash_all(&locals).map_err(usage)?;
    let mut files = HashMap::new();
    let set = ArtifactSet {
      files: entries
        .into_iter()
        .zip(locals)
        .zip(hashed)
        .map(|((entry, local), (sha256, size, executable))| {
          files.insert(sha256.clone(), local);
          ArtifactFile {
            path: entry.path,
            sha256,
            size,
            executable,
          }
        })
        .collect(),
    };
    if let Some(problem) = set.problem() {
      return Err(usage(problem));
    }
    Ok(Self {
      set,
      files,
      hashed: started.elapsed(),
    })
  }

  /// Refuses an agent that cannot run the set: without the feature `artifacts` with `predates`, of another system or
  /// processor than this client with `platform`
  pub(crate) fn fits(alias: &str, agent: &AgentInfo) -> Result<(), Refusal> {
    if !agent.features.iter().any(|known| known == feature::ARTIFACTS) {
      return Err(Refusal::new(
        Code::Predates,
        format!("the agent on {alias} predates artifact sets, so it would run the command without the files of --artifacts: `brd-host upgrade {alias}` sends this build"),
      ));
    }
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    if agent.os != os || agent.arch != arch {
      return Err(Refusal::new(
        Code::Platform,
        format!(
          "{alias} is {} {}, and the files of --artifacts are of this client, {os} {arch}: they would not run there",
          agent.os, agent.arch
        ),
      ));
    }
    Ok(())
  }
}

/// The SHA-256, the size and the executable bit of a file
type Hashed = (String, u64, bool);

/// The SHA-256, the size and the executable bit of each of `files`, in their order: each thread of the machine takes every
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
  let metadata = std::fs::metadata(file).map_err(|error| format!("cannot read {}: {error}", file.display()))?;
  if !metadata.is_file() {
    return Err(format!("{} is not a file", file.display()));
  }
  if metadata.len() > MAX_OBJECT {
    return Err(format!("{} has {} bytes, more than the {MAX_OBJECT} of an object", file.display(), metadata.len()));
  }
  let sha256 = sha256_file(file).map_err(|error| format!("cannot read {}: {error}", file.display()))?;
  Ok((sha256, metadata.len(), metadata.permissions().mode() & 0o111 != 0))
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
  /// Sends the objects of `artifacts` that the host lacks: one `HaveObjects`, then a `PutObject` of each missing one,
  /// [`UPLOADS`] at a time on connections of their own. `steps` takes the step lines. Ctrl+C stops the upload at the
  /// next chunk
  pub(crate) async fn send_objects(&self, host: &mut Host, artifacts: &Artifacts, steps: &(dyn Fn(&str) + Sync)) -> Result<Sent, Refusal> {
    let alias = host.alias().to_owned();
    let objects: Vec<String> = artifacts.set.objects().into_iter().map(str::to_owned).collect();
    let (channel, reply) = host.request(&Request::HaveObjects { sha256s: objects.clone() }, self.timing.read).await?;
    channel.close().await;
    let missing = match reply {
      Reply::Objects { missing } => missing,
      Reply::Refused { code, message } => return Err(host.agent_refusal(&code, &message)),
      reply => return Err(host.unexpected(&reply)),
    };
    let size_of = |sha256: &str| artifacts.set.files.iter().find(|file| file.sha256 == sha256).map_or(0, |file| file.size);
    let bytes: u64 = missing.iter().map(|sha256| size_of(sha256)).sum();
    steps(&format!(
      "> {alias}: send {} of the {} objects of the artifact set, {}; {alias} has the others",
      missing.len(),
      objects.len(),
      format_size(bytes)
    ));
    let mut sent = Sent::default();
    let mut uploads = futures_util::stream::iter(missing.iter().map(|sha256| {
      let mut host = host.clone();
      let file = artifacts.files.get(sha256).cloned().unwrap_or_default();
      let size = size_of(sha256);
      async move { self.put_object(&mut host, sha256, &file, size).await.map(|compressed| (size, compressed)) }
    }))
    .buffer_unordered(UPLOADS);
    while let Some(put) = uploads.next().await {
      let (size, compressed) = put?;
      sent.objects += 1;
      sent.bytes += size;
      sent.compressed += compressed;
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

  /// Sends the object `sha256` of `size` bytes from `file` as its zstd stream, compressed on the blocking pool, and
  /// waits for the answer of the agent. Answers the compressed bytes
  async fn put_object(&self, host: &mut Host, sha256: &str, file: &Path, size: u64) -> Result<u64, Refusal> {
    let (mut channel, _) = host.connect().await?;
    let request = Request::PutObject { sha256: sha256.to_owned(), size };
    channel.send(&request).await.map_err(|error| host.link_refusal(&error))?;
    let (chunks, mut taken) = mpsc::channel::<io::Result<Vec<u8>>>(CHUNKS);
    let path = file.to_path_buf();
    // the drop of `taken` on every way out ends the compression at its next chunk
    let _compressing = tokio::task::spawn_blocking(in_current_span(move || compress(&path, &chunks)));
    let mut compressed = 0u64;
    while let Some(chunk) = taken.recv().await {
      if self.interrupted() {
        return Err(Refusal::new(Code::Interrupted, "Ctrl+C stopped the upload of the artifact set"));
      }
      let chunk = chunk.map_err(|error| Refusal::new(Code::Usage, format!("cannot read {} of --artifacts: {error}", file.display())))?;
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

/// Reads `path` through zstd into chunks of at most [`CHUNK`] bytes for `chunks`, up to its end or the drop of the
/// receiver. A read that fails ends the chunks with its error
fn compress(path: &Path, chunks: &mpsc::Sender<io::Result<Vec<u8>>>) {
  let mut encoder = match File::open(path).and_then(|file| zstd::stream::read::Encoder::new(file, ZSTD_LEVEL)) {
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
