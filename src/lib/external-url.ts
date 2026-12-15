import { openUrl } from "@tauri-apps/plugin-opener"
import { notifyError } from "@/lib/errors"

/** Opens a URL in the browser, reporting what could not be opened */
export function openExternalUrl(url: string, subject: string): void {
  openUrl(url).catch((error: unknown) => notifyError(`Cannot open ${subject}`, error))
}
