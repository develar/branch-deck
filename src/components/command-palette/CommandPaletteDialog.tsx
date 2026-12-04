import type { RefObject } from "react"
import { Combobox as ComboboxPrimitive } from "@base-ui/react/combobox"
import { Combobox, ComboboxCollection, ComboboxEmpty, ComboboxGroup, ComboboxInput, ComboboxItem, ComboboxLabel, ComboboxList } from "@/components/ui/combobox"
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog"
import { Kbd, KbdGroup } from "@/components/ui/kbd"
import { openActivityInWindow } from "@/hooks/useActivityPanel"
import { useBranchMenu } from "@/hooks/useBranchContextActions"
import { useSyncAvailability } from "@/hooks/useSyncAvailability"
import { openActivity } from "@/lib/activity-window"
import { paletteCommands, paletteGroups } from "@/lib/command-palette"
import type { PaletteCommand, PaletteCommandGroup } from "@/lib/command-palette"
import { kbdLabel } from "@/lib/menu"
import { hasFolderDialog, updatesItself } from "@/lib/title-bar"
import { unattendedModeItem } from "@/lib/unattended"
import { useBranchSync } from "@/stores/branch-sync"
import { requestReveal, selectBranches } from "@/stores/commit-move"
import { openDiskUsageDialog } from "@/stores/disk-usage-dialog"
import { MAIN_VIEWS, showMainView } from "@/stores/main-view"
import { browseRepository, useSelectedProjectPath } from "@/stores/repository"
import { requestLinkFieldFocus } from "@/stores/reviews"
import { useAppSettings } from "@/stores/settings/appSettings"

/** Expands the row of a branch an action of the palette shows the commits of (Amend Changes…, Unapply…) */
function expandRow(name: string, expanded: boolean): void {
  if (expanded) {
    requestReveal({ branchName: name, commitIds: [] })
  }
}

/**
 * Shows the branch: its row expanded, scrolled into view and focused (`requestReveal`), also a row a collapsed stack or
 * the filter hid, which the reveal renders first; selected, so its keys work
 */
function goToBranch(name: string): void {
  requestReveal({ branchName: name, commitIds: [], focus: true })
  selectBranches(name, "only", [])
}

export interface CommandPaletteDialogProps {
  open: boolean
  onOpenChange: (open: boolean) => void
  /** What the search holds: a command that starts with it comes first (`paletteGroups`) */
  text: string
  onTextChange: (text: string) => void
  /** The branch at hand when the palette opened, whose menu the palette lists while it shows */
  actionBranch: string | null
  /** The element focused before the palette */
  focusBeforeRef: RefObject<HTMLElement | null>
  /** The command chosen in the palette, run once it closed */
  chosenRef: RefObject<PaletteCommand | null>
}

/**
 * The dialog of the command palette (`CommandPalette`, openspec/specs/repository/command-palette/spec.md), a chunk of its
 * own: the search over the views, Activity, the commands of the app, the actions of the branch at hand and the branches
 * of the table. A command runs once the palette closed and gave the focus back where it was, so what the command
 * focuses (a row, the Activity panel) keeps it; Escape closes it with nothing run.
 */
