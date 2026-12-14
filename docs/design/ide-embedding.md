# IDE Embedding

**Status:** Draft  
**Updated:** 2026-11-23  
**Tags:** [ide, air, mcp, protocol, windows]

## Problem

Branch Deck is a Tauri window beside the IDE where its users work. Moving it into IntelliJ IDEA must not fork the
page or the backend: the page stays the React page of `src/`, the rules stay in Rust
([Rust as the Domain Authority](rust-domain-authority.md)), and the windows stay windows: a main window, a review per
target, Settings, two dialogs.

The IDE side is Air of idea-1, which already hosts MCP Apps (SEP-1865) in the agent session. That host has no tool
window, takes one HTML document per page and routes every message through Kotlin, so a big diff would cross the JVM
twice. Air needed a general way to host an app of the user; Branch Deck is its first app.

## Solution Overview

The IDE reads `~/.air/apps/branch-deck.yaml` (written by the installer of Branch Deck) and starts the bridge
`branch-deck ide` (`branch-deck ide` its alias) for each project, after the user's consent; it reads the executable of the command only after the user
answered. The IDE side is behind the registry key `air.apps.enabled` of Air, off by default: without it a project opens
no apps channel, and the IDE shows no app. The page runs in a sandboxed frame of the IDE with its own
origin. Three links carry one protocol, `x-air-app`: the frame talks MCP Apps to a host page by postMessage; the host
page talks to `air-ide` (the Rust library of Air) over the native link of its web view; `air-ide` talks MCP to the
bridge over stdio. Kotlin places the views and holds the browsers, but it is not in the path of the data. `air-ide`
serves the host page itself, as a native page that binds no port.

The bridge is a client of the one backend of the user ([Backend Protocol](backend-protocol.md)): the process of the
desktop app, whose socket it joins, and which it starts without a window (`--background`) when it does not run. So the
app and every project of the IDE share the sessions, the polls of the remotes, the last check and the estimates of the
robots. Where the app cannot run (no display, another build with a window open, Windows while the job of Air refuses
the breakaway of the app), the bridge serves the IDE with a backend of its own process, on the same data directories
(`org.develar.branch-deck`), and comes back to the app's once a backend of its build appears.

## Design

### Architecture

```mermaid
flowchart LR
    subgraph IDE["IntelliJ IDEA"]
        K["Kotlin: places, actions, consent banner"]
        subgraph WV["web view of a view"]
            H["host page<br/>air-app-host://host/ (from air-ide)"]
            F["frame of Branch Deck<br/>air-app://branch-deck"]
        end
        A["air-ide (Rust)<br/>air-apps: registry, consent,<br/>process, mirrors, events"]
    end
    B["branch-deck ide<br/>(the bridge, ide-host)"]
    D["the desktop app<br/>backend-host + app-api + sessions"]
    Y["~/.air/apps/branch-deck.yaml"]
    F <-- "postMessage: MCP Apps + x-air-app" --> H
    H <-- "the native link of the web view" --> A
    A <-- "stdio: MCP + x-air-app" --> B
    B <-- "socket: the backend protocol<br/>(or a backend of its own process)" --> D
    K <-- "apps channel, native pages (FFM)" --> A
    K -. "load #ticket=native, executeJavaScript" .-> H
    Y --> A
```

The registry of `air-apps` turns the YAML into the apps channel of a project; Kotlin builds a tool window, a tab, an
editor tab, a frame or a dialog for each instance in it. Only the holder of the apps channel gets the native page of
an instance, which binds no port and takes no ticket, so a page never says which window it is. The web view loads
`air-app-host://host/#ticket=native` (`https://host.air-app-host.invalid/` in the remote engine), and the messages of
the page go over the native link of the web view. After the end of the link, `air-ide` gives the page a new link by
`window.airAppHost.connect`. The files of the frame of Branch Deck (`air-app://branch-deck/<path>`, or
`https://branch-deck.air-app.invalid/<path>` in the remote engine, a stable origin) come from the web view, which reads
them through `air-ide` from `branch-deck ide` by `resources/read`. A JCEF browser of the remote engine keeps the
storage of its page in memory, so the `localStorage` of the frame ends with the browser.

Branch Deck speaks two of the links: the page the frame link, `branch-deck ide` the app link. The page link between the host
page and `air-ide` is Air's, and a change of it changes neither. On it a mirror is one table channel,
`x-air-ide:/appView/<n>`, which every view of the mirror subscribes to through `x-air-app/viewOpen`: one state and one
`serverSeq` for each change, whatever the count of views; a `viewOpen` with the params of the view that its connection
holds answers at once with that subscription (`held: true`, without a snapshot). The events, the call events and the progress of the process
are notices of its own channel, `x-air-ide:/appLink/<n>`, which no page subscribes to and whose number changes with
each run of `branch-deck ide`. The echo of an intent holds its result in `_meta["x-air-ide"].result`. A cancel of a page call
is a notification of the root channel, which `air-ide` serves at once, never behind the call it cancels: the call gets
exactly one answer, and `branch-deck ide` gets `notifications/cancelled`.

