import { readFile } from "node:fs/promises"
import { extname, join, normalize } from "node:path"
import { fileURLToPath } from "node:url"
import type { FrameLocator, Page } from "@playwright/test"
import { buildSync } from "esbuild"
import { TEST_SERVER_PORT, TEST_SERVER_URL } from "../helpers/test-server-url"
import type { AirHostConfig, HostCall, HostContextTheme, HostTitleBar, HostView, MirrorEntry, Refusal } from "./host-page"
import darkTheme from "./theme-dark.json" with { type: "json" }
import lightTheme from "./theme-light.json" with { type: "json" }

/** The origin of the frames of Branch Deck, as the remote engine of the IDE gives each app its own (`<id>.air-app.invalid`) */
export const APP_ORIGIN = "https://branch-deck.air-app.invalid"

/**
 * The themes of the IDE as its host context names them, for the field `styles: all` of the app file: `styles.variables`
 * of SEP-1865, the output of `ideStyleVariables` of Air (`plugins/air/native/air-apps/host-page/ide-style-variables.js`
 * of idea-1) over the IDE values of New UI Light and New UI Dark. These are `styles.variables` of `ide-light.json` and
 * `ide-dark.json` of the theme fixtures of Air (`plugins/air/frontend/genui/jcef/web-bundle/test/fixtures/themes/`).
 * Air sends an app view no other variables
 */
export const IDE_THEMES = { light: lightTheme as HostContextTheme, dark: darkTheme as HostContextTheme }

/** The value of the field `styles` of the app file: the variables of the theme of the IDE that Air sends the views */
export type AppStyles = "all" | "neutral" | "none"

/** The status tones of the variables: `styles: neutral` sends none of them */
const STATUS_VARIABLE = /^--color-(background|text|border|ring)-(info|danger|success|warning)$/

/**
 * The host context of `theme` for the field `styles` of the app file, as Air filters it (`appStyleVariables` of
 * `ide-style-variables.js`). For `none` it is the empty set; at the start Air sends no `styles`, which the page reads the
 * same. `FakeIde.setTheme` adds the empty value of each variable that the set before had, as Air does
 */
export function themeFor(theme: HostContextTheme, styles: AppStyles): HostContextTheme {
  const variables = Object.entries(theme.styles.variables).filter(([name]) => styles === "all" || (styles === "neutral" && !STATUS_VARIABLE.test(name)))
  const air = theme["com.jetbrains.air/variables"]
  const airVariables = air === undefined ? undefined : styles === "none" ? {} : { ...air }
  return {
    theme: theme.theme,
    styles: { variables: Object.fromEntries(variables) },
    ...(airVariables !== undefined && { "com.jetbrains.air/variables": airVariables }),
  }
}

/**
 * The WebSocket of the app link on the test server: `brd mcp` (`ide-host`) on the fixture repository `repoId`, as the
 * IDE starts it for a project
 */
export function appLinkUrl(repoId: string): string {
  return `ws://127.0.0.1:${TEST_SERVER_PORT}/repositories/${repoId}/mcp`
}

const DIST_AIR = fileURLToPath(new URL("../../../dist-air/", import.meta.url))

const CONTENT_TYPES: Record<string, string> = {
  ".html": "text/html",
  ".js": "text/javascript",
  ".css": "text/css",
  ".woff2": "font/woff2",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".json": "application/json",
}

let hostScript: string | undefined

/** The script of the host page, bundled once per worker */
function hostPageScript(): string {
  hostScript ??= buildSync({
    entryPoints: [fileURLToPath(new URL("host-page.ts", import.meta.url))],
    bundle: true,
    write: false,
    format: "iife",
    target: "es2022",
    logLevel: "error",
  }).outputFiles[0]!.text
  return hostScript
}

/**
 * Serves the files of the Air build at the origin of the app, as `brd mcp` serves them by `resources/read`: a path with
 * no file is the page of a view (`index.html`)
 */
