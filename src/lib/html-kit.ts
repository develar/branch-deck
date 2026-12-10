import { htmlKitCss } from "@/platform/air/vendor/html-kit.js"

const LAYER_DECLARATION = "@layer properties, theme, base, air-kit, components, utilities;"
const KIT_ATTR = "data-air-kit"
const MEDIA_ON = "all"
const MEDIA_OFF = "not all"

const cssByMode: Record<"light" | "dark", string> = {
  light: `${LAYER_DECLARATION}\n@layer air-kit {\n${htmlKitCss(false)}\n}`,
  dark: `${LAYER_DECLARATION}\n@layer air-kit {\n${htmlKitCss(true)}\n}`,
}

/**
 * Mounts the vendored Air `html-kit.js` stylesheets (light and dark) into `doc.head` once, inside `@layer air-kit`
 * (between Tailwind's `base` preflight and `components`/`utilities`), and activates the sheet for `dark` by toggling
 * `media` (`all` vs `not all`) with no CSS reparsing.
 */
export function applyHtmlKit(doc: Document | null | undefined, dark: boolean): void {
  if (doc === null || doc === undefined) {
    return
  }
  const head = doc.head
  if (head === null) {
    return
  }
  const activeMode = dark ? "dark" : "light"
  for (const mode of ["light", "dark"] as const) {
    let style = head.querySelector<HTMLStyleElement>(`style[${KIT_ATTR}="${mode}"]`)
    if (style === null) {
      style = doc.createElement("style")
      style.setAttribute(KIT_ATTR, mode)
      style.textContent = cssByMode[mode]
      head.append(style)
    }
    const nextMedia = mode === activeMode ? MEDIA_ON : MEDIA_OFF
    if (style.media !== nextMedia) {
      style.media = nextMedia
    }
  }
}
