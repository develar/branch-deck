# The contract of air-apps

The OpenSpec capability `air-apps-host` (`plugins/air/openspec`) states the rules, and the decision
`plugins/air/openspec/changes/archive/2026-11-15-air-apps-contract/design.md` states why.
These files pin the wire.

| File | What it pins |
|---|---|
| `air-app.schema.json` | The app file `~/.air/apps/<id>.yaml`, format 1, with the defaults that the registry fills in |
| `examples/branch-deck.yaml` | The app file that the installer of Branch Deck writes |
| `genui-apps.schema.json` | The project registry `.air/genui-apps.json` of the apps of a session, with the files that `covers` adds to the fingerprint of an entry |
| `shown-text.ranges` | The code points that a text of a consent banner shows as `\u{<hex>}`: the categories Cc, Cf, Cn, Co, Cs, Zl, Zp and Zs, by Unicode 16.0 as the JDK 25 gives them. `air-apps` embeds the file, and a test of the IDE compares it with the JDK |
| `x-air-app.schema.json` | One line of the corpus. The defs `AppMessage`, `PageMessage`, `FrameMessage` and `IdeMessage` are the messages of the four links |
| `corpus/*.ndjson` | The golden frames, one JSON object per line |

## The links

| `link` | Ends (`from`) | Wire |
|---|---|---|
| `app` | `air-ide`, `app` | The stdio of the app process: MCP JSON-RPC 2.0, one object per line |
| `page` | `page`, `air-ide` | The native link of a host page in a web view of `air-ide`: one JSON-RPC 2.0 object per message, in the shape of AHP |
| `frame` | `frame`, `host` | postMessage between the frame of a view and the host page: MCP Apps of SEP-1865 with `x-air-app` |
| `ide` | `ide`, `air-ide` | The connection of `air-ide`: the frames of air-apps in the vocabulary `x-air-ide`, such as the apps channel, the apps host channel and the root commands `appsHostOpen`, `appsAttachmentOpen` and `appsWake`, and the root notification `appsWakeEnd` |

## A line

- `{"comment": "..."}` explains the lines after it. The first comment of a file names its setup.
- `{"link", "from", "message"}` is one message. `conn` names the connection when its link has more than one open: a
  page link of the link `page` by the order of its open, a connection of the link `ide` by the order of its
  `initialize`, from 1. Without `conn`, the line is on the connection of its link that opened last.
- `{"link", "from", "raw"}` is a line or a message of the page link that is no JSON message. `${16MiB+1}` stands for a
  text of that size.
- `{"step": "<kind>", ...}` is an event of the world: `file`, `fileRemoved`, `appStart`, `appExit`, `pageOpen`,
  `pageClose`, `pageLoad`, `pageShow`, `pageTheme`, `pageTitleBar`, `pageTicket`, `windowDrag`, `clock`, `appCall`,
  `appsList`, `appCancel`, `appAnswer` and `hostData`. The first comment of a file defines the steps that it uses.
  - `pageOpen {apps, instance, ide?, refused?}`: the IDE connection `ide`, or the last one, opens the native page of the
    instance, and the web view opens its page link. With `refused`, `air-ide` refuses the open with that reason, and no
    link opens.
  - `pageClose {closeCode}`: the end of the page link. `air-ide` ends it with 1008 or 1009, and the page closes it with
    1000.
  - `appCall {id, apps, params, ide?}` and `appsList {id, apps, params, ide?}`: the in-host caller of `air-ide` calls a
    tool of an app or lists the apps through `Apps::call` or `Apps::list`, as the IDE connection `ide`, or the last one.
    No frame of the link `ide` carries the call.
  - `appCancel {apps, callId, ide?}`: the in-host caller cancels its call `callId` through `Apps::cancel_call`.
  - `appAnswer {id, result | error}`: the answer of the in-host call `id`.
  - `hostData {data}`: the live data `/air` of the IDE changes to `data`, as the feed of the live data of `air-genui`
    gives it to each apps channel with an app of `data: [sessions]`.

  The other page steps are steps of the host page, which a runner of `air-ide` skips:
  - `pageLoad {url, location}`: the IDE loads the host document with the ticket in the fragment.
  - `pageShow {frame, theme}`: the IDE calls `window.airAppHost.show({frame, theme})` in the main frame of the loaded
    page, which mounts the frame of the view once. `theme` is the theme of the IDE, `{dark, values}`.
  - `pageTheme {theme}`: the IDE calls `window.airAppHost.setTheme(theme)` after a change of its theme.
  - `pageTitleBar {titleBar}`: the IDE calls `window.airAppHost.setTitleBar(titleBar)` after a change of the title bar.
  - `pageTicket {ticket}`: `air-ide` calls `window.airAppHost.connect(ticket)` after the end of the page link. The
    ticket of a native page is the fixed word `native`.
  - `windowDrag {clickCount}`: the host page asks its web view to move the window.
- `{"state": {"link", "channel", "state"}}` is the mirror of a channel after the lines before it, by the table rule.
- The line schema takes a result and the action of an echo as any value. A check of the corpus validates them by the def
  of their method: the answer of `initialize` by `PageInitializeResult` or `AppInitializeResult`, an action of the apps
  channel by `AppsAction` or `AppsIntent`, and a snapshot of it by `AppsState`. An action of the apps host channel goes
  by `AppsHostAction` or `AppsHostIntent`, and its snapshot by `AppsHostState`. It validates the result of `appAnswer`
  by the step of its call: `AppToolCallResult` for `appCall`, and `AppsListResult` for `appsList`.

## A runner

- A runner plays one or more ends. It sends each line of the other ends, checks each line of its own ends in order,
  and makes each step happen or expects it. It skips the lines of a link that its ends do not touch.
- The order of the lines holds within one link. Across links, a line comes after each line before it that caused it.
- `${any}` matches any value. `${<name>}` binds a value at its first place and matches it after. `${home}`, `${dir}`
  and `${project}` are given by the runner. Only the end under test writes `${any}`.
- The files with the fixture app (`registry`, `consent-and-start`, `page-connection`, `view-mirror`, `calls`,
  `requests-to-ide`, `failures`) test `air-ide`: a runner plays the IDE, the host page and a scripted app.
- `apps-wake.ndjson` tests the long poll `appsWake` of `air-ide`: a runner plays the IDE, which wakes the apps of its
  projects, and the files that the watches of the host see.
- `apps-host.ndjson` tests the apps host channel of `air-ide`: a runner plays the IDE, which attaches projects, and the
  watch of the app files. No process starts.
- `session-apps.ndjson` tests the apps channel that the session apps of `air-ide` read: a runner plays the IDE and the
  scripted app of a project entry. Its `appsHostOpen` has `userApps: false` and a fixed base environment with no
  placeholder, so a writer of the IDE can compare its frame with the line.
- `frame-bridge.ndjson` tests the host page: a runner loads the host document of a native page, plays the frame,
  `air-ide` on the page link and the calls of the IDE into the page.
- An app pins its own side of the app link in a corpus file of its repository, such as
  `docs/design/ide-embedding/protocol/corpus/branch-deck-app.ndjson` of Branch Deck. Its lines of `from: app` may hold
  `${any}`, and a runner of `air-ide` does not run it.
