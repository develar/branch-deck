import { applyHtmlKit } from "@/lib/html-kit"

/**
 * The theme of the IDE in the page (docs/design/ide-embedding.md, "Implementation notes"): the host context of MCP Apps
 * names the theme (`light`, `dark`), the style variables of SEP-1865 (`styles.variables`), and the Air extension
 * variables (`com.jetbrains.air/variables`). The page mounts `html-kit.js` inside `@layer air-kit` and writes the
 * standard variables (except `--font-sans` and `--font-mono`, since the page bundles InterVariable and JetBrains Mono)
 * and the Air extension variables onto the root so `html-kit.js` reads live IDE tokens directly. It also keeps
 * `--air-host-<name>` for its own semantic tokens (`src/index.css`) while the page shows the theme of the IDE. The
 * `styles.variables` and `com.jetbrains.air/variables` of a context are the whole sets of the host: a variable that a
 * later set lacks leaves the root, and its token is the page's again. So the field `styles` of the app file (`neutral`
 * without the status tones, `none` without any variable) selects the tokens that stay the page's. The theme setting
 * System follows the IDE: the page's query of the system's dark appearance answers the theme of the host, and tells its
 * change as the system's would.
 */

/** The key of the Air extension variables in `hostContext` (`--air-control-bg`, `--air-selection-bg`, etc.) */
export const AIR_VARIABLES_KEY = "com.jetbrains.air/variables"

/** Standard variables the page keeps from its own bundled faces (`InterVariable`, `JetBrains Mono Variable`) */
const PAGE_OWNED_VARIABLES: ReadonlySet<string> = new Set(["--font-sans", "--font-mono"])

/** The part of the host context of MCP Apps the theme reads */
export interface HostTheme {
  readonly theme?: "light" | "dark"
  readonly styles?: { readonly variables?: Readonly<Record<string, string | undefined>> }
  readonly [AIR_VARIABLES_KEY]?: Readonly<Record<string, string | undefined>>
}

const SYSTEM_DARK = "(prefers-color-scheme: dark)"

/** The prefix of a variable of the host on the root of the page */
export const HOST_VARIABLE_PREFIX = "--air-host-"

/** The token of the page, the variable of the host it reads */
const TOKENS: readonly (readonly [string, string])[] = [
  // the canvas is the background of the place of the view (the tool window, the editor tab), so the page is one surface
  // with the place; the raised surfaces use the IDE's second background, which is lighter than the first in both themes
  ["--canvas", "--color-background-primary"],
  ["--background", "--color-background-secondary"],
  ["--foreground", "--color-text-primary"],
  ["--card", "--color-background-secondary"],
  ["--card-foreground", "--color-text-primary"],
  ["--popover", "--color-background-secondary"],
  ["--popover-foreground", "--color-text-primary"],
  ["--muted-foreground", "--color-text-secondary"],
  ["--destructive", "--color-text-danger"],
  ["--success", "--color-text-success"],
  ["--warning", "--color-text-warning"],
  // the separator of the page, as `separatorColor` of the desktop app; the border of a control is the field's
  ["--border", "--color-border-tertiary"],
  ["--input", "--color-border-primary"],
  ["--ring", "--color-ring-primary"],
  // the radius of the page is its `lg` step (`--radius-lg: var(--radius)` of `src/index.css`)
  ["--radius", "--border-radius-lg"],
]

/**
 * The tokens over the variables the host gave, while the page shows the theme the host names (`data-air-theme`); a
 * token whose variable the host lacks keeps the page's
 */
function stylesheet(given: ReadonlySet<string>): string {
  const declarations = TOKENS.filter(([, variable]) => given.has(variable)).map(([token, variable]) => `  ${token}: var(${HOST_VARIABLE_PREFIX}${variable.slice(2)});`)
  return `:root[data-air-theme="light"][data-theme="light"], :root[data-air-theme="dark"][data-theme="dark"] {\n${declarations.join("\n")}\n}`
}

