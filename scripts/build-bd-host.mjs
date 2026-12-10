// Builds `brd-host` (crates/bd-host), the binary of the remote runs, into src-tauri/binaries for Tauri's `externalBin`.
// Run by the beforeBuildCommand of src-tauri/tauri.macos-bd-host.conf.json and src-tauri/tauri.linux-bd-host.conf.json.
// The macOS bundle carries BranchDeck.app/Contents/MacOS/brd-host, the deb and rpm packages carry /usr/bin/brd-host,
// and `brd install` links ~/.local/bin/brd-host to it (docs/design/host-runs.md). The Windows app has no brd-host.
import { buildExternalBin } from "./external-bin.mjs"

buildExternalBin("bd-host", "brd-host")
