/**
 * The fake IDE of the E2E tests of the Air build (docs/design/e2e-testing.md, "The page in the IDE"): one page that
 * plays the host page and `air-ide` of the contract (docs/design/ide-embedding/protocol/README.md). Each view is a frame
 * of the Air build (`dist-air/`) at the origin of the app, served by the routes of the test; the frame link is the
 * `AppBridge` of MCP Apps with the extension `x-air-app`, and the app link is the WebSocket of the test server, where
 * `brd mcp` of the fixture repository answers (`ide-host`). What a test checks is in `window.__airHost`.
 *
 * It keeps the rules of the page connection of Air (docs/design/ide-embedding/protocol/, `air-apps-host`): each frame is
 * one connection, which holds one view, and a subscribe with the params of that view is its subscription, `held`; each
 * mirror is one channel `x-air-ide:/appView/<n>` that every view of it subscribes to, its state kept by the table rule,
 * one `serverSeq` of the host for each change; a view waits for at most 24 calls and the views of the app for 36. What
 * the rules refuse is `-32011` with its reason, which a test reads (`refusals`), so a page that breaks them fails its
 * test.
 *
 * Bundled by `fake-host.ts` and written into a page of the test server's origin, so the WebSocket is a loopback one.
 */
import { AppBridge, PostMessageTransport } from "@modelcontextprotocol/ext-apps/app-bridge"
import { z } from "zod"

/** What the test gives the page (`window.__airHostConfig`) */
export interface AirHostConfig {
  /** The WebSocket of the app link on the test server */
  readonly appUrl: string
  /** The origin of the frames of the app (`https://branch-deck.air-app.invalid`) */
  readonly appOrigin: string
  readonly repositoryPath: string
  /** The Git roots of the project (`roots/list`), the repository first; the repository alone when none */
  readonly roots?: readonly string[]
  readonly theme: HostContextTheme
  /** The subscriptions of the views (`x-air-app/subscribe`) wait before `brd mcp` until the test releases them */
  readonly holdSubscriptions?: boolean
}

export interface HostContextTheme {
  readonly theme: "light" | "dark"
  readonly styles: { readonly variables: Record<string, string> }
  readonly "com.jetbrains.air/variables"?: Record<string, string>
}

/** A request of `brd mcp` to the IDE, a host tool a page called, or a link a page opened, as the test reads them */
export interface HostCall {
  readonly method: string
  readonly params: Record<string, unknown>
}

/** A call of a frame that a rule of the page connection refused: `-32011` with its reason (`viewOpen`, `tooManyCalls`) */
export interface Refusal {
  readonly instance: string
  readonly method: string
  readonly reason: string
}

/** What the views did with the mirrors, in order: a subscribe answered, an unsubscribe, an end of the app */
export interface MirrorEntry {
  readonly instance: string
  readonly kind: "subscribed" | "unsubscribed" | "ended"
  readonly mirror: string
  readonly channel: string
}

export interface HostView {
  readonly instance: string
  readonly view: string
  readonly key: string | null
  readonly title: string | null
  readonly params: Record<string, unknown>
}

const APP = "branch-deck"
const X_AIR_APP = { version: "1.1.0" }
/** The tools of the host itself (`HOST_TOOLS` of src/platform/air/shim.ts): never sent to the app */
const HOST_TOOLS = new Set(["air_copy"])

const config = (window as unknown as { __airHostConfig: AirHostConfig }).__airHostConfig
const calls: HostCall[] = []
const logs: unknown[] = []
const refusals: Refusal[] = []
const mirrorLog: MirrorEntry[] = []
/**
 * The instances whose page drew its shell (`sub_window_drawn` through `bd_invoke`, `markWindowShellDrawn`: its files
 * loaded, its bootstrap answered, its first frame committed): the start of a frame is the test's to wait for, which no
 * fixed time of an `expect` reaches under load
 */
const startedInstances = new Set<string>()
const startWaiters = new Map<string, Array<() => void>>()