/** The property of the root that holds the variable `name` of the host */
function hostProperty(name: string): string {
  return `${HOST_VARIABLE_PREFIX}${name.replace(/^--/, "")}`
}

/** Non-empty entries of a host variable map */
function nonEmptyVariables(raw: Readonly<Record<string, string | undefined>> | undefined): Map<string, string> {
  return new Map(Object.entries(raw ?? {}).filter((entry): entry is [string, string] => entry[1] !== undefined && entry[1] !== ""))
}

/** The theme of the host on the root of a page and the query of the system's appearance that answers it */
export class AirTheme {
  private dark = false
  private readonly listeners = new Set<(event: MediaQueryListEvent) => void>()
  private readonly given = new Set<string>()
  private readonly givenAir = new Set<string>()
  private readonly style: HTMLStyleElement

  constructor(private readonly target: Window) {
    applyHtmlKit(target.document, false)
    this.style = target.document.createElement("style")
    this.style.dataset.air = "theme"
    target.document.head.append(this.style)
    this.answerSystemQuery()
  }

  /**
   * Applies a host context, the first one or a change of it (`ui/notifications/host-context-changed`): a change without
   * `styles` keeps the standard variables, one with `styles` sets its variables and removes those of the host it lacks.
   * The same applies to `com.jetbrains.air/variables`. The empty value is no value: Air sends it for each variable that
   * a change removes.
   */
  apply(context: HostTheme): void {
    const root = this.target.document.documentElement
    if (context.styles !== undefined) {
      const variables = nonEmptyVariables(context.styles.variables)
      for (const name of this.given) {
        if (!variables.has(name)) {
          root.style.removeProperty(hostProperty(name))
          if (!PAGE_OWNED_VARIABLES.has(name)) {
            root.style.removeProperty(name)
          }
        }
      }
      this.given.clear()
      for (const [name, value] of variables) {
        root.style.setProperty(hostProperty(name), value)
        if (!PAGE_OWNED_VARIABLES.has(name)) {
          root.style.setProperty(name, value)
        }
        this.given.add(name)
      }
    }
    if (context[AIR_VARIABLES_KEY] !== undefined) {
      const airVariables = nonEmptyVariables(context[AIR_VARIABLES_KEY])
      for (const name of this.givenAir) {
        if (!airVariables.has(name)) {
          root.style.removeProperty(name)
        }
      }
      this.givenAir.clear()
      for (const [name, value] of airVariables) {
        if (name.startsWith("--")) {
          root.style.setProperty(name, value)
          this.givenAir.add(name)
        }
      }
    }
    this.style.textContent = stylesheet(this.given)
    if (context.theme === undefined) {
      return
    }
    root.dataset.airTheme = context.theme
    const dark = context.theme === "dark"
    applyHtmlKit(this.target.document, dark)
    if (dark !== this.dark) {
      this.dark = dark
      for (const listener of this.listeners) {
        listener({ matches: dark, media: SYSTEM_DARK } as MediaQueryListEvent)
      }
    }
  }

  /** `matchMedia` of the system's dark appearance answers the theme of the IDE; every other query is the browser's */
  private answerSystemQuery(): void {
    const matchMedia = this.target.matchMedia.bind(this.target)
    const isDark = () => this.dark
    const listeners = this.listeners
    this.target.matchMedia = (query: string): MediaQueryList => {
      if (query.replace(/\s+/g, " ").trim() !== SYSTEM_DARK) {
        return matchMedia(query)
      }
      const list = {
        get matches() {
          return isDark()
        },
        media: SYSTEM_DARK,
        onchange: null,
        addEventListener: (_type: string, listener: (event: MediaQueryListEvent) => void) => listeners.add(listener),
        removeEventListener: (_type: string, listener: (event: MediaQueryListEvent) => void) => listeners.delete(listener),
        addListener: (listener: (event: MediaQueryListEvent) => void) => listeners.add(listener),
        removeListener: (listener: (event: MediaQueryListEvent) => void) => listeners.delete(listener),
        dispatchEvent: () => false,
      } as unknown as MediaQueryList
      return list
    }
  }
}
