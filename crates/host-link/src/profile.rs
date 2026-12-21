//! The profile of a host: hardware facts that the agent reads at each hello (`cores`, `memory_mib`) and optional
//! operator metadata from `~/.config/brd-host/agent/profile.toml` (`summary`, `capabilities`, `notes`).
//!
//! `RawHostProfile` is the TOML file shape with `deny_unknown_fields`, so a typo in `profile.toml` is caught and logged
//! instead of silently ignored. `HostProfile` is the validated wire and cache shape sent in `Reply::Hello`.

use serde::{Deserialize, Serialize};

/// The name of the optional user profile file under `~/.config/brd-host/agent/`
pub const PROFILE_FILE: &str = "profile.toml";

/// The largest `notes` text allowed in a host profile, in UTF-8 bytes (32 KiB)
pub const MAX_NOTES_BYTES: usize = 32 * 1024;

/// Hardware facts and optional user metadata of one host, sent in `Reply::Hello` and cached by the client
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct HostProfile {
  /// Logical CPU cores reported by the host (`std::thread::available_parallelism`)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cores: Option<u32>,
  /// Total physical RAM in MiB reported by the host
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub memory_mib: Option<u64>,
  /// Short one-line description of the host from `profile.toml`
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub summary: Option<String>,
  /// Normalized, deduplicated capability tags (`[a-z0-9][a-z0-9._-]*`) from `profile.toml`
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub capabilities: Vec<String>,
  /// Longer operator notes and caveats for agents from `profile.toml` (at most `MAX_NOTES_BYTES`)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub notes: Option<String>,
}

/// The raw TOML shape of `~/.config/brd-host/agent/profile.toml`
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawHostProfile {
  pub summary: Option<String>,
  #[serde(default)]
  pub capabilities: Vec<String>,
  pub notes: Option<String>,
}

/// Why a `profile.toml` file is invalid
#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
  #[error("invalid TOML: {0}")]
  Toml(#[from] toml::de::Error),
  #[error("invalid capability tag {tag:?}: must match [a-z0-9][a-z0-9._-]*")]
  InvalidCapability { tag: String },
  #[error("notes is {bytes} bytes, above the {limit}-byte limit")]
  NotesTooLarge { bytes: usize, limit: usize },
}

/// Whether `tag` is a valid normalized capability tag: `[a-z0-9][a-z0-9._-]*`
pub fn is_valid_capability(tag: &str) -> bool {
  let mut bytes = tag.bytes();
  let Some(first) = bytes.next() else {
    return false;
  };
  if !matches!(first, b'a'..=b'z' | b'0'..=b'9') {
    return false;
  }
  bytes.all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-'))
}

impl RawHostProfile {
  /// Parses the TOML text of `profile.toml`
  pub fn parse(text: &str) -> Result<Self, ProfileError> {
    Ok(toml::from_str(text)?)
  }

  /// Validates and normalizes the raw profile and combines it with hardware facts
  pub fn into_profile(self, cores: Option<u32>, memory_mib: Option<u64>) -> Result<HostProfile, ProfileError> {
    let summary = self.summary.map(|value| value.trim().to_owned()).filter(|value| !value.is_empty());

    let mut capabilities = Vec::with_capacity(self.capabilities.len());
    for raw in self.capabilities {
      let normalized = raw.trim().to_ascii_lowercase();
      if !is_valid_capability(&normalized) {
        return Err(ProfileError::InvalidCapability { tag: raw });
      }
      if !capabilities.contains(&normalized) {
        capabilities.push(normalized);
      }
    }

    let notes = match self.notes {
      Some(value) => {
        let trimmed = value.trim();
        if trimmed.len() > MAX_NOTES_BYTES {
          return Err(ProfileError::NotesTooLarge {
            bytes: trimmed.len(),
            limit: MAX_NOTES_BYTES,
          });
        }
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
      }
      None => None,
    };

    Ok(HostProfile {
      cores,
      memory_mib,
      summary,
      capabilities,
      notes,
    })
  }
}

impl HostProfile {
  /// A profile containing only auto-detected hardware facts
  pub const fn hardware_only(cores: Option<u32>, memory_mib: Option<u64>) -> Self {
    Self {
      cores,
      memory_mib,
      summary: None,
      capabilities: Vec::new(),
      notes: None,
    }
  }

  /// Parses `profile.toml` text and combines it with auto-detected hardware facts
  pub fn from_toml(text: &str, cores: Option<u32>, memory_mib: Option<u64>) -> Result<Self, ProfileError> {
    RawHostProfile::parse(text)?.into_profile(cores, memory_mib)
  }

  /// Whether every field of the profile is unset or empty
  pub const fn is_empty(&self) -> bool {
    self.cores.is_none() && self.memory_mib.is_none() && self.summary.is_none() && self.capabilities.is_empty() && self.notes.is_none()
  }
}
