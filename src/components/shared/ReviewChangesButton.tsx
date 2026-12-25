import { FileDiffIcon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Kbd } from "@/components/ui/kbd"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"

/**
 * The review of what a row holds (a branch, the header of a stack, what landed), as D does it on the row. The same icon on
 * every row says nothing, so it shows only on the row the user looks at: hovered, holding the focus, active or selected,
 * and always where nothing hovers (a touch screen). Its room stays, so no button of the row moves; the row is the
 * `group` around it
 */
export function ReviewChangesButton({ of, testId, onClick }: { of: string; testId: string; onClick: () => void }) {
  return (
    <Tooltip lazy>
      <TooltipTrigger
        render={
          <Button
            size="icon-xs"
            variant="ghost"
            className="size-(--bd-row-control-h) shrink-0 text-muted-foreground opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100 group-data-[active=true]:opacity-100 group-data-[selected=true]:opacity-100 [@media(hover:none)]:opacity-100"
            aria-label={`Review Changes of ${of}`}
            data-testid={testId}
            onClick={event => {
              // the row and the header of an island toggle on a click
              event.stopPropagation()
              onClick()
            }}
          />
        }
      >
        <FileDiffIcon />
      </TooltipTrigger>
      <TooltipContent className="flex items-center gap-1.5" description="Shortcut: D">
        Review Changes
        <Kbd>D</Kbd>
      </TooltipContent>
    </Tooltip>
  )
}