function markStarted(instance: string): void {
  startedInstances.add(instance)
  for (const resolve of startWaiters.get(instance) ?? []) {
    resolve()
  }
  startWaiters.delete(instance)
}

// === The app link: JSON-RPC 2.0 over the WebSocket of the test server ===

interface Pending {
  resolve(result: unknown): void
  reject(error: unknown): void
}

class AppLink {
  private nextId = 1
  private readonly pending = new Map<number, Pending>()
  private readonly opened: Promise<void>
  onNotification: (method: string, params: Record<string, unknown>) => void = () => {}
  onRequest: (method: string, params: Record<string, unknown>) => Promise<unknown> = async () => ({})

  constructor(private readonly socket: WebSocket) {
    this.opened = new Promise((resolve, reject) => {
      socket.addEventListener("open", () => resolve())
      socket.addEventListener("error", () => reject(new Error(`Cannot open the app link ${socket.url}`)))
    })
    socket.addEventListener("message", event => this.receive(JSON.parse(String(event.data)) as Record<string, unknown>))
  }

  /** The id the next request takes */
  peekId(): number {
    return this.nextId
  }

  async request(method: string, params: Record<string, unknown>): Promise<unknown> {
    await this.opened
    const id = this.nextId++
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject })
      this.socket.send(JSON.stringify({ jsonrpc: "2.0", id, method, params }))
    })
  }

  async notify(method: string, params?: Record<string, unknown>): Promise<void> {
    await this.opened
    this.socket.send(JSON.stringify({ jsonrpc: "2.0", method, ...(params !== undefined && { params }) }))
  }

  private receive(message: Record<string, unknown>): void {
    const { id, method } = message
    const params = (message.params ?? {}) as Record<string, unknown>
    if (typeof method === "string") {
      if (id === undefined) {
        this.onNotification(method, params)
        return
      }
      this.onRequest(method, params).then(
        result => this.socket.send(JSON.stringify({ jsonrpc: "2.0", id, result })),
        (error: unknown) => this.socket.send(JSON.stringify({ jsonrpc: "2.0", id, error: { code: -32603, message: String(error) } })),
      )
      return
    }
    const pending = this.pending.get(id as number)
    if (pending === undefined) {
      return
    }
    this.pending.delete(id as number)
    if (message.error !== undefined) {
      pending.reject(message.error)
    } else {
      pending.resolve(message.result)
    }
  }
}

const app = new AppLink(new WebSocket(config.appUrl))

/** An error of the app link answered to the frame as it came: its code, its words and its reason */
class LinkError extends Error {
  readonly code: number
  readonly data: unknown

  constructor(readonly error: { code: number; message: string; data?: unknown }) {
    super(error.message)
    this.code = error.code
    this.data = error.data
  }
}

// === The rules of the page connection of Air: one view, the calls that wait ===

/** `-32011` of Air: a call that a rule of the page connection refuses */
const CONFLICT = -32011
/** The calls one view waits for at once, and the views of one app process (`page/calls.rs` of air-apps) */
const MAX_VIEW_CALLS = 24
const MAX_APP_CALLS = 36
/** How long a `viewOpen` waits for the end of the view its connection holds */
const VIEW_END_MS = 1000

/** Refuses the call `method` of `instance` with `-32011 {reason}`, as Air does */
function refuse(instance: string, method: string, reason: string): never {
  refusals.push({ instance, method, reason })
  throw new LinkError({ code: CONFLICT, message: `${method} of ${instance}: ${reason}`, data: { reason } })
}

/** The calls of each view that wait for their answer: `tools/call` and `x-air-app/subscribe` */
const waiting = new Map<string, number>()

