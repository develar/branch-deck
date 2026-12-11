import { useState } from "react"
import type { DragEvent, KeyboardEvent, ReactNode, Ref } from "react"
import { cn } from "cn"
import { ChevronRightIcon } from "lucide-react"
import { Card } from "@/components/ui/card"
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible"

export interface CollapsibleCardProps {
  /** Inside the toggle, after the chevron: the title, its count and note; no chevron of its own */
  header: ReactNode
  /** A `HelpPopover`, right after the header, outside the toggle button */
  help?: ReactNode
  /** Controls at the end of the header row, outside the toggle button */
  actions?: ReactNode
  /** The card is a drop target (the Parked card parks the branches dropped on it), also while collapsed */
  dropProps?: {
    onDragEnter?: (event: DragEvent) => void
    onDragOver?: (event: DragEvent) => void
    onDragLeave?: (event: DragEvent) => void
    onDrop?: (event: DragEvent) => void
  }
  /** `data-drop-target` of the card: a drag is for it ("ready", "over"), or it refuses one ("refused") */
  dropTarget?: "ready" | "over" | "refused"
  /** A key on the focused header (its toggle button): the keys of what the header stands for (S of a stack island) */
  onHeaderKeyDown?: (event: KeyboardEvent<HTMLButtonElement>) => void
  children: ReactNode
  defaultOpen?: boolean
  /** Controlled: the open state, kept by the caller (e.g. per repository); `defaultOpen` is ignored then */
  open?: boolean
  onOpenChange?: (open: boolean) => void
  /** Optional semantic tint for the header row (`warning`: full-bleed warm highlight, as IntelliJ's yellow tree rows) */
  tone?: "default" | "warning"
  /** Of the card: its entrance animation, the ring of a drop target */
  className?: string
  "data-testid"?: string
  /** The root of the stack of a stack island (`StackIslandCard`), which the keys find its header by */
  "data-stack-root"?: string
  /** The card's element: what measures it (the height Your Turn keeps, `YourTurnSlot`) */
  ref?: Ref<HTMLDivElement>
}

/**
 * `Card` whose header toggles the body. The body is rendered only while open. The header
 * row is one toggle button, the leading chevron and the header in it; its `::after` covers the row below the help and
 * the actions, so the whole row toggles while they stay clickable, with one tab stop.
 * `data-state="open|closed"` is set explicitly on the root and the body (Base UI emits `data-open`/`data-closed`).
 * Inside the header, `group-data-[state=open]:` targets the open state.
 */
export function CollapsibleCard({
  header,
  help,
  actions,
  dropProps,
  dropTarget,
  onHeaderKeyDown,
  children,
  defaultOpen = false,
  open: controlledOpen,
  onOpenChange,
  tone = "default",
  className,
  "data-testid": testId,
  "data-stack-root": stackRoot,
  ref,
}: CollapsibleCardProps) {
  const [uncontrolledOpen, setUncontrolledOpen] = useState(defaultOpen)
  const open = controlledOpen ?? uncontrolledOpen
  const state = open ? "open" : "closed"

  return (
    <Collapsible
      ref={ref}
      open={open}
      onOpenChange={onOpenChange ?? setUncontrolledOpen}
      data-state={state}
      data-testid={testId}
      data-stack-root={stackRoot}
      data-drop-target={dropTarget}
      {...dropProps}
      // flat tree-section divider; compact IDE density
      render={<Card className={cn("gap-0 py-0", className)} />}
    >
      <div
        className={cn(
          "relative isolate flex items-center gap-2 transition-colors",
          tone === "warning"
            ? "min-h-[30px] bg-warning-surface px-3 py-1 group-data-[state=open]/card:border-b group-data-[state=open]/card:border-divider hover:bg-warning-surface-hover"
            : "mx-1.5 my-0.5 min-h-[26px] rounded-[4px] px-1.5 py-0.5 hover:bg-action-hover",
        )}
      >
        <CollapsibleTrigger
          data-state={state}
          onKeyDown={onHeaderKeyDown}
          className="group flex min-w-0 cursor-pointer items-center justify-start gap-1.5 text-left text-[13px] outline-none after:absolute after:inset-0 after:-z-10 after:bd-focus-inset focus-visible:after:bd-focus"
        >
          <span className="flex h-4 shrink-0 items-center">
            <ChevronRightIcon aria-hidden className="size-3.5 text-muted-foreground group-data-[state=open]:rotate-90" />
          </span>
          {header}
        </CollapsibleTrigger>
        {help}
        {actions !== undefined && <div className="ml-auto flex shrink-0 items-center gap-1.5">{actions}</div>}
      </div>

      {open && (
        <CollapsibleContent data-state={state} className="overflow-x-auto">
          {children}
        </CollapsibleContent>
      )}
    </Collapsible>
  )
}