### A call that changes state

```mermaid
sequenceDiagram
    participant F as frame (page)
    participant H as host page
    participant A as air-ide
    participant B as branch-deck ide
    F->>H: tools/call bd_invoke {execute}
    H->>A: x-air-app/toolsCall
    A->>B: tools/call (origin click, instance main:1)
    B-->>A: x-air-app/viewChanged (the ViewPatch)
    B-->>A: x-air-app/callEvent (OperationEvent)
    B-->>A: result
    A-->>H: action (view channel), callEvent (appLink channel), result: same order
    H-->>F: x-air-app/action, x-air-app/callEvent, result
```

### Key decisions

1. **Decision**: The state of a view is a mirror channel; the events are a lossless ordered stream.
   **Rationale**: a `ViewPatch` can be replaced by a snapshot (the page already handles "another epoch asks for a
   snapshot"), so `air-ide` may resync a slow page from its mirror without asking `brd`. An `OperationEvent`, a toast or
   a file diff must arrive once, so it never resyncs; a stream over the hard cap fails its call instead.
2. **Decision**: One `x-air-app/viewChanged` per `ViewPatch`, its ops by the table rule of Air: replace a part, set or
   remove one entry of a keyed part.
   **Rationale**: `TableChanges` is that shape already (parts whole, keyed parts by key with `removed*`), so the
   conversion is mechanical and generic; the `Version` of the session is the part `version`, set last in each change,
   so the page rebuilds its patch between the versions of the backend and compares them with those the commands answer. The
   news become the part `news` of the kept list, which the page tells by id, so a resync tells none twice.
3. **Decision**: The mirror key is the repository path.
   **Rationale**: `subscribe_view` answers per session, not per window, so every view of a repository shares one
   mirror, which Air keeps as one channel that each of them subscribes to; the window only matters for
   `forget_window`, which the life of the place drives.
4. **Decision**: Every tool is app-only: `bd_invoke {command, args}` and `bd_bootstrap {view, titleBar}` for the page, and the
   tools of the actions of the app file, `sync` and `open_command_palette`, for the IDE (the origin `action`).
   **Rationale**: the page already calls commands by name (`for_each_command!`), so one generic tool keeps the page
   unforked and `app-api` the one list of commands; an action of the IDE calls a tool by its name, and Air accepts an
   app-only tool from the origins `click` and `action`. No agent reaches one (`agent.tools: none`), and the origin
   `agent` is refused besides.
5. **Decision**: The channel of a command is bound to its call (`callId` is the id of the `tools/call`).
   **Rationale**: every command has at most one channel, so no argument has to name it, and the order "events before
   the answer" is the order of one stdio stream.
6. **Decision**: The life of a window comes from the place, never from the page link.
   **Rationale**: a page link ends on a reload of the web view, a sleep or an end by `air-ide` while the tab stays; `forget_page` and
   `forget_window` must follow the tab, so `viewClosed` is the only close.
7. **Decision**: Sub-windows are views: the review an editor tab per target (`instances: many`, restored after a
   restart of the IDE), Settings a frame of 880 × 640, the conflicting files and the missing commits non-modal
   dialogs; OS notifications and the Dock badge become IDE notifications and the badge of the tool window, both asked
   by brd. The close of a window of the page (`plugin:window|close`, Escape in the review and the dialogs) is
   `x-air-app/closeView` of its instance. The tool window has one frame, the main view, as the main window of the
   desktop app: its switcher of Branches, Reviews and Landing, its Activity button and side panel, its Sync and its
   Settings. Activity opens as a window of 560 × 640 where the frame has no room for the side panel. The menu of the
   desktop app is the actions of the app file, Sync Virtual Branches (the VCS menu), Branch Deck Command Palette and
   Branch Deck Settings; the title of the tool window has no action of its own, and names the progress
   ("Branch Deck: Safe Push 38%").
   **Rationale**: the IDE gives detaching, persistence and focus for free; the desktop semantics map one to one, the
   main window to one frame with the one page, stores and subscription of the desktop app.
8. **Decision**: The contract is Air's, with a copy here.
   **Rationale**: Air serves other apps with the same protocol; `docs/design/ide-embedding/protocol/` holds the
   schemas and the golden corpus of idea-1 byte for byte (the formatter of the page leaves the directory alone) plus
   `branch-deck-app.ndjson`, the app link as `branch-deck ide` writes it, which the tests of `ide-host` run. The copy
   is idea-1 37f34b2aa0e46, with `examples/branch-deck.yaml`, which starts `branch-deck ide`; the copy's `README.md`
   is idea-1's too, so it names no revision.

### Implementation notes

- `crates/app-api/src/dispatch.rs`: a command of `for_each_command!` by its name, its arguments as the page's `invoke`
  sends them, its answer as JSON or bytes, its channel one sink of JSON values. The e2e server runs every route through
  it (`crates/test-server/src/invoke.rs`), and `branch-deck ide` every `bd_invoke`.
- `crates/app-api/src/app/services.rs`: the services of a process on the user's machine (the sessions, Patronus,
  GitHub, YouTrack, the sign-ins) over a `ContextSource`, and `AppServices::into_context`, the one construction of its
  `AppContext`; the Tauri shell gives them the state it manages (`src-tauri/src/services.rs`), `branch-deck ide` the context it
  built. The seed of the main view from the frame of its session is `app_api::app::warm_start::seed`, which the init
  script of the app and `bd_bootstrap` both take.
