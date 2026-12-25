//! The environment of an accio of this machine in a test: an `ACCIO_HOME` of its own, and nothing of the machine beside it

use crate::env_vars::EnvVars;
use std::ffi::OsStr;
use std::path::Path;

/// Sets the environment of an accio whose index lives in `home`, while the returned guard lives.
///
/// No embedding model (`ACCIO_MODEL_DIR` names none, `ACCIO_NO_DOWNLOAD`): the tests ask no semantic search, and the
/// build of a new home fetched the model from the network, 6 of the 6.3 s of its index.
///
/// No library: the homes where accio looks for a JDK, a Kotlin, a Maven and a Gradle cache are empty. Not by
/// `ACCIO_NO_LIBS`: with it accio calls each answer incomplete when the machine has a library it left out, so a test
/// passed or failed by what the caches of the machine held.
pub fn accio_home(home: &Path) -> EnvVars {
  let nothing = home.join("nothing");
  EnvVars::set(&[
    ("ACCIO_HOME", home.as_os_str()),
    ("ACCIO_NO_DOWNLOAD", OsStr::new("1")),
    ("ACCIO_MODEL_DIR", nothing.as_os_str()),
    // empty: no JDK, and none is looked for
    ("ACCIO_JDK", OsStr::new("")),
    ("KOTLIN_HOME", nothing.as_os_str()),
    ("MAVEN_REPOSITORY", nothing.as_os_str()),
    ("GRADLE_USER_HOME", nothing.as_os_str()),
  ])
}
