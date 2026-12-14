/**
 * The start of the page of a view of the IDE (`src/air-main.ts`): `ui/initialize` on the frame link with the extension
 * `x-air-app`, the theme of the host context, `bd_bootstrap` of the view with the title bar of its place, the globals of
 * its init script and the internals of Tauri; then the usual main runs on the path of the page of the view, and `ui/notifications/initialized`
 * follows once the page listens (`whenPageStarted`)
 */
import { whenPageStarted } from "@/lib/page-start"
import { setLookHost } from "@/lib/theme"
import { applyBootstrap, pagePathOf } from "@/platform/air/bootstrap"
import type { Bootstrap } from "@/platform/air/bootstrap"
import { FrameLink, parentEndpoint } from "@/platform/air/frame-link"
import type { FrameEndpoint } from "@/platform/air/frame-link"
import { AirPage, BD_BOOTSTRAP } from "@/platform/air/shim"
import type { AirViewContext } from "@/platform/air/shim"
import { AirTheme } from "@/platform/air/theme"
import type { HostTheme } from "@/platform/air/theme"
import type { PageCommand } from "@/platform/tauri-page"

/** The version of MCP Apps (SEP-1865) the page speaks, and of the extension of Air */
export const MCP_APPS_VERSION = "2026-01-26"
export const X_AIR_APP_VERSION = "1.1.0"

/** The commands of app-api (`crates/app-api/commands.json`): which argument of a command gets its events */
const PAGE_COMMANDS = Object.values(import.meta.glob<PageCommand[]>("/crates/app-api/commands.json", { eager: true, import: "default" }))[0] ?? []

/** The answer of `ui/initialize` the page reads */
interface InitializeResult {
  readonly hostContext?: HostTheme & { readonly "x-air-app"?: AirViewContext }
}

/** Starts the page of the view the host names on `target`; resolves once the page may run its main */
export async function startAirPage(target: Window, endpoint: FrameEndpoint = parentEndpoint(target)): Promise<AirPage> {
  // before the main of the page: its first render has the IDE look (`shownLook`)
  setLookHost("ide")
  const link = new FrameLink(endpoint)
  const theme = new AirTheme(target)
  let page: AirPage | null = null
  // a change of `x-air-app` names all of it: a title bar that it leaves out is `native`
  link.on("ui/notifications/host-context-changed", params => {
    theme.apply(params as HostTheme)
    const context = params["x-air-app"] as AirViewContext | undefined
    if (context !== undefined) {
      page?.setTitleBar(context.titleBar)
    }
  })
  const initialized = await link.request<InitializeResult>("ui/initialize", {
    protocolVersion: MCP_APPS_VERSION,
    appInfo: { name: "branch-deck", version: X_AIR_APP_VERSION },
    appCapabilities: { experimental: { "x-air-app": { version: X_AIR_APP_VERSION } } },
  })
  const context = initialized.hostContext?.["x-air-app"]
  if (context === undefined) {
    throw new Error("The host serves no x-air-app: Branch Deck runs only in a view of the IDE")
  }
  theme.apply(initialized.hostContext ?? {})
  // the IDE holds the events of the view until the page listens: `initialized` once the first render of the page ran its
  // effects, after the listens they asked for (a task later)
  whenPageStarted(() => setTimeout(() => link.notify("ui/notifications/initialized"), 0))

  page = new AirPage(link, context, PAGE_COMMANDS)
  // brd answers an overlay title bar only for a place whose row is in the title bar of the IDE
  const bootstrap = await page.callTool(BD_BOOTSTRAP, { view: context.view, ...(context.titleBar !== undefined && { titleBar: context.titleBar }) })
  if (bootstrap.isError === true) {
    throw new Error(`Cannot start the view ${context.view}: ${JSON.stringify(bootstrap.structuredContent?.error ?? bootstrap.content)}`)
  }
  applyBootstrap(target, (bootstrap.structuredContent ?? {}) as Bootstrap)
  page.install(target)
  // the router reads the page of the window from its path (`loadWindowPage`)
  const path = pagePathOf(context.view)
  if (target.location.pathname !== path) {
    target.history.replaceState(target.history.state, "", `${path}${target.location.search}${target.location.hash}`)
  }
  return page
}
