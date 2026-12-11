//! The app's `tracing` events as records of the `log` facade, which `tauri_plugin_log` writes, each with the spans it ran
//! in: `execute{params=…}:operation{operation_id=…}: message`.
//!
//! Without a subscriber, `tracing` hands its events to `log` itself (its `log` feature) but drops their spans, so the log
//! could not tell which command or operation wrote a line. Once [`install`] set this subscriber, `tracing` stops
//! emitting records of its own; what crates log through `log` directly goes to the plugin as before.
//!
//! A span that ran a second or longer writes a line when it closes, `…:landing_needs: closed elapsed_ms=48210`
//! ([`SlowSpans`]): the log tells where the time of a slow step went, not only when its parts started.

use std::fmt::Write as _;
use std::io::{self, Write};
use std::time::{Duration, Instant};
use tracing::span::{Attributes, Id};
use tracing::{Level, Metadata, Subscriber};
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::fmt::format::{DefaultFields, FmtSpan};
use tracing_subscriber::fmt::{FormattedFields, MakeWriter};
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::{Layer, Registry, fmt};

/// A span open at least this long writes a line when it closes
const SLOW_SPAN: Duration = Duration::from_secs(1);

/// Sets the global `tracing` subscriber that formats each event with its spans and hands the line to `log`; debug and
/// above, the level of the plugin's log, but the parsers (`log_targets`)
pub fn install() {
  if let Err(error) = tracing::subscriber::set_global_default(subscriber(SLOW_SPAN)) {
    log::warn!("Cannot route tracing to the log: {error}");
  }
}

/// The subscriber of [`install`], whose spans open at least `slow` write a line when they close
pub(crate) fn subscriber(slow: Duration) -> impl Subscriber + Send + Sync {
  let lines = fmt::layer()
    .with_writer(LogRecords)
    .with_ansi(false)
    // the plugin writes the time, the level and the target of the record
    .without_time()
    .with_level(false)
    .with_target(false)
    // a line when a span starts, as `tracing` wrote one for each span before: which command ran, which git it started
    .with_span_events(FmtSpan::NEW)
    .with_filter(log_targets());
  Registry::default().with(lines).with(SlowSpans { threshold: slow }.with_filter(log_targets()))
}

/// Writes a line when a span closes that was open at least `threshold`, named as the line of its start, with the time it
/// was open: the wall time, its waits included
struct SlowSpans {
  threshold: Duration,
}

/// When a span opened
struct Opened(Instant);

impl<S> Layer<S> for SlowSpans
where
  S: Subscriber + for<'a> LookupSpan<'a>,
{
  fn on_new_span(&self, _attributes: &Attributes<'_>, id: &Id, context: Context<'_, S>) {
    if let Some(span) = context.span(id) {
      span.extensions_mut().insert(Opened(Instant::now()));
    }
  }

  fn on_close(&self, id: Id, context: Context<'_, S>) {
    let Some(span) = context.span(&id) else { return };
    let Some(elapsed) = span.extensions().get::<Opened>().map(|opened| opened.0.elapsed()) else {
      return;
    };
    if elapsed < self.threshold {
      return;
    }
    // `name{fields}` from the root, as the line of its start (the fields the line layer formatted)
    let mut chain = String::new();
    for scope in span.scope().from_root() {
      if !chain.is_empty() {
        chain.push(':');
      }
      chain.push_str(scope.name());
      if let Some(fields) = scope.extensions().get::<FormattedFields<DefaultFields>>().filter(|fields| !fields.is_empty()) {
        let _ = write!(chain, "{{{}}}", fields.as_str());
      }
    }
    let metadata = span.metadata();
    let mut record = LogRecord::new(Level::INFO, metadata.target(), metadata.module_path(), metadata.file(), metadata.line());
    record.text = format!("{chain}: closed elapsed_ms={}", elapsed.as_millis()).into_bytes();
  }
}

/// Debug and above, but the parsers of rust-analyzer, which open an INFO span for each step of each file they parse: the
/// 2810 files of one landing check in a large repository wrote 17 000 lines, most of the log, and rotated the lines of a
/// day out in hours (the retention of `LOG_FILE_BYTES`); their warnings stay
pub(crate) fn log_targets() -> Targets {
  Targets::new()
    .with_default(LevelFilter::DEBUG)
    .with_target("ra_ap_syntax", LevelFilter::WARN)
    .with_target("ra_ap_parser", LevelFilter::WARN)
}

/// Makes a [`LogRecord`] for each event, with the event's level and target
struct LogRecords;

impl<'a> MakeWriter<'a> for LogRecords {
  type Writer = LogRecord;

  fn make_writer(&'a self) -> Self::Writer {
    LogRecord::new(Level::INFO, "branch_deck", None, None, None)
  }

  fn make_writer_for(&'a self, meta: &Metadata<'_>) -> Self::Writer {
    LogRecord::new(*meta.level(), meta.target(), meta.module_path(), meta.file(), meta.line())
  }
}

/// The text of one formatted event, logged as one record when the formatter drops it
struct LogRecord {
  level: log::Level,
  target: String,
  module_path: Option<String>,
  file: Option<String>,
  line: Option<u32>,
  text: Vec<u8>,
}

impl LogRecord {
  fn new(level: Level, target: &str, module_path: Option<&str>, file: Option<&str>, line: Option<u32>) -> Self {
    let level = match level {
      Level::ERROR => log::Level::Error,
      Level::WARN => log::Level::Warn,
      Level::INFO => log::Level::Info,
      Level::DEBUG => log::Level::Debug,
      Level::TRACE => log::Level::Trace,
    };
    Self {
      level,
      target: target.to_owned(),
      module_path: module_path.map(str::to_owned),
      file: file.map(str::to_owned),
      line,
      text: Vec::new(),
    }
  }
}

impl Write for LogRecord {
  fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
    self.text.extend_from_slice(bytes);
    Ok(bytes.len())
  }

  fn flush(&mut self) -> io::Result<()> {
    Ok(())
  }
}

impl Drop for LogRecord {
  fn drop(&mut self) {
    let text = String::from_utf8_lossy(&self.text);
    let text = text.trim_end();
    if text.is_empty() {
      return;
    }
    let logger = log::logger();
    let metadata = log::Metadata::builder().level(self.level).target(&self.target).build();
    if logger.enabled(&metadata) {
      logger.log(
        &log::Record::builder()
          .metadata(metadata)
          .module_path(self.module_path.as_deref())
          .file(self.file.as_deref())
          .line(self.line)
          .args(format_args!("{text}"))
          .build(),
      );
    }
  }
}