/** Runs the call `method` of `instance` while it waits, over the share of the view or of the app refused */
async function admitted<T>(instance: string, method: string, run: () => Promise<T>): Promise<T> {
  const mine = waiting.get(instance) ?? 0
  const all = [...waiting.values()].reduce((sum, count) => sum + count, 0)
  if (mine >= MAX_VIEW_CALLS || all >= MAX_APP_CALLS) {
    refuse(instance, method, "tooManyCalls")
  }
  waiting.set(instance, mine + 1)
  try {
    return await run()
  } finally {
    waiting.set(instance, (waiting.get(instance) ?? 1) - 1)
  }
}

/**
 * The view of each connection (each frame, by its instance): a `viewOpen` that runs, or the mirror it holds with the
 * params of its view (as JSON) and whether a `viewOpen` waits for its end
 */
type ViewMark = { readonly kind: "opening" } | { readonly kind: "held"; readonly mirror: string; readonly params: string; next: boolean }
const marks = new Map<string, ViewMark>()
/** Wakes the `viewOpen` of a connection that waits for the end of its view */
const viewEnds = new Map<string, () => void>()

/** The view of `instance` ended: its `viewOpen` failed, it unsubscribed, its mirror ended, or its frame closed */
function endView(instance: string): void {
  marks.delete(instance)
  viewEnds.get(instance)?.()
}

/**
 * Marks that a `viewOpen` of `instance` with `params` (as JSON) runs: refused at once while another runs or waits, and
 * after a wait of up to `VIEW_END_MS` for the end of the view it holds; a `viewOpen` with the params of the view it holds
 * answers that view at once (null: none)
 */
async function enterView(instance: string, params: string): Promise<Mirror | null> {
  const mark = marks.get(instance)
  if (mark === undefined) {
    marks.set(instance, { kind: "opening" })
    return null
  }
  if (mark.kind === "held" && mark.params === params && mirrors.has(mark.mirror)) {
    return mirrors.get(mark.mirror)!
  }
  if (mark.kind === "opening" || mark.next) {
    refuse(instance, "x-air-app/subscribe", "viewOpen")
  }
  mark.next = true
  const ended = await new Promise<boolean>(resolve => {
    const timer = setTimeout(() => resolve(false), VIEW_END_MS)
    viewEnds.set(instance, () => {
      clearTimeout(timer)
      resolve(true)
    })
  })
  viewEnds.delete(instance)
  if (!ended || marks.has(instance)) {
    mark.next = false
    refuse(instance, "x-air-app/subscribe", "viewOpen")
  }
  marks.set(instance, { kind: "opening" })
  return null
}

// === The views: a frame each, its instance numbered by its view ===

interface OpenView {
  readonly info: HostView
  readonly frame: HTMLIFrameElement
  readonly bridge: AppBridge
  title: string | null
  /**
   * The events for the frame until it sent `ui/notifications/initialized`, in order, as the IDE holds them until the page
   * listens; null once it did, and an event goes to it at once
   */
  held: Record<string, unknown>[] | null
}

const views = new Map<string, OpenView>()
const counts = new Map<string, number>()
let theme = config.theme

/**
 * The title bar of the place of a view in its host context (`x-air-app.titleBar`): native, or the row of the page in
 * the title bar of the window from `insetStart` px, after the traffic lights (0 in full screen)
 */
export type HostTitleBar = { readonly kind: "native" } | { readonly kind: "overlay"; readonly height: number; readonly insetStart: number }

/**
 * The views of the place `window` whose app file names `titleBar: overlay` (`settings`): the IDE on macOS merges their row
 * into the title bar of the window, its traffic lights before `insetStart`
 */
const OVERLAY_VIEWS = new Set(["settings"])
const OVERLAY_TITLE_BAR: HostTitleBar = { kind: "overlay", height: 40, insetStart: 80 }

/** The title bar of each instance that the IDE merges into its window, by the instance */
const titleBars = new Map<string, HostTitleBar>()

/**
 * The mirrors by their key (`repositoryPath`): one channel each, which every view of the mirror subscribes to, its state
 * by the table rule, and the bridges of the frames that hold it, by their instance
 */
