import type { PageCommand } from "@/platform/tauri-page"
import { channelArgument, commandChannels, hostRejection, installTauriInternals, PageEvents } from "@/platform/tauri-page"
/* eslint-disable */
import commands from "../../../crates/app-api/commands.json" with { type: "json" }

export type { PageCommand }

/** The commands of app-api, the argument of `tauriMockScript` (bundled with it by `tauriMockInitScript`) */
export const PAGE_COMMANDS = commands as PageCommand[]

/**
 * Tauri mock script to be injected into the browser context, with the commands of app-api (`PAGE_COMMANDS`): it proxies
 * every Tauri command to the test server. It runs as the bundle of `tauri-mock-script.ts` (`tauriMockInitScript`), with
 * the internals the page of the IDE installs too (`@/platform/tauri-page`)
 */
export const tauriMockScript = (pageCommands: PageCommand[]) => {
  // Debug logging function - only logs when debug flag is set via window property
  function debug(...args: any[]) {
    // In browser context, check for a window property instead of process.env
    if ((window as any).__DEBUG_E2E__) {
      console.log(...args)
    }
  }

  debug("[Test Mock] Initializing Tauri mocks...")

  // no app on a blank page: the window of an app that quits (`reloadWarm`) leaves for `about:blank` first
  if (window.location.href === "about:blank") {
    return
  }

  // the mock server serves the page, on the port of this run (E2E_PORT)
  const serverUrl = window.location.origin

  // Get test repository ID from URL - required for test isolation
  const urlParams = new URLSearchParams(window.location.search)
  const repoId = urlParams.get("repoId")

  if (!repoId) {
    throw new Error("[Test Mock] Repository ID is required for test isolation. Pass ?repoId=xxx in URL")
  }

  // the label of the window: `main`, or that of a linked sub-window (`openLinkedSubWindow` sets `__e2eWindowLabel`)
  const windowLabel: string = (window as any).__e2eWindowLabel ?? "main"
  // the main window's open, its build, as its init script names it (`open_script`): its page settles it on its first
  // rows (`markWindowContentReady`); a sub-window's page gets its open from the test (`openLinkedSubWindow`)
  if (windowLabel === "main") {
    ;(window as any).__SUB_WINDOW_OPEN__ ??= { id: 1, openedAt: Date.now() }
  }

  /**
   * A change of the settings this page heard (`settings_changed`), as the writer of the app holds it: a reload starts
   * from it at the version it heard last, as a window of the app starts from the writer's copy (`common-setup.ts` reads
   * both; null is a deleted key),
   * and so does a sub-window this page opens (`__TAURI_STORE__` and `__TAURI_STORE_VERSION__`, the copy of this page)
   */
  const storeVersions = new Map<string, number>()
  function rememberStoreChange(change: { version: number; key: string; value: unknown }) {
    if ((storeVersions.get(change.key) ?? -1) >= change.version) {
      return
    }
    storeVersions.set(change.key, change.version)
    const written = JSON.parse(sessionStorage.getItem("bd-e2e-store-writes") ?? "{}")
    written[change.key] = change.value ?? null
    sessionStorage.setItem("bd-e2e-store-writes", JSON.stringify(written))
    const copy = ((window as any).__TAURI_STORE__ ??= {})
    if (change.value === null) {
      delete copy[change.key]
    } else {
      copy[change.key] = change.value
    }
    const version = Math.max((window as any).__TAURI_STORE_VERSION__ ?? 0, change.version)
    ;(window as any).__TAURI_STORE_VERSION__ = version
    sessionStorage.setItem("bd-e2e-store-version", String(version))
  }

  /**
   * A request to the mock server on behalf of this page's repository: the server holds the repository while the request
   * runs, so the test's cleanup deletes it only after the commands still running for it
   */
  function serverFetch(path: string, init: RequestInit = {}): Promise<Response> {
    return fetch(`${serverUrl}${path}`, { ...init, headers: { ...(init.headers as Record<string, string> | undefined), "X-Repository-Id": repoId! } })
  }

  /**
   * The IPC of the page's backend commands, for the perf tests (`tests/perf/branch-table.perf.ts`): the commands that
   * reached the mock server or a test's route of `/invoke/<cmd>` (`routeCommand` answers count too), counted as the
   * page asks, before the mock waits for the stream of its events (`eventsSubscribed`); the plugin commands the page answers itself (store, event, window, log) are not. `requestBytes` and
   * `responseBytes` are the UTF-8 bytes of the parameters and of the answers, `channelMessages` and `channelBytes` the
   * messages of a command's channel (the SSE events of `get_file_diffs`, `get_file_merges`, the patches of
   * `subscribe_view`, counted under its name for as long as its channel stays open); `pending`
   * the commands whose answer has not been read yet. `reset()` zeroes the counts, not `pending`
   */
  const encoder = new TextEncoder()
  const decoder = new TextDecoder()
  const ipcStats = {
    invokes: {} as Record<string, number>,
    requestBytes: 0,
    responseBytes: 0,
    channelMessages: {} as Record<string, number>,
    channelBytes: 0,
    pending: 0,
    reset() {
      ipcStats.invokes = {}
      ipcStats.requestBytes = 0
      ipcStats.responseBytes = 0
      ipcStats.channelMessages = {}
      ipcStats.channelBytes = 0
    },
  }
  ;(window as any).__ipcStats = ipcStats

  /**
   * A backend command to the mock server, counted in `__ipcStats` as the page asks: pending until `read` has its answer.
   * It goes once the page hears the events of what its commands do, as a window of the app does once it listens; under
   * load that stream opens after the first render, and a count at the fetch missed what the page asked before its rows
   */
  async function invokeServer<T>(cmd: string, path: string, init: RequestInit, read: (response: Response) => Promise<T>): Promise<T> {
    // a recorder of the counts at a moment of the page sees them before this command (`recordIpcAtFirstRows`)
    ;(window as any).__e2eBeforeInvoke?.()
    ipcStats.invokes[cmd] = (ipcStats.invokes[cmd] ?? 0) + 1
    ipcStats.requestBytes += typeof init.body === "string" ? encoder.encode(init.body).byteLength : 0
    ipcStats.pending++
    try {
      await eventsSubscribed
      return await read(await serverFetch(path, init))
    } finally {
      ipcStats.pending--
    }
  }

  /** The body of a command's answer, its bytes counted in `__ipcStats` */
  async function readAnswer(response: Response): Promise<ArrayBuffer> {
    const body = await response.arrayBuffer()
    ipcStats.responseBytes += body.byteLength
    return body
  }

  /** A message of a command's channel, counted in `__ipcStats` */
  function countChannelMessage(cmd: string, data: string) {
    ipcStats.channelMessages[cmd] = (ipcStats.channelMessages[cmd] ?? 0) + 1
    ipcStats.channelBytes += encoder.encode(data).byteLength
  }

  // === Helper Functions ===

  /**
   * Parse SSE (Server-Sent Events) stream: the messages of the channel of `cmd`, counted in `__ipcStats`, or of the
   * event stream of the page (`cmd` null), which is no command's
   */
  async function parseSSEStream(cmd: string | null, reader: ReadableStreamDefaultReader<Uint8Array>, onMessage: (event: any) => void) {
    const decoder = new TextDecoder()
    let buffer = ""

    while (true) {
      const { done, value } = await reader.read()

      if (done) {
        debug("[SSE] Stream ended")
        break
      }

      buffer += decoder.decode(value, { stream: true })

      // Parse SSE events from buffer
      const lines = buffer.split("\n")
      buffer = lines.pop() || "" // Keep incomplete line in buffer

      for (const line of lines) {
        debug("[SSE] Raw line:", JSON.stringify(line))
        if (line.startsWith("data: ")) {
          const data = line.slice(6).trim()
          if (data) {
            if (cmd !== null) {
              countChannelMessage(cmd, data)
            }
            const event = JSON.parse(data)
            debug("[SSE] Received event:", JSON.stringify(event))
            onMessage(event)
          }
        }
      }
    }
  }

  /** The channel of each command that has one, by its name: the argument of the page that gets its events, and `open` */
  const channelsOfCommands = commandChannels(pageCommands)

  // the keys of the channels of a page: the pages of tests that run at once never share one, so each page counts from a
  // random start
  let nextProgressChannel = Math.floor(Math.random() * 2 ** 29)

  /**
   * Keeps the `Channel` a command got (the argument its entry names: the `patches` of `subscribe_view`, the `events` of
   * `execute` and of the diffs), so the server's messages and a test reach its `onmessage`; null without one
   */
  function registerProgressChannel(channel: any): number | null {
    if (channel === null) {
      return null
    }
    const channels = ((window as any).__progressChannels ??= {})
    const id = nextProgressChannel++
    channels[id] = channel
    return id
  }

  /**
   * Proxy command to test server
   */
  async function proxyToTestServer(cmd: string, payload: any): Promise<any> {
    debug(`[Test Mock] Proxying command to test server: ${cmd}`)
    // Unwrap params if present - the frontend wraps parameters in { params: actualParams }
    // but the test server expects the parameters directly
    const actualPayload = payload?.params || payload
    // the channel of the command (`commandChannels`) stays in the page: the server sends its messages as SSE events
    // before the answer (`invoke.rs`), a test route by its key (`window.__progressChannels`, `sendProgress` of
    // wait-helpers.ts)
    const transport = channelsOfCommands.get(cmd)
    const channel = transport === undefined ? null : channelArgument(payload, transport.channel)
    const channelId = registerProgressChannel(channel)

    // the window of the page, as the app names the calling window by its webview: the subscriptions and the review
    // fetches of a window are its own (`Call` of app-api)
    const init = {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        "X-Window-Label": windowLabel,
        // the clock of the page, which the test installs and moves: a time the server records for the page to show (the
        // time of a sync) is on it (`TestRepository::page_now_ms`)
        "X-Page-Now": String(Date.now()),
        ...(channelId === null ? {} : { "X-Progress-Channel": String(channelId), Accept: "text/event-stream, application/json" }),
      },
      body: JSON.stringify(actualPayload),
    }
    const { contentType, body } = await invokeServer(cmd, `/invoke/${cmd}`, init, async response => {
      await checkServerResponse(cmd, response)
      if (response.headers.get("content-type")?.includes("text/event-stream")) {
        return { contentType: "application/json", body: await readChannelAnswer(cmd, response, channel, transport?.open === true) }
      }
      return { contentType: response.headers.get("content-type"), body: await readAnswer(response) }
    })

    // the first view of a session is the answer of its subscription: base-test times it from the request
    if (cmd === "subscribe_view") {
      console.info("[e2e-session-view]")
    }
    // raw bytes, as the app answers `get_blob_syntax` (`tauri::ipc::Response`): an ArrayBuffer
    if (contentType?.includes("application/octet-stream")) {
      return body
    }
    const text = decoder.decode(body)
    const data = contentType?.includes("application/json") ? JSON.parse(text) : text

    // a Result of the server ({ status: "ok", data } or { status: "error", error }); a value with a status of its own
    // (a Patronus robot) is not one
    const isResult = data && typeof data === "object" && ((data.status === "ok" && "data" in data) || (data.status === "error" && "error" in data))
    if (!isResult) {
      return data
    }
    if (data.status === "error") {
      throw hostRejection(data.error)
    }
    return data.data
  }

  /**
   * A failure of the mock server, which no page code may swallow: the bindings answer the rejection of a command as its
   * `internal` error (`commandError` of src/lib/api-error.ts), which some callers drop on purpose (a best-effort read),
   * so the failure is told to the test as an error line of the log too (`[e2e-log-error]`, `expectErrorLog` of
   * tests/e2e/fixtures/base-test.ts), on which it fails whatever the page does with the answer
   */
  function mockServerFailure(message: string): Error {
    const mark = (window as any).__e2eLeaving === true ? "[e2e-log-error-leaving] " : "[e2e-log-error] "
    console.info(`${mark}${message}`)
    return new Error(message)
  }

  /**
   * A response that is no answer of the command fails as a bug of the mock: no route (405) is a command the mock server
   * does not implement, a 500 a command that panicked, a 410 a page that outlived its test repository
   */
  async function checkServerResponse(cmd: string, response: Response) {
    if (response.status === 405) {
      throw mockServerFailure(`Unimplemented Tauri command: ${cmd}`)
    }
    if (!response.ok) {
      throw mockServerFailure(`The mock server failed ${cmd}: ${response.status} ${(await response.text()) || response.statusText}`)
    }
  }

  /**
   * The answer of a command with a channel, as SSE events (`invoke.rs`): each `{ progress }` goes to the
   * channel's `onmessage`, `{ result }` is its answer, as the bytes of the JSON answer. The answer of a command whose
   * channel stays open (`keepsOpen`: the patches of a session come on the `patches` of `subscribe_view` until
   * `unsubscribe_view` or the deletion of the test repository) comes with its `{ result }`, and the stream is read on
   * for the channel; that of another command once its stream ended
   */
  async function readChannelAnswer(cmd: string, response: Response, channel: any, keepsOpen: boolean): Promise<ArrayBuffer> {
    const reader = response.body?.getReader()
    if (!reader) {
      throw new Error("No response body")
    }
    let result: unknown = undefined
    let answered: (result: unknown) => void = () => {}
    const answer = new Promise<unknown>(resolve => (answered = resolve))
    const read = parseSSEStream(cmd, reader, event => {
      if ("progress" in event) {
        channel.onmessage(event.progress)
      } else if ("result" in event) {
        result = event.result
        answered(result)
      } else if (event.panicked === true) {
        throw mockServerFailure(`The mock server failed ${cmd}: the command panicked`)
      }
    })
    if (keepsOpen) {
      // a page that goes away ends the read with its fetch
      read.catch(error => debug(`[SSE] The channel of ${cmd} ended:`, error))
      result = await Promise.race([answer, read.then(() => result)])
    } else {
      await read
    }
    if (result === undefined) {
      throw new Error(`The mock server answered ${cmd} without a result`)
    }
    return encoder.encode(JSON.stringify(result)).buffer as ArrayBuffer
  }

  // === Command Handlers ===

  /**
   * Handle event plugin commands
   */
  // listeners registered with `listen`; a test fires them with `window.__e2eEmitTauriEvent` (`emitTauriEvent` in
  // sync-helpers). An event the test names a window for (`tauri://destroyed` of a sub-window) reaches the listeners of
  // any target and those of that window (`target: { label }`); one without a window reaches every listener of its name,
  // as the events of the page's own window (`tauri://focus`, `tauri://resize`) do.
  const pageEvents = new PageEvents()
  ;(window as any).__e2eEmitTauriEvent = (event: string, payload: unknown, label: string | null = null) => {
    if (event === "settings_changed") {
      rememberStoreChange(payload as { version: number; key: string; value: unknown })
    }
    pageEvents.dispatch(event, payload, label)
  }

  /** An event this page heard or emitted, which a test reads (`getEmittedEvents`) */
  function recordEvent(event: string, payload: unknown) {
    ;((window as any).__e2eEmittedEvents ??= []).push({ event, payload })
  }

  /**
   * The events of the backend to this page, as the app sends them to its window: the test server's stream of the page
   * (`GET /repositories/{id}/events?window=<label>`, `TestEvents` of `crates/test-server/src/host.rs`), opened before
   * the page's first command (`eventsSubscribed`), so the events of what its commands do reach it. Each goes to the
   * listeners of its name, for its window when it names one (`__e2eEmitTauriEvent`): the events of the app
   * (`settings_changed`, `activity-changed`, `auth-changed`, `repository_config_changed`, no `source`), recorded in
   * `__e2eEmittedEvents`, and those another page or this one emitted (`source`), which their page recorded. Not through
   * `serverFetch`: the stream lasts as long as the page, which the deletion of the repository must not wait for; it ends
   * with the repository
   */
  const eventsSubscribed = new Promise<void>(subscribed => void listenToBackend(subscribed))
  async function listenToBackend(subscribed: () => void) {
    try {
      const response = await fetch(`${serverUrl}/repositories/${repoId}/events?window=${encodeURIComponent(windowLabel)}`, { headers: { Accept: "text/event-stream" } })
      const reader = response.ok ? response.body?.getReader() : undefined
      if (reader === undefined) {
        debug(`[Test Mock] No event stream: ${response.status}`)
        return
      }
      await parseSSEStream(null, reader, message => {
        if (message.subscribed === true) {
          subscribed()
          return
        }
        if (message.source === null) {
          recordEvent(message.event, message.payload)
        }
        ;(window as any).__e2eEmitTauriEvent(message.event, message.payload, message.window)
      })
    } catch (error) {
      // a page that goes away ends the read with its fetch
      debug("[Test Mock] The event stream ended:", error)
    } finally {
      subscribed()
    }
  }

  // how many listeners an event has: a test waits for the page to listen before it fires the event (`waitForTauriListener`)
  ;(window as any).__e2eTauriListenerCount = (event: string) => pageEvents.count(event)

  // the window of the page, for a toolbar that draws the title bar (`__BD_TITLE_BAR__`): a test sets
  // `__e2eWindowState` and fires `tauri://resize`; the actions are recorded in `__e2eWindowCalls`, the minimum size
  // a zoom sets (`useZoom`) in `__e2eWindowState.minSize`, and what the Dock shows (`useDockStatus`) in
  // `__e2eDockCalls`, each progress bar and badge as it was set
  const windowState = ((window as any).__e2eWindowState ??= { fullscreen: false, maximized: false })
  function handleWindowCommand(cmd: string, payload: any): any {
    const [, action] = cmd.split("|")
    switch (action) {
      case "set_min_size":
        windowState.minSize = payload?.value?.size ?? payload?.value
        break
      // the frame of the window (`useTheme`): `null` follows the system
      case "set_theme":
        windowState.theme = payload?.value ?? null
        break
      case "set_progress_bar":
        ;((window as any).__e2eDockCalls ??= []).push({ progressBar: payload?.value ?? null })
        break
      case "set_badge_count":
        // `undefined` removes the badge
        ;((window as any).__e2eDockCalls ??= []).push({ badgeCount: payload?.value ?? null })
        break
      case "is_fullscreen":
        return windowState.fullscreen
      case "is_maximized":
        return windowState.maximized
      case "toggle_maximize":
        windowState.maximized = !windowState.maximized
        ;(window as any).__e2eEmitTauriEvent("tauri://resize", { width: window.innerWidth, height: window.innerHeight })
        break
    }
    ;((window as any).__e2eWindowCalls ??= []).push(action)
    // as Tauri closes a window: `close` asks first (`tauri://close-requested`), and a page that listens closes it
    // (`destroy`) once its handler answered (Settings saves its fields first)
    if (action === "close") {
      ;(window as any).__e2eEmitTauriEvent("tauri://close-requested", null)
    }
    return null
  }

  // an event for the windows (a sub-window asks the main window, the main window tells a sub-window): recorded in
  // `__e2eEmittedEvents`, and sent through the test server to the pages of the repository it goes to, this one
  // included, as the event plugin of Tauri sends it (`emit_page_event` of host.rs); a page alone is one window
  const handleEventCommand = pageEvents.plugin((event, payload, target) => {
    recordEvent(event, payload)
    const body = JSON.stringify({ event, payload, window: target, source: windowLabel })
    return fetch(`${serverUrl}/repositories/${repoId}/events`, { method: "POST", headers: { "Content-Type": "application/json" }, body }).then(() => null)
  })

  /**
   * Handle path plugin commands
   */
  function handlePathCommand(cmd: string): any {
    const [, action] = cmd.split("|")

    switch (action) {
      case "resolve_directory":
        // Return a fake home directory for tests
        return "/home/testuser"

      default:
        throw new Error(`Unimplemented path action: ${action}`)
    }
  }

  // === The plugins of Tauri ===

  /**
   * What the page answers itself: the plugins of Tauri, by their prefix (`plugin:window|set_min_size`), as the webview of
   * the app answers them; every command of the app goes to the test server, which runs it as the app does (its windows,
   * its menu, its dialog and its updater on the desktop of the test repository, `host.rs`)
   */
  const PAGE_PLUGINS: Record<`plugin:${string}`, (cmd: string, payload: any) => any> = {
    "plugin:event": handleEventCommand,
    "plugin:window": handleWindowCommand,
    // the page zoom (`useZoom`), recorded in `__e2eWebviewZoom`; a test zooms the page as the webview does with a
    // viewport of the window size divided by the level (`zoomPage` in header-helpers)
    "plugin:webview": (cmd: string, payload: any) => {
      if (cmd === "plugin:webview|set_webview_zoom") {
        ;(window as any).__e2eWebviewZoom = payload?.value
      }
      return null
    },
    "plugin:path": handlePathCommand,
    // the lines of the error level (`LogLevel.Error`, 5), recorded in `__e2eErrorLogs` as `{ line, keyValues }`: what
    // reached the log of the app; told to the test on the console as `[e2e-log-error] <title>: <error>`, on which it
    // fails unless it declares it (`expectErrorLog` of tests/e2e/fixtures/base-test.ts), and as
    // `[e2e-log-error-leaving] …` once the page leaves for the page of another window; the stack of the error, if any, on
    // the lines after it
    "plugin:log": (_cmd: string, payload: any) => {
      if (payload?.level === 5) {
        const mark = (window as any).__e2eLeaving === true ? "[e2e-log-error-leaving] " : "[e2e-log-error] "
        const stack = payload.keyValues?.stack ?? payload.keyValues?.component_stack
        console.info(`${mark}${payload.message}: ${payload.keyValues?.error ?? ""}${stack ? `\n${stack}` : ""}`)
        ;((window as any).__e2eErrorLogs ??= []).push({ line: payload.message, keyValues: payload.keyValues ?? {} })
      }
      return null
    },
    // the app's name (`getName` of `@tauri-apps/api/app`): the `productName` of tauri.conf.json
    "plugin:app": (cmd: string) => {
      if (cmd !== "plugin:app|name") {
        throw new Error(`[Test Mock] Unmocked app command: ${cmd}`)
      }
      return "BranchDeck"
    },
    // the notification plugin goes through the browser's `Notification`; its permission check never notifies
    "plugin:notification": () => false,
    // links open in the browser: record them for the test (`window.__OPENED_URLS__`)
    "plugin:opener": (_cmd: string, payload: any) => {
      ;((window as any).__OPENED_URLS__ ??= []).push(payload?.url)
      return null
    },
    // the app writes text built after the click through the clipboard plugin (`copyTextLater`): into the page's
    // clipboard, so `readClipboard` reads it as any other copy
    "plugin:clipboard-manager": async (_cmd: string, payload: any) => {
      await navigator.clipboard.writeText(payload?.text ?? "")
      return null
    },
  }

  /**
   * A command of the app on the test server; the plugins of Tauri are the page's (`PAGE_PLUGINS`)
   */
  const handleMockCommand = async (cmd: string, payload: any): Promise<any> => {
    debug(`[Test Mock] Handling command: ${cmd}`, payload)
    try {
      return await proxyToTestServer(cmd, payload)
    } catch (error: any) {
      // the command ran and failed: the app gets its ApiError; anything else is a bug of the mock
      if (error?.name !== "ApiError") {
        console.error(`[Test Mock] Cannot run ${cmd}:`, error)
      }
      throw error
    }
  }

  // === Initialize Tauri Mocks ===

  // The internals that @tauri-apps/api calls: its invoke is the mock's, nothing replaces it. No poll waits for a
  // `mockIPC` of them: a 10 ms interval for the first 5 s of every window ran on the Playwright clock, one real timer
  // per tick, and under load starved the timers a window opened right then waits for (the focus of a dialog, the end
  // of its exit). The label is `main`, or that of a linked sub-window (`__e2eWindowLabel`, `openLinkedSubWindow`)
  installTauriInternals(window, { label: windowLabel, invoke: handleMockCommand, plugins: PAGE_PLUGINS })

  // The opener of Tauri opens a link of `target="_blank"` in the browser from a click listener on `window` (the
  // `init-iife.js` of tauri-plugin-opener): the same here, so a link whose click a handler stops (a popup that keeps
  // its clicks from the row under it) opens nothing in a test either, as in the app; a test reads the opened URLs
  // (`getOpenedUrls`)
  window.addEventListener("click", event => {
    if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.altKey) {
      return
    }
    const anchor = event.composedPath().find((node): node is HTMLAnchorElement => node instanceof HTMLAnchorElement)
    if (anchor === undefined || anchor.href === "" || (anchor.getAttribute("target") !== "_blank" && !event.ctrlKey && !event.shiftKey)) {
      return
    }
    const url = new URL(anchor.href)
    if (!["http:", "https:", "mailto:", "tel:"].includes(url.protocol)) {
      return
    }
    event.preventDefault()
    void (window as any).__TAURI_INTERNALS__.invoke("plugin:opener|open_url", { url: url.href })
  })

  // Mock window API for pages that use getCurrentWindow
  ;(window as any).__TAURI__ = (window as any).__TAURI__ || {}
  ;(window as any).__TAURI__.window = {
    getCurrentWindow: () => {
      debug("[Test Mock] getCurrentWindow called")
      return {
        label: windowLabel,
        close: async () => {
          debug("[Test Mock] window.close called (no-op in tests)")
        },
        onFocusChanged: (callback: (focused: boolean) => void) => {
          debug("[Test Mock] window.onFocusChanged registered (no-op in tests)")
          // Return an unlisten function for cleanup
          return Promise.resolve(() => {
            debug("[Test Mock] window.onFocusChanged unlisten called")
          })
        },
      }
    },
  }

  // Setup HTML formatter for snapshot testing
  ;(window as any).__htmlFormatter = {
    normalizeAndFormat: (element: Element) => {
      // Efficient formatter that normalizes and formats without cloning
      return formatElementWithNormalization(element)
    },
  }

  // The family of an icon: lucide-react renders `<svg class="lucide lucide-NAME [lucide-ALIAS...] ...">`, the icons of
  // the IntelliJ Platform `<svg class="platform-icon platform-icon-NAME ...">` (`PlatformIcons.tsx`)
  function iconFamily(element: Element): "lucide" | "platform-icon" {
    return element.classList.contains("lucide") ? "lucide" : "platform-icon"
  }

  // Name of an icon: the first `<family>-*` class token (aliases of deprecated lucide names follow it)
  function iconName(element: Element, family: string): string {
    for (const token of element.classList) {
      if (token.startsWith(`${family}-`)) {
        return token.slice(family.length + 1)
      }
    }
    return "unknown"
  }

  // Icons are printed as one stable line: `<svg class="lucide lucide-NAME <own classes>" ... />`, a platform icon as
  // `<svg class="platform-icon platform-icon-NAME <own classes>" ... />`.
  // Paths, alias classes and SVG presentation attributes are dropped, own classes (size, colour, animation)
  // and data/aria attributes are kept
  const ICON_SVG_ATTRIBUTES = new Set(["fill", "height", "stroke", "stroke-linecap", "stroke-linejoin", "stroke-width", "viewBox", "width", "xmlns", "xmlns:xlink"])
  function formatIcon(element: Element, spaces: string): string {
    const family = iconFamily(element)
    const name = iconName(element, family)
    const attrs: Array<[string, string]> = []
    for (const attr of element.attributes) {
      if (ICON_SVG_ATTRIBUTES.has(attr.name)) {
        continue
      }
      let value = attr.value
      if (attr.name === "class") {
        const ownClasses = attr.value.split(/\s+/).filter(token => token && token !== family && !token.startsWith(`${family}-`))
        value = [family, `${family}-${name}`, ...ownClasses].join(" ")
      } else if (attr.name !== "style") {
        value = applyNormalizationRules(value, NORMALIZATION_RULES.ids)
      }
      attrs.push([attr.name, value])
    }
    attrs.sort((a, b) => a[0].localeCompare(b[0]))
    return `${spaces}<svg${attrs.map(([n, v]) => ` ${n}="${v}"`).join("")} />`
  }

  // Normalization configuration for consistent snapshot formatting
  const NORMALIZATION_RULES = {
    // Generated ids, applied to every attribute value except `class` and `style`
    // (`id`, `for`, `aria-labelledby`, `aria-describedby`, `aria-controls`, hidden input `id`/`name`, ...)
    ids: [
      // React `useId`: `_r_1f_` (React 19.2+), `«r1»` (React 19.0-19.1), `:r1:` (React 18).
      // Base UI prefixes them: `base-ui-_r_2_`, `base-ui-_r_2_-hidden-input`
      { pattern: /_[rR]_[0-9a-z]+_/g, replacement: "[ID]" },
      { pattern: /«[rR][0-9a-z]+»/g, replacement: "[ID]" },
      { pattern: /:[rR][0-9a-z]+:/g, replacement: "[ID]" },
      // Base UI fallback counter ids
      { pattern: /\bbase-ui-\d+\b/g, replacement: "base-ui-[ID]" },
    ],

    // Per-run values: applied to text nodes and to attribute values
    // (e.g. the hidden input of the repository Select holds the repository path in `value`)
    paths: [
      // The mock server names a repository `repo-<22 digits>` in the order the tests create them; may follow `NO_REPO_`
      { pattern: /(?<![A-Za-z0-9-])repo-\d{22}(?![A-Za-z0-9-])/g, replacement: "[REPO_ID]" },
      // a temporary directory of the test server (`tempfile`: `.tmpXXXXXX`) under any `TMPDIR`: `/var/folders/…` here,
      // the RAM disk of brd-host on a host (`~/.cache/brd-host/ram-tmp/<run>/…`)
      { pattern: /(?:\/[^\s/"]+)+?\/\.tmp[A-Za-z0-9]+\/\S+/g, replacement: "[TEMP_PATH]" },
    ],

    // Inline styles - filters for consistency
    style: {
      excludeRules: ["pointer-events", "animation-duration", "animation-name"],
    },
  }

  // Helper function to apply normalization rules
  function applyNormalizationRules(value: string, rules: Array<{ pattern: RegExp; replacement: string }>): string {
    return rules.reduce((normalizedValue, rule) => {
      return normalizedValue.replace(rule.pattern, rule.replacement)
    }, value)
  }

  // Helper function to normalize style attributes
  function normalizeStyleAttribute(value: string): string | null {
    const filteredStyle = value
      .split(";")
      .filter(rule => {
        const trimmed = rule.trim()
        return trimmed && !NORMALIZATION_RULES.style.excludeRules.some(excludeRule => trimmed.includes(excludeRule))
      })
      .join("; ")
      .trim()

    return filteredStyle || null // Return null for empty styles
  }

  function isIcon(element: Element): boolean {
    return element.tagName.toLowerCase() === "svg" && (element.classList.contains("lucide") || element.classList.contains("platform-icon"))
  }

  // Format and normalize HTML element in a single pass
  function formatElementWithNormalization(element: Element, indent = 0): string {
    const spaces = "  ".repeat(indent)
    const tagName = element.tagName.toLowerCase()
    if (isIcon(element)) {
      return formatIcon(element, spaces)
    }
    let result = `${spaces}<${tagName}`

    // Collect and normalize attributes in one pass
    const normalizedAttrs: Array<[string, string]> = []

    for (const attr of element.attributes) {
      let value = attr.value
      const name = attr.name
      // the number of finished syncs depends on timing, not on what the UI shows (`waitForSyncComplete` reads it), and
      // the version of the session's view on a random epoch
      if (name === "data-sync-count" || name === "data-view-version") continue
      // the offsets and the heights of a diff view come from the metrics of the font
      if (name === "style" && element.closest(".dv-document") !== null) continue

      // Apply normalization rules based on attribute type
      if (name === "style") {
        const normalizedStyle = normalizeStyleAttribute(value)
        if (!normalizedStyle) continue // Skip empty styles
        value = normalizedStyle
      } else if (name !== "class") {
        value = applyNormalizationRules(value, NORMALIZATION_RULES.ids)
        value = applyNormalizationRules(value, NORMALIZATION_RULES.paths)
      }

      normalizedAttrs.push([name, value])
    }

    // Sort attributes for consistent output
    normalizedAttrs.sort((a, b) => a[0].localeCompare(b[0]))

    // Add sorted attributes to tag
    for (const [name, value] of normalizedAttrs) {
      result += ` ${name}="${value}"`
    }

    // the rows and the scroll bars of a diff view depend on what is in view, the width and when its tokens arrive: a
    // test reads their text (`toContainText`), a snapshot keeps their element only
    if (element.classList.contains("dv-rows") || element.classList.contains("dv-hscrolls")) {
      return `${result} />`
    }

    // Elements without text are printed self-closed, except that the icons inside them are kept
    // (icon-only buttons and triggers would otherwise lose their identity)
    if (!element.textContent?.trim()) {
      const iconChildren = Array.from(element.children).filter(child => isIcon(child) || child.querySelector("svg.lucide, svg.platform-icon") !== null)
      if (iconChildren.length === 0) {
        result += " />"
        return result
      }
      result += ">\n"
      for (const child of iconChildren) {
        result += formatElementWithNormalization(child, indent + 1) + "\n"
      }
      result += `${spaces}</${tagName}>`
      return result
    }

    result += ">\n"

    // Text content normalization patterns
    const TEXT_NORMALIZATION_RULES = [
      ...NORMALIZATION_RULES.paths,
      { pattern: /\b[a-f0-9]{8}\b/g, replacement: "[SHA]" }, // 8 character short SHAs
    ]

    // Helper function to normalize text content
    function normalizeTextContent(text: string): string {
      return TEXT_NORMALIZATION_RULES.reduce((normalizedText, rule) => {
        return normalizedText.replace(rule.pattern, rule.replacement)
      }, text)
    }

    // Adjacent text nodes are printed as one line: React renders `{count} files` as several text nodes
    let pendingText = ""
    function flushText() {
      const text = pendingText.trim()
      pendingText = ""
      if (text) {
        result += `${"  ".repeat(indent + 1)}${normalizeTextContent(text)}\n`
      }
    }

    for (const child of element.childNodes) {
      if (child.nodeType === Node.TEXT_NODE) {
        pendingText += child.textContent ?? ""
        continue
      }
      flushText()
      if (child.nodeType === Node.COMMENT_NODE) {
        // Skip empty comments (<!---->)
        const commentContent = child.textContent?.trim()
        if (commentContent && commentContent.length > 0) {
          result += `${"  ".repeat(indent + 1)}<!--${child.textContent}-->\n`
        }
      } else if (child.nodeType === Node.ELEMENT_NODE) {
        result += formatElementWithNormalization(child as Element, indent + 1) + "\n"
      }
    }
    flushText()

    result += `${spaces}</${tagName}>`
    return result
  }

  debug("[Test Mock] Tauri mock setup complete")
}