- `crates/ide-host` (`branch-deck ide`, parsed in `src-tauri/src/main.rs` before Tauri; `branch-deck cli mcp` and
  `brd mcp` its alias): `server.rs` the connection with air-ide over the protocol of the backend, `backend.rs` the
  client of the backend (its `initialize`, its requests, its transports: the socket, the in-process connection),
  `start.rs` how it reaches the backend, `fallback.rs` the backend of its own process and the way back, `mirror.rs` the
  patch as one change, `hosts.rs` the windows as views, `notices.rs` the notifications of the IDE, `settings.rs` the
  settings as the backend tells them, `link.rs` the one ordered queue of what the bridge writes, `resources.rs` the
  files of `dist-air/` built into the binary by `build.rs` (a stub page without them; a new build of the page is picked
  up as the directory changes), `process.rs` the stdio loop, the choice of the backend and the exit code.
  `crates/bd-cli/src/architecture_test.rs` admits it to `app-api` and `backend-host` and keeps Tauri out of it.
- **The start** (`start.rs`, a pure rule `decide` of what the bridge finds): a backend of its build on the socket of the
  key of the app (`backend_host::socket::app_key` of the data directory and the app binary; `brd` names the
  `branch-deck` beside it) is joined. A held `backend.lock` is an app that starts: the bridge waits up to 15 s for its
  socket. With none, the bridge starts the app under `backend.launch.lock`, so two bridges start one app: macOS
  `/usr/bin/open -g -j -a <bundle> --args --background` (launchd starts it, with none of the environment of the IDE), a
  double fork on Linux (`/bin/sh` starts it in the background and exits: the stop of an app by Air kills its descendants
  in other process groups too), `DETACHED_PROCESS | CREATE_BREAKAWAY_FROM_JOB` on Windows; the variables of Air and of
  the IDE are left out (`app_environment`). Another build that answers `otherBuild` with `exits` lets the bridge start
  the app of its build once its lock is free; one with a window open leaves the bridge its fallback. The bridge answers
  `initialize`, `ping`, `tools/list` and `resources/read` of air-ide while the app starts, and keeps every other
  message for its backend, in their order.
- **The fallback** (`fallback.rs`): a `backend_host::host::Host` on a context of the services of the app, its desktop
  without any part, its sessions' events to every connection; the bridge is its client over the in-process transport.
  It serves where no backend of its build can run: Linux without `DISPLAY` and `WAYLAND_DISPLAY`, another build with a
  window open, Windows while the job of Air refuses the breakaway (until idea-1 IJAI-7005 ships), a start that fails or
  does not listen within 15 s, `BRANCH_DECK_IDE_BACKEND=in-process` (the tests). Every 5 s it looks for a backend of its
  build (`backend.lock` held, the socket answers `initialize`), asking another build once while it lives, and ends the
  bridge with 1 once one answers: the IDE starts it again, and it joins.