interface Mirror {
  readonly key: string
  readonly channel: string
  state: Record<string, unknown>
  readonly subscribers: Map<string, AppBridge>
}
const mirrors = new Map<string, Mirror>()
let nextChannel = 1
/** The counter of the host: one for each change of any mirror, which each view of the mirror gets */
let serverSeq = 0

/** The state after `ops`, by the table rule of Air: `part` replaces a part, `set` puts an entry by its key, `remove` deletes it */
function applyOps(state: Record<string, unknown>, ops: readonly Record<string, unknown>[]): Record<string, unknown> {
  const next = { ...state }
  for (const { op, part, key, value } of ops as { op: string; part: string; key?: string; value?: unknown }[]) {
    if (op === "part") {
      next[part] = value
    } else if (op === "set") {
      next[part] = { ...(next[part] as Record<string, unknown> | undefined), [key!]: value }
    } else {
      next[part] = Object.fromEntries(Object.entries((next[part] ?? {}) as Record<string, unknown>).filter(([it]) => it !== key))
    }
  }
  return next
}

/** The subscriptions the test holds (`holdSubscriptions`) before they reach `brd mcp` */
let heldSubscriptions: (() => void)[] | null = config.holdSubscriptions === true ? [] : null

/** The answer of `brd mcp` to `x-air-app/subscribe` of `instance`, asked after the release of the test when it holds them */
async function subscribedAtApp(instance: string, params: Record<string, unknown>): Promise<Record<string, unknown>> {
  if (heldSubscriptions !== null) {
    await new Promise<void>(resolve => heldSubscriptions!.push(resolve))
  }
  return forward("x-air-app/subscribe", { instance, params })
}

/**
 * `x-air-app/subscribe` of a frame is `viewOpen` of its connection: the app subscribes the instance and names the
 * mirror, whose channel the frame subscribes to with the snapshot of its state; the first view of a mirror takes the
 * state the app answered, a later one the state of the mirror. One with the params of the view the frame holds is
 * that subscription, `held` and without a state, and the app hears nothing of it
 */
async function viewOpen(info: HostView, bridge: AppBridge, params: Record<string, unknown>): Promise<Record<string, unknown>> {
  const key = JSON.stringify(params)
  const held = await enterView(info.instance, key)
  if (held !== null) {
    return { subscription: held.channel, held: true }
  }
  let answer: Record<string, unknown>
  try {
    answer = await subscribedAtApp(info.instance, params)
  } catch (error: unknown) {
    endView(info.instance)
    throw error
  }
  const mirrorKey = String(answer.mirror)
  let mirror = mirrors.get(mirrorKey)
  if (mirror === undefined) {
    mirror = { key: mirrorKey, channel: `x-air-ide:/appView/${nextChannel++}`, state: answer.state as Record<string, unknown>, subscribers: new Map() }
    mirrors.set(mirrorKey, mirror)
  }
  mirror.subscribers.set(info.instance, bridge)
  marks.set(info.instance, { kind: "held", mirror: mirrorKey, params: key, next: false })
  mirrorLog.push({ instance: info.instance, kind: "subscribed", mirror: mirrorKey, channel: mirror.channel })
  return { subscription: mirror.channel, state: mirror.state, fromSeq: serverSeq }
}

/**
 * The channel of `mirror` ends with `reason` for each view that holds it (`x-air-app/subscriptionEnded`), without a
 * resync: the mirror goes, and a page may open its view again
 */
function endMirror(mirror: Mirror, reason: unknown): void {
  mirrors.delete(mirror.key)
  for (const [instance, bridge] of mirror.subscribers) {
    endView(instance)
    mirrorLog.push({ instance, kind: "ended", mirror: mirror.key, channel: mirror.channel })
    void bridge.notification({ method: "x-air-app/subscriptionEnded", params: { subscription: mirror.channel, reason } })
  }
}

/**
 * Air closes the channel of the mirror `key` for a cause of its own (`closed`): the app hears that each instance of it
 * left the mirror, as the end of any subscription tells it, before the subscribe of a view that opens it again, and keeps
 * the session of the repository
 */