export function CommandPaletteDialog({ open, onOpenChange, text, onTextChange, actionBranch, focusBeforeRef, chosenRef }: CommandPaletteDialogProps) {
  const { startsWith } = ComboboxPrimitive.useFilter()
  const sync = useSyncAvailability()
  const autoSyncOnFocus = useAppSettings(state => state.autoSyncOnFocus)
  const unattended = useAppSettings(state => state.unattended)
  const branches = useBranchSync(state => state.branchOrder)
  // the repository selector waits for a sync to end, its folder button too
  const isSyncing = useBranchSync(state => state.isSyncing)
  // the menu of the branch at hand as the stores have it while the palette shows; none while it is closed, as it lists
  // nothing then: the menu of the branch of the last open was built again on every change of a store, beside the menus
  // of that branch the user opened later
  const branchGroups = useBranchMenu(open && actionBranch !== null ? actionBranch : "", expandRow)

  // focuses the element focused before itself, not its first tabbable one the default would take (a row is focusable,
  // not tabbable); false without it
  const restoreFocus = (): boolean => {
    const before = focusBeforeRef.current
    if (before?.isConnected !== true) {
      return false
    }
    before.focus({ preventScroll: true })
    return true
  }

  const repositoryPath = useSelectedProjectPath()
  const commands = open
    ? paletteCommands({
        views: MAIN_VIEWS,
        showView: entry => showMainView(entry.view),
        menu: { sync, autoSyncOnFocus, unattended, updates: updatesItself },
        branches,
        toggleActivityPanel: () => openActivity(),
        openActivityWindow: () => openActivityInWindow(null),
        goToBranch,
        branchMenu: actionBranch === null || branchGroups === null ? null : { name: actionBranch, groups: branchGroups },
        addPullRequestByLink: () => {
          requestLinkFieldFocus()
          showMainView("reviews")
        },
        ...(repositoryPath !== undefined && repositoryPath !== "" && { showDiskUsage: () => openDiskUsageDialog(repositoryPath) }),
        ...(hasFolderDialog && { openRepository: { reason: isSyncing ? "Wait for the sync to finish" : null, run: () => void browseRepository() } }),
        unattended: unattendedModeItem(unattended),
      })
    : []
  const groups = paletteGroups(commands, text, startsWith)

  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      onOpenChangeComplete={isOpen => {
        const command = chosenRef.current
        if (isOpen || command === null) {
          return
        }
        // the choice stays until the next open: the focus of the close (`finalFocus`) is decided after this
        restoreFocus()
        command.run()
      }}
    >
      <DialogContent
        showCloseButton={false}
        className="top-[20%] translate-y-0 gap-0 p-0 sm:max-w-lg"
        // a chosen command decides where the focus goes; closed without one, the focus goes back where it was
        finalFocus={() => chosenRef.current === null && !restoreFocus()}
        data-testid="command-palette"
      >
        <DialogTitle className="sr-only">Command Palette</DialogTitle>
        <Combobox<PaletteCommand>
          inline
          open={open}
          autoHighlight
          items={groups}
          value={null}
          itemToStringLabel={command => command.label}
          onInputValueChange={onTextChange}
          onValueChange={command => {
            if (command !== null && command.disabled !== true) {
              chosenRef.current = command
              onOpenChange(false)
            }
          }}
        >
          <ComboboxInput showTrigger={false} placeholder="Type a command or a branch" aria-label="Command or branch" className="m-2 h-8" />
          <ComboboxEmpty>No command or branch matches</ComboboxEmpty>
          {/* as high as the window lets it below the search, so the views, Activity and the commands show before a branch */}
          <ComboboxList className="max-h-[min(36rem,calc(80dvh-4rem))] border-t border-border">
            {(group: PaletteCommandGroup) => (
              <ComboboxGroup key={group.value} items={group.items}>
                <ComboboxLabel>{group.value === "Branch" && actionBranch !== null ? actionBranch : group.value}</ComboboxLabel>
                <ComboboxCollection>
                  {(command: PaletteCommand) => (
                    <ComboboxItem key={command.id} value={command} disabled={command.disabled} className="pr-2" data-command-id={command.id}>
                      {command.icon !== undefined && <command.icon />}
                      <span className="truncate">{command.label}</span>
                      {command.description !== undefined && <span className="truncate text-xs text-muted-foreground">{command.description}</span>}
                      {command.kbds !== undefined && (
                        <KbdGroup className="ml-auto">
                          {command.kbds.map(kbd => (
                            <Kbd key={kbd}>{kbdLabel(kbd)}</Kbd>
                          ))}
                        </KbdGroup>
                      )}
                    </ComboboxItem>
                  )}
                </ComboboxCollection>
              </ComboboxGroup>
            )}
          </ComboboxList>
        </Combobox>
      </DialogContent>
    </Dialog>
  )
}
