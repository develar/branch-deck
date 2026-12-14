import { lazy, Suspense, useRef, useState } from "react"
import type { ReactNode } from "react"
import { Spinner } from "@/components/ui/spinner"
import { CommitList } from "@/components/commit/CommitList"
import { InlineRowProgressBar } from "@/components/shared/InlineForm"
import { MoreActionsMenu } from "@/components/shared/MoreActionsMenu"
import { RowActions } from "@/components/shared/RowActions"
import { TableContextMenu, TableMenuBody } from "@/components/shared/TableContextMenu"
import { TableHeader } from "@/components/shared/TableHeader"
import { usePreviewHotkeys } from "@/hooks/usePreviewHotkeys"
import type { Commit } from "@/lib/bindings"
import { copyFocusedBranchRow } from "@/lib/clipboard"
import type { KeptKind } from "@/lib/review-target"
import type { ActiveInline, InlineActionType } from "@/stores/inline-row-action"
import { closeInline, portalTargetIdFor } from "@/stores/inline-row-action"

// the preview pulls in the commit headings and the frame of a preview
const KeptBranchPreviewDialog = lazy(() => import("@/components/branch/KeptBranchPreviewDialog").then(it => ({ default: it.KeptBranchPreviewDialog })))
const InlineDeleteConfirmationInput = lazy(() => import("@/components/branch/InlineDeleteConfirmationInput").then(it => ({ default: it.InlineDeleteConfirmationInput })))

/**
 * The table of a card of kept branches (archived, unapplied), in the rows of the branch table: Branch Name, `columns`
 * (hidden on a narrow window), Actions, their heads shown in the classic look and for screen readers only in the IDE look; one menu for the right-click of its rows, `menu` the items of the row of a name. Space previews a row
 * (`KeptBranchPreviewDialog`), D reviews it, as on a branch row.
 */
export function KeptBranchTable({
  kind,
  names,
  columns,
  menu,
  onReview,
  children,
}: {
  kind: KeptKind
  /** The full names of the rows, in their order: ↑/↓ of the preview step through them */
  names: readonly string[]
  columns: readonly string[]
  menu: (name: string) => ReactNode
  /** D on the focused row: the review of the branch of that full name */
  onReview: (name: string) => void
  children: ReactNode
}) {
  // Space and D on the focused row or the one under the pointer, as on a branch row; a commit of an expanded row is its
  // list's
  const tableRef = useRef<HTMLTableElement>(null)
  const [preview, setPreview] = useState<string | null>(null)
  // loaded on the first use, then kept mounted (the dialog moves the focus only when it opens or closes)
  const [isPreviewLoaded, setPreviewLoaded] = useState(false)
  const openPreview = (name: string) => {
    setPreview(name)
    setPreviewLoaded(true)
  }
  usePreviewHotkeys(tableRef, () => null, { review: onReview, preview: openPreview })
  return (
    <TableContextMenu menu={menu}>
      {/* the rows of the branch table (`bd-branch-rows`): their column heads as those of the branch table (`BranchTableHead`) */}
      <div className="px-(--bd-table-x) py-(--bd-table-y)">
        <table ref={tableRef} className="w-full border-separate border-spacing-0" onKeyDown={copyFocusedBranchRow}>
          <thead className="ide:sr-only">
            <tr>
              <TableHeader className="border-b border-border">Branch Name</TableHeader>
              {columns.map(column => (
                <TableHeader key={column} className="hidden w-px border-b border-border px-4 whitespace-nowrap sm:table-cell">
                  {column}
                </TableHeader>
              ))}
              <TableHeader className="w-px border-b border-border px-4 whitespace-nowrap">Actions</TableHeader>
            </tr>
          </thead>
          <TableMenuBody className="bd-branch-rows">{children}</TableMenuBody>
        </table>
      </div>
      {isPreviewLoaded && (
        <Suspense fallback={null}>
          <KeptBranchPreviewDialog kind={kind} names={names} name={preview} onNameChange={setPreview} onClose={() => setPreview(null)} />
        </Suspense>
      )}
    </TableContextMenu>
  )
}

/** The Actions cell of the row of a kept branch: its "⋯" menu, `menu` the same items as the right-click */
export function KeptBranchActionsCell({ label, disabled, busy = null, menu }: { label: string; disabled: boolean; busy?: string | null; menu: ReactNode }) {
  return (
    <td className="w-px px-4 py-(--bd-cell-y) whitespace-nowrap">
      <RowActions>
        <MoreActionsMenu name={label} disabled={disabled} busy={busy} menu={menu} />
      </RowActions>
    </td>
  )
}

interface KeptBranchRowPartsProps {
  /** The full name of the branch, the key of its row */
  name: string
  columnCount: number
  /** The inline form of the row that is open: its portal row is there */
  inline: ActiveInline | null
  processing: boolean
  /** The inline form of the delete confirmation */
  deleteForm: InlineActionType
  deleteTitle: string
  /** What the delete loses */
  deleteHelpText?: string
  onDelete: () => void
  /** The content below the expanded row; nothing when collapsed */
  expanded: ReactNode
}

/**
 * The rows below the row of a branch kept outside HEAD (archived, unapplied): the portal of its inline form, the delete
 * confirmation (its name typed), and its expansion
 */
export function KeptBranchRowParts({ name, columnCount, inline, processing, deleteForm, deleteTitle, deleteHelpText, onDelete, expanded }: KeptBranchRowPartsProps) {
  return (
    <>
      {inline !== null && (
        <tr>
          <td id={portalTargetIdFor(name)} colSpan={columnCount} className="relative overflow-hidden p-0">
            {processing && <InlineRowProgressBar />}
            {inline?.type === deleteForm && (
              <Suspense fallback={null}>
                <InlineDeleteConfirmationInput key={`delete:${name}`} branchName={name} title={deleteTitle} helpText={deleteHelpText} onSubmit={onDelete} onCancel={closeInline} />
              </Suspense>
            )}
          </td>
        </tr>
      )}
      {expanded !== null && expanded !== false && (
        // as the commits of a row of the branch table
        <tr data-testid="branch-commits-row" data-branch-of={name}>
          <td colSpan={columnCount} className="px-0 py-(--bd-cell-y)">
            {expanded}
          </td>
        </tr>
      )}
    </>
  )
}

interface KeptBranchCommitsProps {
  isLoading: boolean
  loadError: string | undefined
  commits: readonly Commit[] | undefined
  /** D on a commit: the review of the kept branch at that commit */
  reviewIn: (hash: string, path: string | null) => Promise<boolean>
}

/** The commits of a branch kept outside HEAD (archived, unapplied) below its expanded row: loading, an error, the list */
export function KeptBranchCommits({ isLoading, loadError, commits, reviewIn }: KeptBranchCommitsProps) {
  if (isLoading) {
    return (
      <div className="flex items-center gap-2 text-sm text-muted-foreground">
        <Spinner className="size-4" />
        Loading commits…
      </div>
    )
  }
  if (loadError !== undefined && loadError !== "") {
    return <p className="text-sm text-destructive">{`Cannot load the commits: ${loadError}`}</p>
  }
  if (commits !== undefined && commits.length > 0) {
    return <CommitList commits={commits} variant="compact" showFileCount={false} reviewIn={reviewIn} />
  }
  return <div className="text-sm text-muted-foreground">No commits found</div>
}