async function closeMirror(key: string): Promise<void> {
  const mirror = mirrors.get(key)
  if (mirror === undefined) {
    throw new Error(`No view holds the mirror ${key}`)
  }
  const unsubscribed = [...mirror.subscribers.keys()].map(instance => forward("x-air-app/unsubscribe", { instance }))
  endMirror(mirror, "closed")
  await Promise.all(unsubscribed)
}

/** `instance` leaves the mirror it holds: a mirror no view holds goes */
function leaveMirror(instance: string): Mirror | null {
  const mirror = [...mirrors.values()].find(it => it.subscribers.has(instance)) ?? null
  if (mirror !== null) {
    mirror.subscribers.delete(instance)
    if (mirror.subscribers.size === 0) {
      mirrors.delete(mirror.key)
    }
  }
  endView(instance)
  return mirror
}

/** The calls of the frames in flight on the app link, by the id of the app link */
const appCalls = new Map<number, { readonly bridge: AppBridge; readonly frameId: string | number; readonly progressToken: string | number | undefined }>()

function hostContext(info: HostView): Record<string, unknown> {
  const titleBar = titleBars.get(info.instance)
  return {
    ...theme,
    locale: "en-US",
    "x-air-app": {
      app: APP,
      view: info.view,
      instance: info.instance,
      ...(info.key !== null && { key: info.key }),
      params: info.params,
      ...(titleBar !== undefined && { titleBar }),
    },
  }
}

/** The answer of a call of the app link as the frame takes it: its result, or its error thrown with its code */
async function forward(method: string, params: Record<string, unknown>): Promise<Record<string, unknown>> {
  try {
    return (await app.request(method, params)) as Record<string, unknown>
  } catch (error: unknown) {
    throw new LinkError(error as { code: number; message: string; data?: unknown })
  }
}

function bridgeOf(info: HostView): AppBridge {
  const bridge = new AppBridge(
    null,
    { name: "air", version: "0.0.0" },
    { openLinks: {}, serverTools: {}, logging: {}, experimental: { "x-air-app": X_AIR_APP } },
    { hostContext: hostContext(info) },
  )
  bridge.oncalltool = (params, extra) =>
    admitted(info.instance, "tools/call", async () => {
      if (HOST_TOOLS.has(params.name)) {
        calls.push({ method: params.name, params: { ...params.arguments, instance: info.instance } })
        return { content: [] }
      }
      if (params.name === "bd_invoke" && params.arguments?.command === "sub_window_drawn") {
        markStarted(info.instance)
      }
      const appId = app.peekId()
      appCalls.set(appId, { bridge, frameId: extra.mcpReq.id, progressToken: params._meta?.progressToken as string | number | undefined })
      extra.mcpReq.signal.addEventListener("abort", () => void app.notify("notifications/cancelled", { requestId: appId }))
      try {
        return (await forward("tools/call", {
          name: params.name,
          arguments: params.arguments ?? {},
          _meta: { progressToken: appId, "x-air-app": { origin: "click", app: APP, view: info.view, instance: info.instance } },
        })) as never
      } finally {
        appCalls.delete(appId)
      }
    })
  bridge.onopenlink = async params => {
    calls.push({ method: "ui/open-link", params: { url: params.url, instance: info.instance } })
    return {}
  }
  bridge.onloggingmessage = params => void logs.push(params)
  // a press on the empty parts of the row in the title bar of the window: the IDE moves the window or does the double
  // click of the system, which the test reads
  bridge.setNotificationHandler("x-air-app/windowDrag", { params: z.object({ clickCount: z.number() }) }, params => {
    calls.push({ method: "x-air-app/windowDrag", params: { clickCount: params.clickCount, instance: info.instance } })
  })
  bridge.setRequestHandler("x-air-app/subscribe", { params: z.object({ params: z.record(z.string(), z.unknown()).optional() }) }, request =>
    admitted(info.instance, "x-air-app/subscribe", () => viewOpen(info, bridge, request.params ?? {})),
  )
  bridge.setRequestHandler("x-air-app/unsubscribe", { params: z.object({ subscription: z.string() }) }, async request => {
    const mirror = [...mirrors.values()].find(it => it.channel === request.subscription && it.subscribers.has(info.instance))
    if (mirror !== undefined) {
      // the app hears the unsubscribe before the subscribe of a `viewOpen` that the end of the view wakes
      const unsubscribed = forward("x-air-app/unsubscribe", { instance: info.instance })
      leaveMirror(info.instance)
      mirrorLog.push({ instance: info.instance, kind: "unsubscribed", mirror: mirror.key, channel: mirror.channel })
      await unsubscribed
    }
    return {}
  })
  return bridge
}

