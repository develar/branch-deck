import { Fragment } from "react"
import type { ReactNode } from "react"
import { cn } from "cn"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { TimeWithPopover } from "@/components/shared/TimeWithPopover"
import type { CommitFileStats } from "@/lib/commit-files"
import { formatFileCount } from "@/lib/commit-files"
import { formatShortHash } from "@/lib/hash"
import { formatTimestamp } from "@/lib/time"

export interface CommitMetadataProps {
  hash: string
  /** Hash of the synced copy; named on the hover of `hash` when it differs */
  newHash?: string
  author?: string
  authorTime?: number
  committerTime?: number
  /** When a sync saw the content of the commit change (`Commit.changedTime`); "changed <time>" after the time */
  changedTime?: number | null
  fileCount?: number
  /** The changed files with their line counts, "3 files · +42 −7"; shown instead of `fileCount` */
  fileStats?: CommitFileStats
  /** Colour the line counts (`success`, `destructive`), as the preview header does; rows keep them muted */
  coloredLineCounts?: boolean
  /** Extra items (e.g. the branch name), each after a `·` separator */
  extra?: readonly ReactNode[]
  /** Keep to one line, clipping its end, where something shares the line (the selection's actions of a row) */
  singleLine?: boolean
}

/**
 * The meta line of every commit presentation: short hash (and the synced hash), author, time, file count with the line
 * counts and extras, separated by `·`, in `text-xs text-muted-foreground`.
 */
export function CommitMetadata({
  hash,
  newHash,
  author,
  authorTime,
  committerTime,
  changedTime,
  fileCount,
  fileStats,
  coloredLineCounts = false,
  extra = [],
  singleLine = false,
}: CommitMetadataProps) {
  const items: ReactNode[] = []
  if (author) {
    items.push(<span>{author}</span>)
  }
  if (authorTime) {
    items.push(
      committerTime || changedTime ? (
        <TimeWithPopover authorTime={authorTime} committerTime={committerTime} changedTime={changedTime} />
      ) : (
        <span>{formatTimestamp(authorTime)}</span>
      ),
    )
  }
  const count = fileStats?.count ?? fileCount
  if (count) {
    items.push(
      <span data-testid="commit-file-count" className="tabular-nums">
        {formatFileCount(count)}
      </span>,
    )
  }
  if (fileStats && fileStats.count > 0 && fileStats.additions + fileStats.deletions > 0) {
    items.push(<LineCounts data-testid="commit-line-counts" additions={fileStats.additions} deletions={fileStats.deletions} colored={coloredLineCounts} />)
  }
  items.push(...extra)

  return (
    <div className={cn("flex min-w-0", singleLine ? "overflow-hidden whitespace-nowrap" : "flex-wrap", "items-center gap-x-2 text-xs text-muted-foreground")}>
      {newHash && newHash !== hash ? (
        // the hash of the user's log; the copy in the virtual branch, which Patronus and the remote name, on hover
        <Tooltip>
          <TooltipTrigger render={<span className="font-mono" data-testid="commit-synced-hash" />}>{formatShortHash(hash)}</TooltipTrigger>
          <TooltipContent>{`Rebuilt in the virtual branch as ${formatShortHash(newHash)}`}</TooltipContent>
        </Tooltip>
      ) : (
        <span className="font-mono">{formatShortHash(hash)}</span>
      )}
      {/* items of one commit never reorder, so the index is a stable key */}
      {items.map((item, index) => (
        <Fragment key={index}>
          <span>·</span>
          {item}
        </Fragment>
      ))}
    </div>
  )
}

export interface LineCountsProps {
  additions: number
  deletions: number
  colored: boolean
  "data-testid"?: string
}

/** `+42 −7`: added and deleted lines, with a minus sign rather than a hyphen; a zero count is never coloured */
export function LineCounts({ additions, deletions, colored, "data-testid": testId }: LineCountsProps) {
  return (
    <span data-testid={testId} className="whitespace-nowrap tabular-nums">
      <span className={cn(colored && additions > 0 && "text-success")}>{`+${additions}`}</span>{" "}
      <span className={cn(colored && deletions > 0 && "text-destructive")}>{`−${deletions}`}</span>
    </span>
  )
}
