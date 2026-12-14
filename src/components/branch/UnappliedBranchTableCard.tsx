import { memo, useEffect } from "react"
import type { ComponentType } from "react"
import { cn } from "cn"
import { BranchNameCell } from "@/components/branch/BranchNameCell"
import { BranchRowElement } from "@/components/branch/BranchRowElement"
import { KeptBranchActionsCell, KeptBranchCommits, KeptBranchRowParts, KeptBranchTable } from "@/components/branch/KeptBranchCommits"
import { CollapsibleCard } from "@/components/shared/CollapsibleCard"
import { ContextMenuItems } from "@/components/shared/ContextMenuItems"
import { DropdownMenuItems } from "@/components/shared/DropdownMenuItems"
import { HelpPopover } from "@/components/shared/HelpPopover"
import { SectionCardHeader } from "@/components/shared/SectionCardHeader"
import { useKeptBranchMenu } from "@/hooks/useKeptBranchMenu"
import { useRowExpansion } from "@/hooks/useRowExpansion"
import { useRowBusy } from "@/hooks/useRowOperation"
import { formatCommitCount } from "@/lib/commit"
import { deleteKeptBranch } from "@/lib/git/delete-kept-branch"
import type { MenuItemGroups } from "@/lib/menu"
import { EXPAND_MOTION } from "@/lib/popup-motion"
import { getPushColor } from "@/lib/push-summary"
import { keptReviewOpener, openKeptReviewWindow } from "@/lib/review-window"
import type { UIColor } from "@/lib/ui-types"
import { statusDotClassName } from "@/lib/ui-types"
import { useSurfaceBusy } from "@/stores/indicators"
import { inlineSurface, useActiveInlineForRow, withRowProgress } from "@/stores/inline-row-action"
import type { UnappliedBranch } from "@/stores/unapplied-branches"
import { getUnappliedBranch, loadUnappliedCommits, useUnappliedBranch, useUnappliedBranchOrder } from "@/stores/unapplied-branches"

const columnCount = 3

/** The column of the unapplied table between the name and the actions */
const UNAPPLIED_COLUMNS = ["Remote"] as const

/**
 * The Unapplied card, after the branch table and the Parked card, before the archived branches: the branches an unapply
 * kept ([Unapply Branch](../../../openspec/specs/branch/unapply/spec.md)). Their commits are not in HEAD, so they land nothing:
 * no robot, no move of the user, no row of the branch table. A row pushes its branch under its own name, so the remote
 * keeps a copy, reapplies it onto HEAD, and deletes it; open by default
 */
export function UnappliedBranchTableCard() {
  const order = useUnappliedBranchOrder()
  const { expandedKeys, toggleExpanded } = useRowExpansion()
  if (order.length === 0) {
    return null
  }
  return (
    <CollapsibleCard
      data-testid="unapplied-branches-card"
      defaultOpen
      header={<SectionCardHeader title="Unapplied" count={order.length} itemSingular="branch" itemPlural="branches" />}
      help={<UnappliedBranchesHelpPopover />}
    >
      <KeptBranchTable
        kind="unapplied"
        names={order}
        onReview={name => void openKeptReviewWindow({ kind: "unapplied", name })}
        columns={UNAPPLIED_COLUMNS}
        menu={name => <UnappliedBranchMenuItems name={name} Items={ContextMenuItems} />}
      >
        {order.map(name => (
          <UnappliedBranchRow key={name} name={name} expanded={expandedKeys.has(name)} onToggleExpanded={toggleExpanded} />
        ))}
      </KeptBranchTable>
    </CollapsibleCard>
  )
}

function UnappliedBranchesHelpPopover() {
  return (
    <HelpPopover title="Unapplied" data-testid="unapplied-branches-help-icon">
      <p>Unapply takes a branch and its files out of your branch; its commits wait here, and no sync archives or deletes them.</p>
      <p>An unapplied branch lands nothing: no Safe Push or Dry Run sends it. A push keeps a copy on the remote under its own name.</p>
      <p>Reapply puts its commits back on top of your branch, with their files and their branch prefix.</p>
    </HelpPopover>
  )
}

interface UnappliedBranchRowProps {
  name: string
  expanded: boolean
  onToggleExpanded: (name: string) => void
}