/**
 * The views of one instance: the tool window of the app file (`main`, `place: toolWindow`), as the contract has a tool
 * window always one, and the Activity window (`instances: one`)
 */
const SINGLE_VIEWS = new Set(["main", "activity"])

/** The instances whose place the IDE hides (another tab, a hidden tool window) */
const hidden = new Set<string>()

async function openView(view: string, key: string | null, params: Record<string, unknown>, title: string | null): Promise<string> {
  const existing = [...views.values()].find(open => open.info.view === view && (key === null ? SINGLE_VIEWS.has(view) : open.info.key === key))
  if (existing !== undefined) {
    existing.frame.dataset.focused = "true"
    showPlace(existing.frame)
    // the place of an instance the IDE hid shows again
    if (hidden.delete(existing.info.instance)) {
      await app.notify("x-air-app/viewShown", {
        instance: existing.info.instance,
        view,
        ...(existing.info.key !== null && { key: existing.info.key }),
        params: existing.info.params,
      })
    }
    return existing.info.instance
  }
  const count = (counts.get(view) ?? 0) + 1
  counts.set(view, count)
  const info: HostView = { instance: `${view}:${count}`, view, key, title, params }
  if (OVERLAY_VIEWS.has(view)) {
    titleBars.set(info.instance, OVERLAY_TITLE_BAR)
  }
  // the place shows before its page loads, as a tool window shows its frame
  await app.notify("x-air-app/viewShown", { instance: info.instance, view, ...(key !== null && { key }), params })
  const frame = document.createElement("iframe")
  frame.dataset.instance = info.instance
  frame.title = title ?? view
  frame.setAttribute("sandbox", "allow-scripts allow-same-origin allow-forms allow-popups")
  frame.setAttribute("allow", "clipboard-read; clipboard-write")
  frame.src = `${config.appOrigin}/${view}`
  frame.style.cssText = "display: block; width: 1280px; height: 800px; border: 0"
  document.body.append(frame)
  const bridge = bridgeOf(info)
  const open: OpenView = { info, frame, bridge, title, held: [] }
  views.set(info.instance, open)
  bridge.oninitialized = () => {
    const held = open.held ?? []
    open.held = null
    for (const params of held) {
      void bridge.notification({ method: "x-air-app/event", params })
    }
  }
  await bridge.connect(new PostMessageTransport(frame.contentWindow!, frame.contentWindow!))
  showPlace(frame)
  return info.instance
}

/**
 * The IDE shows the place of a view it opens and moves the focus into it, as it activates a tool window: the frame comes
 * into the viewport of the fake IDE (Chromium runs no animation frame of a cross-origin frame out of view) and takes the
 * focus
 */
function showPlace(frame: HTMLIFrameElement): void {
  frame.scrollIntoView()
  frame.focus()
}

// === What the app link tells and asks ===

