use crate::resources::{FILES, VIEWS, read, read_from_dir};
use base64::Engine;

/// Every view is the page, as `text/html;profile=mcp-app`; a file the build lacks and another scheme are none
#[test]
fn a_view_is_the_page_and_a_missing_file_is_none() {
  for view in VIEWS {
    let contents = read(&format!("ui://branch-deck/{view}")).unwrap();
    assert_eq!(contents["mimeType"], "text/html;profile=mcp-app");
    assert!(contents["text"].as_str().is_some_and(|page| page.contains("<html")), "{contents}");
  }
  assert!(read("ui://branch-deck/nothing.js").is_none());
  assert!(read("ui://other/main").is_none());
}

/// Each file of the build is a resource by its path, its text or its bytes
#[test]
fn each_file_of_the_build_is_a_resource() {
  for (path, bytes) in FILES {
    let contents = read(&format!("ui://branch-deck/{path}")).unwrap();
    assert!(contents.get("text").is_some() || contents.get("blob").is_some(), "{path}");
    assert!(!bytes.is_empty() || contents["text"] == "", "{path}");
  }
}

/// A live dist directory serves updated views and assets directly from disk and rejects path traversal
#[test]
fn live_dist_serves_views_assets_and_rejects_traversal() {
  let root = std::env::temp_dir().join(format!("branch-deck-live-dist-{}", std::process::id()));
  let _ = std::fs::remove_dir_all(&root);
  std::fs::create_dir_all(root.join("assets")).unwrap();
  std::fs::write(root.join("index.html"), "<!doctype html><title>v1</title>").unwrap();
  std::fs::write(root.join("assets/app.js"), "console.log('v1')").unwrap();
  std::fs::write(root.join("assets/icon.png"), [137_u8, 80, 78, 71]).unwrap();
  std::fs::write(root.join("../branch-deck-live-dist-secret.txt"), "nope").unwrap();

  let main = read_from_dir(&root, "ui://branch-deck/main").unwrap();
  assert_eq!(main["mimeType"], "text/html;profile=mcp-app");
  assert_eq!(main["text"], "<!doctype html><title>v1</title>");

  let script = read_from_dir(&root, "ui://branch-deck/assets/app.js").unwrap();
  assert_eq!(script["mimeType"], "text/javascript");
  assert_eq!(script["text"], "console.log('v1')");

  let icon = read_from_dir(&root, "ui://branch-deck/assets/icon.png").unwrap();
  assert_eq!(icon["mimeType"], "image/png");
  assert_eq!(icon["blob"], base64::engine::general_purpose::STANDARD.encode([137_u8, 80, 78, 71]));

  // Live edit on disk takes effect on the next read without rebuilding.
  std::fs::write(root.join("index.html"), "<!doctype html><title>v2</title>").unwrap();
  let updated = read_from_dir(&root, "ui://branch-deck/main").unwrap();
  assert_eq!(updated["text"], "<!doctype html><title>v2</title>");

  assert!(read_from_dir(&root, "ui://branch-deck/../branch-deck-live-dist-secret.txt").is_none());
  assert!(read_from_dir(&root, "ui://branch-deck//etc/hosts").is_none());
  assert!(read_from_dir(&root, "ui://branch-deck/assets\\app.js").is_none());
  assert!(read_from_dir(&root, "ui://branch-deck/missing.js").is_none());

  let _ = std::fs::remove_dir_all(&root);
  let _ = std::fs::remove_file(std::env::temp_dir().join("branch-deck-live-dist-secret.txt"));
}

/// The views are those of the app file of the contract, each with its page
#[test]
fn the_views_are_the_views_of_the_app_file() {
  let example = std::fs::read_to_string(
    std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_else(|| env!("CARGO_MANIFEST_DIR").into()))
      .join("../../docs/design/ide-embedding/protocol/examples/branch-deck.yaml"),
  )
  .unwrap();
  let resources: Vec<&str> = example
    .split("resource: ui://branch-deck/")
    .skip(1)
    .filter_map(|rest| rest.split([',', ' ']).next())
    .collect();
  assert_eq!(resources, VIEWS);
}
