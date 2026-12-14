import { applyHtmlKit } from "@/lib/html-kit"

/**
 * The theme of every window (Settings → Appearance → Theme): the system's, Light or Dark. The page shows the tokens of
 * `src/index.css` and `html-kit.js` by `data-theme` on the root (docs/design/ui-theme.md, "Dark mode"), the window its
 * frame by the theme of Tauri
 */
export const THEMES = ["system", "light", "dark"] as const

export type Theme = (typeof THEMES)[number]

export type ShownTheme = "light" | "dark"

/** What a window shows of the setting, the system's dark appearance given */
export function shownTheme(theme: Theme, systemDark: boolean): ShownTheme {
  if (theme === "system") {
    return systemDark ? "dark" : "light"
  }
  return theme
}

/** The tokens of the theme on the root of the page, the active `html-kit.js` sheet, and the colour scheme of its scroll bars and form controls */
export function showTheme(root: HTMLElement, theme: ShownTheme): void {
  root.dataset.theme = theme
  root.style.colorScheme = theme
  applyHtmlKit(root.ownerDocument, theme === "dark")
}

/**
 * The look of every window (Settings → Appearance → Look): its density and surfaces, by `data-look` on the root
 * (docs/design/ui-theme.md, "Looks"). Default is the look of the host, Classic the roomy look of the app, IDE the
 * compact look of IntelliJ; the colours stay the theme's
 */
export const LOOKS = ["auto", "classic", "ide"] as const

export type Look = (typeof LOOKS)[number]

export type ShownLook = Exclude<Look, "auto">

/** Where the page runs: a window of the app, or a view of the IDE (`src/platform/air/start.ts`) */
export type LookHost = "app" | "ide"

/** What Default shows in a window of the app: the classic look; a view of the IDE shows the IDE look (`shownLook`) */
const APP_DEFAULT_LOOK: ShownLook = "classic"

let lookHost: LookHost = "app"

/** The page is a view of the IDE: it reports so before the main of the page runs, so the first render has its look */
export function setLookHost(host: LookHost): void {
  lookHost = host
}

/** The host of the page, as `setLookHost` reported it */
export function currentLookHost(): LookHost {
  return lookHost
}

/** What a page shows of the setting: a view of the IDE always the IDE look, so it is one surface with the IDE around it */
export function shownLook(look: Look, host: LookHost): ShownLook {
  if (host === "ide") {
    return "ide"
  }
  return look === "auto" ? APP_DEFAULT_LOOK : look
}

/** The look on the root of the page: the tokens of `src/index.css` and the `ide:` variant read `data-look` */
export function showLook(root: HTMLElement, look: ShownLook): void {
  root.dataset.look = look
}