app.onNotification = (method, params) => {
  switch (method) {
    case "x-air-app/viewChanged": {
      const mirror = mirrors.get(String(params.mirror))
      if (mirror === undefined) {
        return
      }
      const ops = params.ops as Record<string, unknown>[]
      mirror.state = applyOps(mirror.state, ops)
      serverSeq++
      for (const bridge of mirror.subscribers.values()) {
        void bridge.notification({ method: "x-air-app/action", params: { subscription: mirror.channel, serverSeq, action: { type: "x-air-app/viewChanged", ops } } })
      }
      return
    }
    case "x-air-app/viewEnded": {
      const mirror = mirrors.get(String(params.mirror))
      if (mirror !== undefined) {
        endMirror(mirror, params.reason)
      }
      return
    }
    case "x-air-app/event": {
      const target = params.instance === undefined ? [...views.values()] : [views.get(params.instance as string)].filter(open => open !== undefined)
      for (const open of target) {
        const event = { event: params.event, payload: params.payload ?? null }
        if (open.held === null) {
          void open.bridge.notification({ method: "x-air-app/event", params: event })
        } else {
          open.held.push(event)
        }
      }
      return
    }
    case "x-air-app/callEvent": {
      const call = appCalls.get(params.callId as number)
      void call?.bridge.notification({ method: "x-air-app/callEvent", params: { callId: call.frameId, event: params.event } })
      return
    }
    case "notifications/progress": {
      const call = appCalls.get(params.progressToken as number)
      if (call?.progressToken !== undefined) {
        void call.bridge.notification({ method: "notifications/progress", params: { ...params, progressToken: call.progressToken } })
      }
      return
    }
    case "notifications/message":
      logs.push(params)
      return
  }
}

app.onRequest = async (method, params) => {
  switch (method) {
    case "roots/list":
      return { roots: (config.roots ?? [config.repositoryPath]).map(root => ({ uri: `file://${root}`, name: root.split("/").at(-1) })) }
    case "x-air-app/openView": {
      calls.push({ method, params })
      const instance = await openView(
        String(params.view),
        (params.key as string | undefined) ?? null,
        (params.params as Record<string, unknown> | undefined) ?? {},
        (params.title as string | undefined) ?? null,
      )
      return { instance }
    }
    case "x-air-app/setViewTitle": {
      calls.push({ method, params })
      const open = views.get(String(params.instance))
      if (open !== undefined) {
        open.title = String(params.title)
        open.frame.title = open.title
      }
      return {}
    }
    case "x-air-app/closeView":
      // the IDE closes the place of the view, as a click on the cross of its tab
      calls.push({ method, params })
      await closeView(String(params.instance))
      return {}
    default:
      // notify, setBadge, setProgress: the IDE shows them, the test reads them
      calls.push({ method, params })
      return {}
  }
}

/** The IDE closes the place of a view: its frame goes with its connection and its view, `brd mcp` forgets its window */
async function closeView(instance: string): Promise<void> {
  const open = views.get(instance)
  views.delete(instance)
  open?.frame.remove()
  leaveMirror(instance)
  waiting.delete(instance)
  await app.notify("x-air-app/viewClosed", { instance })
}

/**
 * An action of the app file (its menu item or its shortcut in the IDE): the IDE calls its tool with the origin action
 * and the instance of the tool window; the answer of the call
 */
async function runAction(action: string, tool: string): Promise<unknown> {
  const main = [...views.values()].find(open => open.info.view === "main")
  calls.push({ method: "action", params: { action, tool } })
  return app.request("tools/call", {
    name: tool,
    arguments: {},
    _meta: { "x-air-app": { origin: "action", app: APP, action, ...(main !== undefined && { view: "main", instance: main.info.instance }) } },
  })
}

/** The IDE hides the place of `instance` (a hidden tool window, another editor tab): its frame stays */
async function hideView(instance: string): Promise<void> {
  hidden.add(instance)
  await app.notify("x-air-app/viewHidden", { instance })
}

/**
 * A click on the action `index` of the last notification `brd mcp` asked for: the IDE runs its `run`, a call of its tool
 * with the origin action, or the open of its view; the answer of the call, or the instance of the view
 */
