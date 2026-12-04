import { useRef, useState } from "react"
import { flushSync } from "react-dom"
import { getCurrentWindow } from "@tauri-apps/api/window"
import { useAppCommand } from "@/hooks/useAppCommand"
import type { PaletteCommand } from "@/lib/command-palette"
import { logError, notifyError } from "@/lib/errors"
import { getSelectedBranches } from "@/stores/commit-move"

/** The chunk of the dialog of the palette (`CommandPaletteDialog`) */
type DialogModule = typeof import("@/components/command-palette/CommandPaletteDialog")

/** Loads the chunk of the dialog, at the first open */
function loadDialog(): Promise<DialogModule> {
  return import("@/components/command-palette/CommandPaletteDialog")
}

/** The branch the actions of the palette act on: the one whose row has the focus, else the one branch selected */
function branchAtHand(focused: HTMLElement | null): string | null {
  const row = focused?.closest<HTMLElement>("tr[data-row-id]")?.dataset.rowId
  if (row !== undefined) {
    return row
  }
  const selected = getSelectedBranches()
  return selected.length === 1 ? selected[0]! : null
}

/**
 * The command palette of the main window (openspec/specs/repository/command-palette/spec.md): ⌘K (View → Command Palette…, the
 * app command `open_command_palette`) opens a dialog with a search over the views, Activity, the commands of the app,
 * the actions of the branch whose row has the focus (its menu, as Rust decides the actions) and the branches of the
 * table (`CommandPaletteDialog`). The command and the state of an open are in the start of the window; the dialog, with
 * Base UI's Combobox the biggest part, is a chunk the first open loads (docs/design/rendering-performance.md, "Loading").
 */
export function CommandPalette() {
  const [dialog, setDialog] = useState<DialogModule | null>(null)
  const [open, setOpen] = useState(false)
  // what the search holds
  const [text, setText] = useState("")
  // the branch at hand when the palette opened
  const [actionBranch, setActionBranch] = useState<string | null>(null)
  // the element focused before the palette, and the command chosen in it
  const focusBefore = useRef<HTMLElement | null>(null)
  const chosen = useRef<PaletteCommand | null>(null)
  // the first open waits for its chunk: another ⌘K meanwhile opens nothing more
  const loading = useRef(false)

  // ⌘K of every window comes here (the native menu sends it to the main window): the window comes to the front
  useAppCommand("open_command_palette", () => {
    getCurrentWindow()
      .setFocus()
      .catch((error: unknown) => logError("Cannot focus the main window", error))
    if (open || loading.current) {
      return
    }
    focusBefore.current = document.activeElement instanceof HTMLElement ? document.activeElement : null
    chosen.current = null
    setActionBranch(branchAtHand(focusBefore.current))
    setText("")
    if (dialog !== null) {
      setOpen(true)
      return
    }
    loading.current = true
    loadDialog().then(
      module => {
        loading.current = false
        // mounted closed, then opened: a dialog that mounts open skips its enter animation
        flushSync(() => setDialog(module))
        setOpen(true)
      },
      (error: unknown) => {
        loading.current = false
        notifyError("Cannot open the command palette", error)
      },
    )
  })

  return (
    dialog !== null && (
      <dialog.CommandPaletteDialog
        open={open}
        onOpenChange={setOpen}
        text={text}
        onTextChange={setText}
        actionBranch={actionBranch}
        focusBeforeRef={focusBefore}
        chosenRef={chosen}
      />
    )
  )
}
