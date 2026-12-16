import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover"
import { formatInlineTimestamp, formatTimestamp } from "@/lib/time"

export interface TimeWithPopoverProps {
  authorTime: number
  committerTime?: number
  /** When the content of the commit last changed (`Commit.changedTime`): "changed <time>" after the author time */
  changedTime?: number | null
}

/**
 * Author time, then "changed <time>" when a sync saw the content of the commit change; if the commit time differs or it
 * changed, hovering (or focusing) the time, a button, shows Authored, Changed and Committed.
 */
export function TimeWithPopover({ authorTime, committerTime, changedTime }: TimeWithPopoverProps) {
  const changed = changedTime ? `changed ${formatInlineTimestamp(changedTime)}` : null
  if (!changedTime && (!committerTime || authorTime === committerTime)) {
    return <span>{formatTimestamp(authorTime)}</span>
  }

  return (
    <Popover>
      <PopoverTrigger openOnHover className="rounded-sm outline-none focus-visible:bd-focus">
        {formatTimestamp(authorTime)}
        {changed && (
          <>
            <span aria-hidden> · </span>
            <span data-testid="commit-changed-time">{changed}</span>
          </>
        )}
      </PopoverTrigger>
      <PopoverContent className="w-auto p-3">
        <div className="grid grid-cols-[auto_1fr] gap-x-2 gap-y-1 text-xs">
          <div className="text-muted-foreground">Authored</div>
          <div className="text-foreground">{formatTimestamp(authorTime)}</div>
          {changedTime ? (
            <>
              <div className="text-muted-foreground">Changed</div>
              <div className="text-foreground">{formatTimestamp(changedTime)}</div>
            </>
          ) : null}
          {committerTime ? (
            <>
              <div className="text-muted-foreground">Committed</div>
              <div className="text-foreground">{formatTimestamp(committerTime)}</div>
            </>
          ) : null}
        </div>
      </PopoverContent>
    </Popover>
  )
}