async function runNotificationAction(index: number): Promise<unknown> {
  const notification = [...calls].reverse().find(call => call.method === "x-air-app/notify")
  const run = (notification?.params.actions as { run: Record<string, unknown> }[] | undefined)?.[index]?.run
  if (run === undefined) {
    throw new Error(`No notification of brd has the action ${index}`)
  }
  if (typeof run.view === "string") {
    return openView(run.view, (run.key as string | undefined) ?? null, (run.params as Record<string, unknown> | undefined) ?? {}, null)
  }
  return app.request("tools/call", { name: run.tool, arguments: run.arguments ?? {}, _meta: { "x-air-app": { origin: "action", app: APP } } })
}

/** What a test reads and does (`fake-host.ts`) */
const host = {
  calls: () => calls,
  logs: () => logs,
  refusals: () => refusals,
  mirrorLog: () => mirrorLog,
  /** The subscriptions that wait for the release (`holdSubscriptions`) */
  heldSubscriptions: () => heldSubscriptions?.length ?? 0,
  /** Releases the subscriptions held, and holds no more */
  releaseSubscriptions: () => {
    const held = heldSubscriptions ?? []
    heldSubscriptions = null
    for (const release of held) {
      release()
    }
  },
  views: (): HostView[] => [...views.values()].map(open => ({ ...open.info, title: open.title })),
  open: (view: string, params: Record<string, unknown> = {}) => openView(view, null, params, null),
  /** Resolves once the page of `instance` drew its shell (`sub_window_drawn`) */
  started: (instance: string): Promise<void> =>
    startedInstances.has(instance)
      ? Promise.resolve()
      : new Promise(resolve => {
          startWaiters.set(instance, [...(startWaiters.get(instance) ?? []), resolve])
        }),
  /**
   * The title bar of the window of `instance` changes (full screen, the system title bar again): its frame gets
   * `host-context-changed` with the whole `x-air-app`
   */
  setTitleBar: (instance: string, titleBar: HostTitleBar | null) => {
    const open = views.get(instance)
    if (open === undefined) {
      throw new Error(`No view ${instance}`)
    }
    if (titleBar === null) {
      titleBars.delete(instance)
    } else {
      titleBars.set(instance, titleBar)
    }
    open.bridge.setHostContext(hostContext(open.info))
  },
  /**
   * The IDE switches its theme, or the field `styles` of the app file changes: every frame gets `host-context-changed`.
   * As Air's host page does, each variable of the theme before that the next set lacks comes with the empty value, since
   * a frame of MCP Apps removes no variable that a change leaves out
   */
  setTheme: (next: HostContextTheme) => {
    const removed = Object.keys(theme.styles.variables).filter(name => !(name in next.styles.variables))
    const variables = { ...Object.fromEntries(removed.map(name => [name, ""])), ...next.styles.variables }
    const previousAir = theme["com.jetbrains.air/variables"] ?? {}
    const nextAir = next["com.jetbrains.air/variables"] ?? {}
    const removedAir = Object.keys(previousAir).filter(name => !(name in nextAir))
    const airVariables = { ...Object.fromEntries(removedAir.map(name => [name, ""])), ...nextAir }
    // a frame that opens later gets the next set alone
    theme = next
    for (const open of views.values()) {
      const context: Record<string, unknown> = {
        ...hostContext(open.info),
        styles: { variables },
        ...(Object.keys(airVariables).length > 0 && { "com.jetbrains.air/variables": airVariables }),
      }
      open.bridge.setHostContext(context)
    }
  },
  close: closeView,
  hide: hideView,
  closeMirror,
  runAction,
  runNotificationAction,
  ready: (async () => {
    await app.request("initialize", {
      protocolVersion: "2025-06-18",
      capabilities: { roots: { listChanged: true }, experimental: { "x-air-app": { ...X_AIR_APP, ahpVersion: "1.0.0" } } },
      clientInfo: { name: "air-ide", version: "1.0.0" },
    })
    await app.notify("notifications/initialized")
  })(),
}
;(window as unknown as { __airHost: typeof host }).__airHost = host
