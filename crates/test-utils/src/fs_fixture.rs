//! Files and directories of a test on the disk: a file of a size, the names a directory holds

use std::path::Path;

/// A file of `size` bytes at `path` under `root`, its parent directories created
pub fn sized_file(root: &Path, path: &str, size: usize) {
  let path = root.join(path);
  std::fs::create_dir_all(path.parent().unwrap()).unwrap();
  std::fs::write(path, vec![b'x'; size]).unwrap();
}

/// The names of the entries of `dir`, sorted
#[must_use]
pub fn entry_names(dir: &Path) -> Vec<String> {
  let mut names: Vec<String> = std::fs::read_dir(dir)
    .unwrap()
    .flatten()
    .map(|entry| entry.file_name().to_string_lossy().into_owned())
    .collect();
  names.sort();
  names
}
