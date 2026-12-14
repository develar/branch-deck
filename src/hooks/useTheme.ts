import { useEffect } from "react"
import { getCurrentWindow } from "@tauri-apps/api/window"
import { logError } from "@/lib/errors"
import { currentLookHost, showLook, shownLook, showTheme, shownTheme } from "@/lib/theme"
import type { Look, ShownLook, Theme } from "@/lib/theme"
import { appSettingsStore, useAppSettings } from "@/stores/settings/appSettings"

const SYSTEM_DARK = "(prefers-color-scheme: dark)"

/** The theme of the window's frame: it was built following the system, so it changes only once the setting differs */
let windowTheme: Theme = "system"

function show(theme: Theme): void {
  showTheme(document.documentElement, shownTheme(theme, matchMedia(SYSTEM_DARK).matches))
}

function showLookOf(look: Look): void {
  showLook(document.documentElement, shownLook(look, currentLookHost()))
}

// before the first render, from the snapshot the page starts from: no frame of the other theme or look
if (typeof document !== "undefined") {
  const { theme, look } = appSettingsStore.getState()
  show(theme)
  showLookOf(look)
}

/**
 * The look this window shows (`data-look` of its root): for a structure the tokens and the `ide:` variant cannot swap
 * (a bar that takes the place of the column heads in the classic look, which the IDE look hides)
 */
export function useShownLook(): ShownLook {
  return shownLook(
    useAppSettings(state => state.look),
    currentLookHost(),
  )
}

/**
 * The delay of a text tooltip on a status of a row (its words, a dot, a wait): the 300 ms of a hover popover in the
 * classic look, where a plain tooltip opens at once; undefined in the IDE look, whose tooltips all wait its 500 ms
 */
export function useRowTooltipDelay(): number | undefined {
  return useShownLook() === "ide" ? undefined : 300
}

/**
 * The theme and the look of Settings → Appearance in this window: the tokens of the page (`data-theme`), following the
 * system while the setting is System, the frame of the window (the theme of Tauri, which a sub-window's background reads
 * too), and the look of the page (`data-look`), always the IDE's in a view of the IDE
 */
export function useTheme(): void {
  const theme = useAppSettings(state => state.theme)
  const look = useAppSettings(state => state.look)
  useEffect(() => showLookOf(look), [look])
  useEffect(() => {
    show(theme)
    const media = matchMedia(SYSTEM_DARK)
    const follow = () => show(theme)
    media.addEventListener("change", follow)
    if (theme !== windowTheme) {
      windowTheme = theme
      getCurrentWindow()
        .setTheme(theme === "system" ? null : theme)
        .catch((error: unknown) => logError("Cannot set the theme of the window", error))
    }
    return () => media.removeEventListener("change", follow)
  }, [theme])
}
