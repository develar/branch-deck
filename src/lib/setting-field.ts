import type { KeyboardEvent } from "react"

/**
 * The keys of a field of Settings that saves on Enter, when it is left and when the window closes, never on a key: Enter
 * saves; Escape closes the window as everywhere in it, which saves valid typing first (`saveBeforeClose`), so typing is
 * never lost to the key the footer names; typing the backend would refuse (`invalid`) keeps the window open instead,
 * with what is wrong said under the field
 */
export function onSettingFieldKey(event: KeyboardEvent<HTMLInputElement>, save: () => void, invalid: boolean): void {
  if (event.key === "Enter") {
    event.preventDefault()
    save()
  } else if (event.key === "Escape" && invalid) {
    event.preventDefault()
    event.stopPropagation()
  }
}