- **The system stops the app in the background** (`backend_host::background_kill`): on macOS, Background Task
  Management quits an app that runs with no window (an Accessory app, `--background` or after its last window closed)
  about 30 s after it went windowless when Login Items & Extensions → Allow in the Background is off for it, whatever
  connects to it: loginwindow sends it the Quit Apple event and a SIGTERM (seen 2026-11-24: "exited due to SIGTERM |
  sent by loginwindow", 30.9 and 35.2 s after the start, two bridges connected). Without a record the bridge would start
  the app, lose it 30 s later, end with 1, and the IDE would start it again, a loop. So the app records an end it did
  not ask for while it had no window (`backend-killed.json` in its data directory, the time and the build; from
  `RunEvent::Exit` of AppKit's `terminate:`, and from a SIGTERM, which otherwise quits it as Quit does), and a bridge of
  the same build serves its IDE itself for a day after such a kill instead of starting the app; it still joins an app
  that runs (the user opened it), and its fallback goes back to the app once one answers. The bridge whose app was
  killed under it ends with 1 as for any end of its backend: the IDE starts it again once, and the new bridge reads the
  record. The first bridge that serves for a record tells the IDE once ("Cannot keep Branch Deck running in the
  background", Open Login Items, the tool `open_login_items`), claimed in `backend-killed.told`, so a second IDE does not
  tell it again. A switch of a live connection to the fallback was not chosen: the views, the mirrors and the windows
  of the connection belong to its backend, and the existing way between backends is the restart of the bridge.
- **The ends**: the end of the stdin ends the connection to the backend and the bridge with 0; an end of the backend
  first ends it with 1, after which the IDE starts it again.
- **The places** are the windows of the connection of the bridge: `viewShown`, `viewHidden` and `viewClosed` are
  `x-branch-deck/windowShown`, `windowHidden` and `windowClosed` of the window of the instance, and `bd_bootstrap` is
  `x-branch-deck/pageLoaded` of it. The connection declares the host request `openWindow` and no other
  part of a desktop: the IDE shows its views itself, so it takes no `showWindow`; the updater, the menu, the restart, the
  folder dialog and the install answer as a desktop without them.
- **The settings** are the backend's: the bridge reads the keys of its rules (the recent projects, `ideRootPicks`, the
  switch of the notifications) from the snapshot of the main window (`x-branch-deck/bootstrap`) and each
  `settings_changed`, and writes through `set_setting` of its own window `bridge`, so every view takes the change as
  another's.
- **The window of a call** is the instance of its view: the main window for `main:<n>`, else the instance itself
  (`review:3`), so two review tabs are two windows of `forget_window`. A sub-window opened by `open_sub_window` is
  `x-air-app/openView` of the view of its URL (`/review` → `review`), with `params.data` the data of the open; a
  review is keyed `<kind>:<target>` (`branch:feature`), any other view by its window id. A second open answered with
  the instance shown already sends it `init-data-updated {data}` and `setViewTitle`.
- **A mirror** subscribes the repository channel once for all the views of a repository, under a window of the bridge
  (`mirror:<path>`), and the last unsubscribe ends that subscription; its state holds the `version` of the view, set
  last in each change, and each `x-branch-deck/viewPatched` of its window is one change. `set_demand` of a view is
  `x-branch-deck/setDemand` of the window of its mirror, and its demand is the union of the demands of the views of the
  mirror (`Demand::union`), which the bridge keeps by instance: the main view and a review share one subscription, so
  the demand of one never takes back what the other asks. The session dropping the subscription of a shown mirror
  is `x-air-app/viewEnded {reason: "sessionClosed"}`, the one reason of the contract: the bridge cannot tell a repository that
  is gone from a session that closed. Air ends the channel of the mirror for each view of it with that reason, and
  an exit of the bridge ends each mirror with `serverExited` before it fails the calls in flight. A subscription again to a
  mirror the bridge holds (`bd_invoke` of `subscribe_view` from the page, or `x-air-app/subscribe` of another view) is
  `x-branch-deck/followPrefix` of the window of the mirror: the channel takes the session of the prefix the git config
  names now, as a window of the desktop app that subscribes again does, and a channel of another prefix moves to that
  session, a resync of each of its windows before the answer, which the mirror takes in one change that replaces every
  part (`MirrorView::parts`, the `version` of another epoch last); none of the patches of the old session reaches the
  mirror after it, and the window takes the demand the views set last. So a
  prefix set in a terminal, in Settings or as the app's prefix reaches every view of the mirror, and the channel of the
  mirror never ends for it. A patch of the session into another epoch (the session opened anew: a slot of a lease pool
  leased again), or past a patch the mirror lacks, applies to no view the mirror holds: the bridge reads the view anew
  (`get_snapshot` of the window of the mirror), the patches after it waiting, and the mirror takes it in one change of
  every part; a session that answers no view ends the mirror with `sessionClosed`. The news of that view and of the
  patches it caught up are told as those of a patch (`untold_news`): each past the last one the mirror told of the
  numbering of the view (`RepositoryView::news_line`, the epoch the session began its count at, which a session opened
  anew in place numbers on), so none that came while it read is lost and none is told twice; a view of another
  numbering (the first of the mirror, the session of another prefix) has its news told before the mirror came.
- **`bd_bootstrap {view, titleBar}`** gives `settings: {values, version}` (the snapshot of the window, `window_snapshot`),
  `warmFrame` (the `CachedModel` of the repository of the main view, or null), `initData` (`{repositoryPath, roots,
  params}` of the main view, `{data, params}` of another), `titleBar: {kind: "native", checkForUpdates: false,
  folderDialog: false, progressText: true}` and `homeDir`, the home directory of `branch-deck ide` (`dirs::home_dir`, which
  `homeDir` of Tauri reads in the desktop app). The desktop of the bridge has no folder dialog (`DialogHost::has_folder_dialog`),
  so the page offers no Open Repository… beside its selector or in the command palette and no Add Companion…; the roots
  of the project are its repositories, and one root shows as the text of its path. `progressText` says that the title
  of the tool window names the progress. The shim answers `homeDir` of Tauri with `homeDir`, so the page shows `~`.
  The path of a root has no trailing separator (`path_of_uri`): the IDE ends the URI of a directory with `/`, and the
  path keys the session of the repository, as the desktop app spells it. The page passes the title bar of its host
  context (`hostContext["x-air-app"].titleBar`). When it is `{kind: "overlay", height, insetStart}`, the answer is
  `{kind: "overlay", doubleClick: "host", height, …}`: the IDE merges the row of the page into the title bar of the
  window. The app file asks it for the Settings window only (`window: {titleBar: overlay}`). A tool window, an editor
  tab and a dialog draw their own title and stay `native`. One Rust type owns the shape of the answer for the desktop
  app and for `branch-deck ide` (`domain_types::title_bar`).
- **The desktop of the page**: an event the page emits for the other windows is `bd_invoke` of
  `plugin:event|emit {event, payload, target}`, which the bridge tells the views (`x-air-app/event`, with the instance of the
  window `target` names). The page sets the badge, the progress and its notifications only through the bridge, by `bd_invoke`
  of the plugin calls of Tauri (`plugin:window|set_badge_count`, `plugin:window|set_progress_bar`,
  `plugin:notification|notify` → `setBadge`,
  `setProgress` of `main`, `notify`). In the IDE the value of the progress bar has the `text` of what runs (Safe
  Push, Dry Run, Update, Fetch; `setDockProgress`), which the Tauri call of the desktop app has not: a normal one is
  `{fraction, text}`, an indeterminate one `{text}` without `fraction`, a progress without a percent, and
  `fraction: null` the clear. An IDE before that form reads a progress without a fraction as the clear, so a robot
  without an estimate shows no progress there, as before. Show in Branch Deck asks `openView {view: "main"}` and
  tells the instance the IDE answers `reveal-branch` (`Server::show_view`). the bridge tells an event at once: the IDE holds
  an event for a view until its page sent `ui/notifications/initialized`, and the page sends it only once the first
  render of its page ran its effects (`markPageStarted`), after the listens they asked for, so a page that the IDE
  builds for the open gets its event too. `plugin:window|set_focus` of the main view (the main window comes to the
  front: a reveal that Activity or a review asks, the palette) is `openView {view: "main"}`, so the IDE shows the tool
  window. The actions of the app file are tools only for the app, which `tools/list`
  names: Sync Virtual Branches is `sync`, Branch Deck Command Palette is `open_command_palette`, which sends the main
  view the event `open_command_palette` as the menu of the desktop app does, and Branch Deck Settings opens the view
  `settings` in the IDE alone. `plugin:window|close` of a page is `x-air-app/closeView` of its instance. A change of
  the Git roots of the project is the event `roots-changed` to the main view.
- **The notifications** (`notices.rs`): the failure of a robot, a news that a patch of a mirror brings, is
  `x-air-app/notify` from the bridge itself while the main view is not shown (`viewHidden` after its `viewShown`) and "Safe
  Push failures" of Settings is on, worded in Rust ("Safe Push of auth failed" / "auth → master", or "… needs review"),
  with the action Show in Branch Deck: `run: {tool: "reveal_branch", arguments: {repositoryPath, branchName}}`, the
  branch of the robot or the root of its whole stack. The IDE runs it with the origin `action`; the bridge asks `openView` of
  `main` (the IDE shows the tool window and answers its instance) and tells that instance `reveal-branch`, which the
  page reveals as Go to of the palette does (`useRevealBranchEvent`). The page's own notification of a news
  (`announce` while its frame has no focus) carries `extra: {repositoryPath, news}`: the bridge leaves it out when it told
  that news, and else gives it the kind and the action of the news, so a failure is one notification of the IDE and
  it opens its branch. The bridge claims each news it tells (`x-branch-deck/claimNews`, the news by what it tells: the
  robot that failed, whose id outlives a session), and only the first claim of the backend tells it, so a second IDE on
  the repository, or the desktop app, tells it not again; the page claims its own before it notifies (`claim_news`).
  Another notification of the page (a review request, a merge) stays as the page words it.
- **The repositories of the main view** (`projects.rs`): the views see the Git roots of the project as their recent
  projects (`recentProjects`), the root the main view shows first, each with what the recent projects of the settings
  keep of it: in the snapshot of `bd_bootstrap`, in each `settings_changed` and in the answers that carry changes
  (`set_setting`, `get_settings_changes`, `sub_window_loaded`). So the page, unchanged, selects that root, its
  selector lists the roots, and no rule of it is in TS. A write of `recentProjects` by the page is a pick: the bridge shows
  its first root, remembers it by the set of the roots in `ideRootPicks` of `repository-state.json`
  (`app_settings::ide_roots`), which the next start of the project shows, and writes what the page changed of each root
  into the recent projects in their place; their order, which selects the repository of the desktop app, stays. A
  change of the roots after a page took the settings writes `recentProjects` as it is, so the views get the roots in a
  change newer than every one they have.
- **The e2e server** serves the same connection on a WebSocket (`GET /repositories/{id}/mcp`, `mcp_socket.rs`), in the
  context of the test repository with the events and the desktop of the connection, for the fake host of the page in
  Air; `mcp_corpus_test.rs` runs `branch-deck-app.ndjson` on it.
- **The check of the copy** (`src/platform/air/contract.test.ts`): each line of the corpus against
  `x-air-app.schema.json`, each result and action that the line schema takes as any value against the def of its
  method (an apps host channel has its own defs), the answer of each in-host call against the def of its step, and each
  app file (the example and those the corpus writes) against `air-app.schema.json`, by Ajv, which
  validates the draft 2020-12 of both schemas, and `yaml`. A token `${name}` of a line is valid in each place of a
  value (`acceptingTokens`), as in the check of idea-1; both are dev dependencies of the page, so the check runs with
  `pnpm test:unit` and needs no crate.
- Settings in two processes: a write under an inter-process lock merges only the changed keys, and a watch tells the
  other process ([Distributed Settings](distributed-settings.md)).
- The page: `src/air-main.ts` sends `ui/initialize` with `x-air-app`, applies the theme of the host context, awaits
  `bd_bootstrap {view}` (the globals of the init script of a window: `__TAURI_STORE__`, `__BD_MODEL__`,
  `__INIT_DATA__`, `__SUB_WINDOW_OPEN__`, `__BD_TITLE_BAR__`, and `__BD_HOME_DIR__` for `homeDir`), installs the shim and runs `src/main.tsx` on the page of
  its view (`main` is `/`). `vite build --mode air` writes `dist-air/`, which `branch-deck ide` embeds and serves as
  `ui://branch-deck/<path>`, `index.html` for every view; the chunks and the highlight worker stay files of their own
  (no blob worker: the CSP of SEP-1865 refuses it). Each build goes into a directory of its own,
  `target/dist-air.builds/<time>-<pid>/`, and `dist-air` becomes a link to it once it is finished, by one rename of a
  new link (on Windows a junction, removed first; `scripts/air-dist.mjs`, called by the plugin `airBuild` of
  vite.config.ts); the last two builds before it stay, an older one is moved aside by one rename
  (`removed-<name>`) before its files are removed. The build script of `ide-host` resolves the link once and copies
  that build into `OUT_DIR`, whose copies rustc reads (`crates/ide-host/build/air_build.rs`), then checks that the build
  is still at its path, else copies the build the link names then: a cargo build beside a build of the page (the
  global setup of the e2e tests beside nextest or clippy) never reads half a build ("couldn't read
  dist-air/assets/…"), nor one a prune emptied while it read it. Each publish touches `crates/ide-host/air-build.stamp`, on which the build script reruns,
  so a build that came after a cargo build found none is copied by the next one. The link of a publish that stopped
  between its two steps (`target/dist-air.builds/link-<pid>-<time>`) counts as a publish for a minute, which the build
  script waits for, then as none; the next publish removes it, and a copy that fails names `pnpm build:air`.
  - `src/platform/tauri-page.ts`: the internals of Tauri without the shell (`__TAURI_INTERNALS__`, the listeners of the
    event plugin, the table of the channels of `crates/app-api/commands.json`), installed by the page of the IDE and by
    the page mock of the E2E tests alike.
  - `src/platform/air/shim.ts`: `invoke` → `tools/call bd_invoke {command, args}` with the arguments as the page sent
    them; the `Channel` the table names gets the `x-air-app/callEvent` of its call (`callId` is the id of the
    `tools/call`); `structuredContent.value`, `bytes` (base64) or `error`. A failure of the frame link is the `ApiError`
    that `branch-deck ide` put in the data of the error, which Air passes on (a subscription the bridge refused: `no_branch_prefix` is
    the welcome card, with the prefix git suggests), else `internal` with the reason of the link. `listen` hears `x-air-app/event`; `emit` and
    `emit_to` are `bd_invoke` of `plugin:event|emit {event, payload, target}`, which `branch-deck ide` tells the views of the
    app. The plugins: `ui/open-link` for a link, the host tool `air_copy`, the log as `notifications/message`; the
    badge, the progress and the notification (the browser's `Notification` too) are `bd_invoke` of their plugin calls,
    and the close of a window `bd_invoke` of `plugin:window|close`; the size, the zoom and the theme are the place's,
    and do nothing.
  - `src/platform/air/title-bar.ts`: the row of a window whose title bar is `overlay` lies beside the traffic lights of
    the IDE. The page has no drag script of Tauri. A left press on the empty parts of the row (`isOnDragRegion`) sends
    `x-air-app/windowDrag {clickCount}` at its mouse down, with the count of its clicks (`event.detail`). The IDE takes
    it only for the press that runs now in its title bar, with the same count. The IDE moves the window, or does the
    double click of the system for the count 2, so the page installs no double click of its own
    (`doubleClick: "host"`). The shim maps `plugin:window|start_dragging` and `internal_toggle_maximize` to the same
    notification. A place whose title bar is `native` sends none. `is_fullscreen` is true when the IDE names the inset
    0. A change of the title bar comes as `host-context-changed` with the whole `x-air-app`, and the shim then tells
    the page `tauri://resize`, so the row reads the full screen again and drops `pl-22`. The row takes the height that
    the IDE gives it.
  - `src/platform/air/view-mirror.ts`: `subscribe_view` is `x-air-app/subscribe {params: {repositoryPath}}`. The state
    of the mirror is the `RepositoryView` of the session, one part per field, with the part `version` (the page compares
    the versions that commands answer, `SyncAnswer.version`, `Outcome.versionAfter`, with that of its view). Each
    `x-air-app/action` of `x-air-app/viewChanged` becomes the `ViewPatch` from the version the page holds: a keyed part
    (`branches`, `stacks`, `pushes`, … as `TableChanges` removes them) by `set` and `remove` (a `set` of `branches` holds
    the whole `BranchView`), another part whole by `part`, and the sections, the Patronus view and the facts by the
    entries that differ from the state before. A resync replaces the state and sends a patch from no base, so the page
    asks `get_snapshot`, which the shim answers from the state of the mirror. The end of a mirror
    (`x-air-app/subscriptionEnded`, whatever its reason: `sessionClosed`, `serverExited`, `closed` or one the page does
    not know) sends the same patch, and the snapshot of its repository is then none until the page subscribes to it
    again, whatever session `branch-deck ide` holds: the page subscribes again, as when its session went away in the desktop
    app, and the frame opens the view anew. A snapshot of the bridge would leave the page a subscription that nothing changes.
    A change to a version of another epoch (the mirror moved to the session of another prefix, or to a session opened
    anew) is no patch of the view the page holds either: the page asks for the snapshot, and takes it as the view of
    another session, as the desktop page does, telling the news of a session opened anew in place past the last one it
    told of their numbering (`newsLine`).
  - **One view for each frame**: Air holds one view for each page connection, so for each frame. A `viewOpen` while
    another runs gets `-32011 viewOpen` at once, one with the params of the view the connection holds answers that
    subscription (`held`, without a state), and one of another view waits up to 1 s for the end of the view held and
    then gets the same refusal. The page subscribes again before it leaves (`openSession` of another repository before the
    first answer, `resubscribeSession` after `prefix_changed`, which holds the old subscription until the new one
    answers), so the shim keeps the one view of the frame (`FrameView`) and the subscriptions of the page share it: one
    of the repository the frame holds joins it and asks `branch-deck ide` with `bd_invoke` of `subscribe_view`, which moves the
    mirror before it answers, and its answer is the state of the mirror, or nothing when the page holds it at that
    version (`have`). One that joined a view whose `x-air-app/subscribe` the bridge refused (`no_branch_prefix`) subscribes
    the frame anew: that refusal answered a subscription asked before it, under the config as it was then (a prefix
    saved meanwhile), and in the desktop app every subscription gets an answer asked after it; a link that broke fails
    every subscription that joined. One of another
    repository sends its `x-air-app/subscribe` once the view before it answered and was unsubscribed or ended. The last subscription that leaves the view unsubscribes the frame. So the frame never
    subscribes to the view it holds, and no answer is `held`.
  - **The look**: a view of the IDE always shows the IDE look (`setLookHost("ide")` before the main of the page,
    `shownLook`), whatever Settings → Appearance → Look says; the desktop app shows the classic look by default
    ([UI Theme → Looks](ui-theme.md#looks)). The kit stays mounted in both looks: the classic look sets its control
    tokens and resets its look-only rules (`:root:not([data-look="ide"])`, `scopeScrollbarsToIdeLook`).
  - `src/platform/air/theme.ts` and `src/lib/html-kit.ts`: both the desktop app and the IDE page mount the vendored Air
    `html-kit.js` stylesheets (`src/platform/air/vendor/html-kit.js` and `ide-style-variables.js`) inside
    `@layer air-kit` between Tailwind's `base` and `components`/`utilities` layers, toggling `media` (`all` vs
    `not all`) on Light/Dark switches without reparsing CSS. Each standard host variable (`styles.variables`) is written
    to `--air-host-<name>` and (except `--font-sans` and `--font-mono`, owned by the page's bundled faces) directly to
    `:root` alongside any `com.jetbrains.air/variables` so `html-kit.js` reads live IDE control, selection, and divider
    tokens directly. The page's semantic tokens (`--background`, `--card`, `--border`, …) read `--air-host-*` while the
    page shows the theme of the IDE: the canvas the first background of the host (the background of the place, so the
    page is one surface with its tool window), the flat panes, the popups and the fields the second, lighter than the
    first in both themes. The separator `--border` is the separator of the IDE (`--color-border-tertiary`), the field
    `--input` the border of a control, `--radius` the `lg` radius. A token whose meaning the IDE lacks stays the page's:
    `--info` is the violet of merged, landed and integrated, where the info of the IDE is the color of a link, and
    `--primary` is the page's, since the button color of the IDE as text is too dark on a dark background. Both
    `styles.variables` and `com.jetbrains.air/variables` are full sets: a variable that a later set lacks, or that has
    the empty value, leaves the root, and its token reverts to the page or kit fallback; a change without `styles` keeps
    them. So the field `styles` of the app file selects the tokens: `all` every variable, `neutral` no status tone
    (`--color-{background,text,border,ring}-{info,danger,success,warning}`), so `--success`, `--warning` and
    `--destructive` are the page's, `none` no variable. The query of the system's dark appearance answers the theme of
    the IDE, so the setting System follows it, and `host-context-changed` switches it without a reload. The fake IDE of
    the E2E sends the output of `ideStyleVariables` of Air (`tests/e2e/air-host/theme-*.json`) and filters it by
    `styles` as Air does (`themeFor`).
  - **Temporary `html-kit.js` vendoring**: `scripts/sync-html-kit.mjs` (`pnpm sync:html-kit`, `--check` to verify drift)
    copies `html-kit.js` and `ide-style-variables.js` byte for byte from `ultimate`
    (`plugins/air/native/air-apps/host-page/`) into `src/platform/air/vendor/`. This copy step is temporary: `html-kit.js`
    will soon be extracted from `ultimate` into its own standalone package to make consuming and updating it easier.
- The install: the row IntelliJ IDEA of Settings → Tools, after `brd` (`install_ide_app`, `remove_ide_app`, the status
  in `agent_cli_status`), runs `bd_cli::install::install_ide_app` (`crates/bd-cli/src/install.rs`): it writes
  `~/.air/apps/branch-deck.yaml` and the icons of the tool window in `~/.air/apps/icons/`, each file whole through a
  rename, since the IDE reads the file at each change. The file is the example of the contract with the binary of the
  app (`ide_app_binary`, never a translocated one): the app binary with `ide` on every platform (`branch-deck.exe ide`
  on Windows too: the GUI-subsystem binary serves its stdio behind the pipes of the IDE, measured with no console
  window), `brd` with `mcp` only where no app binary is beside it, and `styles: neutral`. The example of the contract
  (`examples/branch-deck.yaml`, idea-1 cbbc99a271ce7 byte for byte, the rest of the copy b8428b3a9f321) starts
  `branch-deck ide` on macOS and Windows; the test compares the file with it but the command. The user may set `styles` to `all` or `none` in the file: an install
  keeps that value (`IdeAppStyles`), as the file is the only setting of it. Remove deletes the file and the two icons.
  The status reads the file and compares it with what an install writes now with its value of `styles`, so a file
  another Branch Deck wrote (an app moved or a second copy, or an earlier build that named `cli mcp`) says so and
  Install writes it for this one; nothing writes the file but Install. `branch-deck ide` serves the Air build of the page built into it: each build of the app runs `pnpm build:air`
  before cargo (`beforeBuildCommand` of `src-tauri/tauri*.conf.json`). `branch-deck ide` installs nothing: its
  `agent_cli_status` answers `installable: false`, so the page in the IDE shows neither `brd` nor IntelliJ IDEA on
  Tools and no install of the Agent CLI on Agents or in the hint of the agents.

## Alternatives Considered

The transport is Air's decision. The native page of `air-ide` binds no port and takes no ticket, and its link is a
link of the web view, so no page reaches `air-ide` over the network: the change `ijai-6884-native-app-page` of idea-1
states why.

- **Branch Deck serves its own WebSocket or HTTP**: the consent, the link of a page and the origin checks would be
  Branch Deck's, different for every app.
  - Why not: the trust rules belong to the host.
- **A JVM plugin of Branch Deck**: a build per IDE version and a forked page.
  - Why not: the page and the rules would fork.
- **Events as state**: a resync would drop a toast or a step of a push.
  - Why not: events must arrive exactly once.

## Non-goals

- Remote development: in a split IDE the web view runs in the client and `air-ide` on the backend, so the page and
  `air-ide` run on two machines; Air serves no app there.
- A project that is not on this machine.

## Performance Considerations

- **Constraint**: a big diff opens without a message over 16 MiB, and a common diff never goes stale or resyncs.
- **Solution**: the diff streams as call events (one file per event), the page loads its chunks and its worker as
  separate resources, and a page that falls behind 8 MiB of state gets one snapshot instead of a backlog.
- **Measurement**: no benchmark measures the chain web view → native link → `air-ide` → stdio yet; the spec names it
  as an open risk.

## References

- Spec: [Branch Deck in the IDE](../../openspec/specs/repository/ide-embedding/spec.md)
- The contract of Air (idea-1): `plugins/air/native/air-apps/protocol/`, the OpenSpec capability `air-apps-host`, the
  decision record `plugins/air/docs/decisions/2026-11-11-the-ide-hosts-an-app-of-the-user-over-x-air-app.md`
- The copy: `docs/design/ide-embedding/protocol/` (its `README.md` has the rules of a runner)
- The one backend the bridge is a client of: [Backend Protocol](backend-protocol.md) (Draft)
- Related docs: [Distributed Settings](distributed-settings.md), [Rendering Performance](rendering-performance.md),
  [E2E Testing](e2e-testing.md)