const UnappliedBranchRow = memo(function UnappliedBranchRow({ name, expanded, onToggleExpanded }: UnappliedBranchRowProps) {
  const branch = useUnappliedBranch(name)
  const activeInline = useActiveInlineForRow(name)
  // the delete runs from the form below the row, the push from a menu
  const processing = useSurfaceBusy(inlineSurface(name)) !== null
  const busy = useRowBusy(name)
  const working = processing || busy !== null
  if (branch === undefined) {
    return null
  }
  const toggle = () => onToggleExpanded(name)
  return (
    <>
      <BranchRowElement name={name} rowId={name} expanded={expanded} processing={working} group className="data-[state=open]:bg-open-row" onToggle={toggle}>
        <BranchNameCell name={branch.branch} summary={branch.subject} expanded={expanded} onToggleExpanded={toggle} />
        <td className="hidden w-px px-4 py-(--bd-cell-y) whitespace-nowrap sm:table-cell" data-testid="unapplied-branch-remote">
          {/* as the routine Status of a branch row (`BranchStatusBadge`): muted text with a dot in the push colour */}
          <span className="flex items-center gap-1.5 text-xs text-muted-foreground tabular-nums">
            <span aria-hidden className={cn("size-1.5 shrink-0 rounded-full", statusDotClassName(remoteColor(branch)))} />
            {remoteText(branch)}
          </span>
        </td>
        <KeptBranchActionsCell label={branch.branch} disabled={working} busy={busy} menu={<UnappliedBranchMenuItems name={name} Items={DropdownMenuItems} />} />
      </BranchRowElement>

      <KeptBranchRowParts
        name={name}
        columnCount={columnCount}
        inline={activeInline}
        processing={processing}
        deleteForm="delete-unapplied"
        deleteTitle={`Delete the unapplied branch ${name}`}
        deleteHelpText="This deletes the unapplied branch and its commits; only a copy on the remote keeps them. This cannot be undone."
        onDelete={() => void confirmDelete(name)}
        expanded={expanded && <UnappliedBranchExpanded branch={branch} />}
      />
    </>
  )
})

/** The colour of the push of it, as on a branch row: a first push is `primary` */
function remoteColor(branch: UnappliedBranch): UIColor {
  return branch.remoteStatus === null ? "primary" : (getPushColor(branch) ?? "neutral")
}

/** "not pushed", "up to date", "2 commits to push", "remote differs": what a push of it would do, worded as the Status of a branch row */
function remoteText(branch: UnappliedBranch): string {
  switch (branch.remoteStatus?.action.kind ?? "create") {
    case "create":
      return "not pushed"
    case "upToDate":
      return "up to date"
    case "push":
      return `${formatCommitCount(branch.remoteStatus?.commitsAhead ?? 0)} to push`
    case "force":
      return "remote differs"
  }
}

/** Its commits, loaded on the first expansion */
function UnappliedBranchExpanded({ branch }: { branch: UnappliedBranch }) {
  const { name } = branch
  useEffect(() => {
    void loadUnappliedCommits(name)
  }, [name])
  return (
    <div className={cn("ml-8 flex flex-col gap-2 border-l border-border pr-6", EXPAND_MOTION)}>
      <KeptBranchCommits
        isLoading={branch.isLoadingCommits}
        loadError={branch.loadError}
        commits={branch.commits}
        reviewIn={(hash, path) => openKeptReviewWindow({ kind: "unapplied", name }, { commitId: hash, path })}
      />
    </div>
  )
}

/** The menu of an unapplied row, the same under the right-click (`ContextMenuItems`) and under "⋯" (`DropdownMenuItems`) */
function UnappliedBranchMenuItems({ name, Items }: { name: string; Items: ComponentType<{ groups: MenuItemGroups }> }) {
  return <Items groups={useKeptBranchMenu("unapplied", name, keptReviewOpener("unapplied", name))} />
}

/** Deletes the unapplied branch (`deleteKeptBranch`); the session's patch removes its row, no sync follows */
async function confirmDelete(name: string): Promise<void> {
  const branch = getUnappliedBranch(name)?.branch ?? name
  // the typed name stays after a failure
  await withRowProgress(name, () => deleteKeptBranch("deleteUnapplied", name, branch), { keepFormOnFailure: true })
}