async function serveAppFiles(page: Page): Promise<void> {
  await page.route(`${APP_ORIGIN}/**`, async route => {
    const path = normalize(decodeURIComponent(new URL(route.request().url()).pathname)).replace(/^\/+/, "")
    const file = extname(path) === "" || path.startsWith("..") ? "index.html" : path
    try {
      const body = await readFile(join(DIST_AIR, file))
      await route.fulfill({ status: 200, body, contentType: CONTENT_TYPES[extname(file)] ?? "application/octet-stream" })
    } catch {
      await route.fulfill({ status: 404, body: `No ${file} in dist-air` })
    }
  })
}

/** What the host page offers a test (`window.__airHost` of `host-page.ts`), each read inside the page */
interface AirHost {
  refusals(): Refusal[]
  mirrorLog(): MirrorEntry[]
  heldSubscriptions(): number
  releaseSubscriptions(): void
  closeMirror(key: string): Promise<void>
}

/** The fake IDE of a test: the views it shows, what `brd mcp` asked of it, and the frame of a view */
export class FakeIde {
  constructor(readonly page: Page) {}

  /** The frame of the view `instance` (`main:1`, `settings:1`) */
  frame(instance: string): FrameLocator {
    return this.page.frameLocator(`iframe[data-instance="${instance}"]`)
  }

  views(): Promise<HostView[]> {
    return this.page.evaluate(() => (window as unknown as { __airHost: { views(): HostView[] } }).__airHost.views())
  }

  /** The requests of `brd mcp` to the IDE and the host tools the pages called, in order */
  calls(): Promise<HostCall[]> {
    return this.page.evaluate(() => (window as unknown as { __airHost: { calls(): HostCall[] } }).__airHost.calls())
  }

  /** What the views did with the mirrors, in order: each subscription answered, each unsubscribe, each end of the app */
  mirrorLog(): Promise<MirrorEntry[]> {
    return this.page.evaluate(() => (window as unknown as { __airHost: AirHost }).__airHost.mirrorLog())
  }

  /** The subscriptions that wait before `brd mcp` (`holdSubscriptions` of `openFakeIde`) */
  heldSubscriptions(): Promise<number> {
    return this.page.evaluate(() => (window as unknown as { __airHost: AirHost }).__airHost.heldSubscriptions())
  }

  /** Lets the subscriptions held reach `brd mcp`, and holds no more */
  releaseSubscriptions(): Promise<void> {
    return this.page.evaluate(() => (window as unknown as { __airHost: AirHost }).__airHost.releaseSubscriptions())
  }

  /**
   * Air closes the channel of the mirror `key` (a repository path) for a cause of its own: each view of it gets
   * `x-air-app/subscriptionEnded` with the reason `closed`, and `brd mcp` hears that each instance left the mirror but
   * keeps the session of the repository
   */
  closeMirror(key: string): Promise<void> {
    return this.page.evaluate(it => (window as unknown as { __airHost: AirHost }).__airHost.closeMirror(it), key)
  }

  setTheme(theme: HostContextTheme): Promise<void> {
    return this.page.evaluate(next => (window as unknown as { __airHost: { setTheme(theme: HostContextTheme): void } }).__airHost.setTheme(next), theme)
  }

  /** The title bar of the window of `instance` changes, null for the system one: its frame gets `host-context-changed` */
  setTitleBar(instance: string, titleBar: HostTitleBar | null): Promise<void> {
    return this.page.evaluate(
      ([it, next]) => (window as unknown as { __airHost: { setTitleBar(instance: string, titleBar: HostTitleBar | null): void } }).__airHost.setTitleBar(it, next),
      [instance, titleBar] as const,
    )
  }

  closeView(instance: string): Promise<void> {
    return this.page.evaluate(it => (window as unknown as { __airHost: { close(instance: string): Promise<void> } }).__airHost.close(it), instance)
  }

  /**
   * The IDE opens the view `view` with `params` (the place of the Settings window, `{data: {page: "tools"}}`), and its
   * frame starts (`started`): its instance
   */
  async openView(view: string, params: Record<string, unknown> = {}): Promise<string> {
    const instance = await this.page.evaluate(
      ([it, given]) => (window as unknown as { __airHost: { open(view: string, params: Record<string, unknown>): Promise<string> } }).__airHost.open(it, given),
      [view, params] as const,
    )
    await this.started(instance)
    return instance
  }

