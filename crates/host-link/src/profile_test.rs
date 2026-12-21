use crate::profile::{HostProfile, MAX_NOTES_BYTES, ProfileError, RawHostProfile, is_valid_capability};
use pretty_assertions::assert_eq;

#[test]
fn valid_profile_toml_normalizes_and_deduplicates() {
  let toml = r#"
summary = "  Mac Studio M3 Ultra  "
capabilities = ["MacOS", "arm64", " fast-ssd ", "macos", "vm.net_1"]
notes = """
  Use /Volumes/ssd for heavy builds.
  Watch kern.maxvnodes.
"""
"#;
  let profile = HostProfile::from_toml(toml, Some(32), Some(262_144)).expect("valid profile");
  assert_eq!(
    profile,
    HostProfile {
      cores: Some(32),
      memory_mib: Some(262_144),
      summary: Some("Mac Studio M3 Ultra".to_owned()),
      capabilities: vec!["macos".to_owned(), "arm64".to_owned(), "fast-ssd".to_owned(), "vm.net_1".to_owned()],
      notes: Some("Use /Volumes/ssd for heavy builds.\n  Watch kern.maxvnodes.".to_owned()),
    }
  );
  assert!(!profile.is_empty());
}

#[test]
fn empty_profile_and_whitespace_fields_become_none() {
  let profile = HostProfile::from_toml("summary = \"   \"\nnotes = \"\"\"\n  \"\"\"\n", None, None).expect("empty fields");
  assert_eq!(profile, HostProfile::default());
  assert!(profile.is_empty());

  let hw = HostProfile::hardware_only(Some(16), Some(32_768));
  assert_eq!(hw.cores, Some(16));
  assert_eq!(hw.memory_mib, Some(32_768));
  assert!(!hw.is_empty());
}

#[test]
fn unknown_toml_key_is_rejected() {
  let error = RawHostProfile::parse("summary = \"ok\"\nunknown_key = true\n").unwrap_err();
  assert!(matches!(error, ProfileError::Toml(_)), "{error}");
}

#[test]
fn invalid_capability_tags_are_rejected() {
  for bad in ["", "   ", "-leading", ".dot", "_under", "has space", "a/b", "a:b", "mac@1"] {
    assert!(!is_valid_capability(bad), "{bad:?}");
    let toml = format!("capabilities = [{bad:?}]\n");
    let error = HostProfile::from_toml(&toml, None, None).unwrap_err();
    assert!(matches!(error, ProfileError::InvalidCapability { .. }), "{bad:?}: {error}");
  }
  for good in ["a", "0", "windows-vm", "gpu.rtx_4090", "x86_64"] {
    assert!(is_valid_capability(good), "{good:?}");
  }
}

#[test]
fn notes_limit_is_enforced_at_32_kib() {
  let exact = format!("notes = {:?}\n", "a".repeat(MAX_NOTES_BYTES));
  let parsed = HostProfile::from_toml(&exact, None, None).expect("exact limit fits");
  assert_eq!(parsed.notes.as_deref().map(str::len), Some(MAX_NOTES_BYTES));

  let over = format!("notes = {:?}\n", "a".repeat(MAX_NOTES_BYTES + 1));
  let error = HostProfile::from_toml(&over, None, None).unwrap_err();
  assert!(
    matches!(
      error,
      ProfileError::NotesTooLarge {
        bytes,
        limit: MAX_NOTES_BYTES
      } if bytes == MAX_NOTES_BYTES + 1
    ),
    "{error}"
  );
}