  /**
   * The page of the frame of `instance` started: it drew its shell (`sub_window_drawn`, the stage the desktop app counts
   * the content budget of a window from), however long the load of its files and its bootstrap took. What a test waits
   * for before it reads the frame, as the setup of a desktop page waits for its header: only its view is left to come
   */
  started(instance: string): Promise<void> {
    return this.page.evaluate(it => (window as unknown as { __airHost: { started(instance: string): Promise<void> } }).__airHost.started(it), instance)
  }

  /** The IDE hides the place of `instance` (a hidden tool window): `x-air-app/viewHidden`, its frame stays */
  hideView(instance: string): Promise<void> {
    return this.page.evaluate(it => (window as unknown as { __airHost: { hide(instance: string): Promise<void> } }).__airHost.hide(it), instance)
  }

  /** A click on the action `index` of the last notification brd asked for: the IDE runs its `run` */
  runNotificationAction(index = 0): Promise<unknown> {
    return this.page.evaluate(it => (window as unknown as { __airHost: { runNotificationAction(index: number): Promise<unknown> } }).__airHost.runNotificationAction(it), index)
  }

  /** A run of an action of the app file (its menu item, its shortcut): the IDE calls its tool with the origin action */
  runAction(action: string, tool: string): Promise<unknown> {
    return this.page.evaluate(([it, name]) => (window as unknown as { __airHost: { runAction(action: string, tool: string): Promise<unknown> } }).__airHost.runAction(it, name), [
      action,
      tool,
    ] as const)
  }
}

/**
 * Opens the fake IDE on the fixture repository `repoId` at `repositoryPath` with the main view: the host page is a page
 * of the test server's origin, so its WebSocket to the app link is a loopback one, and each frame loads the Air build.
 * `roots` are the Git roots of the project, the repository alone by default; an open again is a next start of the
 * project, a new connection of `brd mcp` on the same settings. With `holdSubscriptions`, the subscriptions of the views
 * wait before `brd mcp` until `releaseSubscriptions`
 */
export async function openFakeIde(
  page: Page,
  {
    repoId,
    repositoryPath,
    roots,
    theme = IDE_THEMES.light,
    appUrl = appLinkUrl(repoId),
    holdSubscriptions,
  }: { repoId: string; repositoryPath: string; roots?: readonly string[]; theme?: HostContextTheme; appUrl?: string; holdSubscriptions?: boolean },
): Promise<FakeIde> {
  await serveAppFiles(page)
  // a document of the server's origin, its content the host page's
  await page.goto(`${TEST_SERVER_URL}/health`)
  const config: AirHostConfig = {
    appUrl,
    appOrigin: APP_ORIGIN,
    repositoryPath,
    ...(roots !== undefined && { roots }),
    theme,
    ...(holdSubscriptions !== undefined && { holdSubscriptions }),
  }
  await page.setContent(`<!doctype html><html><head><title>Fake IDE</title></head><body style="margin: 0"></body></html>`)
  await page.evaluate(value => {
    ;(window as unknown as { __airHostConfig: AirHostConfig }).__airHostConfig = value
  }, config)
  await page.addScriptTag({ content: hostPageScript() })
  await page.evaluate(async () => {
    const host = (window as unknown as { __airHost: { ready: Promise<void>; open(view: string): Promise<string> } }).__airHost
    await host.ready
    await host.open("main")
  })
  const ide = new FakeIde(page)
  // the frame of the main view started: its page drew its shell
  await ide.started("main:1")
  return ide
}

/**
 * The IDE closes, as at the end of a test, before the repositories it shows go: the calls of its views that the rules of
 * the page connection of Air refused (`-32011`, none for a page that keeps them), then the page closes with its app link,
 * so `brd mcp` ends its connection and no session that closes after it ends a mirror a view still shows
 */
export async function closeFakeIde(page: Page): Promise<Refusal[]> {
  const refusals = page.isClosed() ? [] : await page.evaluate(() => (window as unknown as { __airHost?: { refusals(): Refusal[] } }).__airHost?.refusals() ?? []).catch(() => [])
  await page.close()
  return refusals
}
