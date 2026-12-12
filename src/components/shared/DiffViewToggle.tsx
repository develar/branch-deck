import { cn } from "cn"
import { AlignLeftIcon, ChevronDownIcon, Columns2Icon, PilcrowIcon, StrikethroughIcon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { DropdownMenu, DropdownMenuContent, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import type { WhitespacePolicy } from "@/lib/diff/file-diff-model"
import { setDiffViewMode, setDiffWhitespacePolicy, useDiffViewMode, useDiffWhitespacePolicy } from "@/stores/settings/diff-view-settings"
import type { DiffViewMode } from "@/stores/settings/diff-view-settings"

/** The layouts from the most compact one: Inline (the default), Unified beside it as its variant of a row per changed line, then side by side */
const modes: Array<{ mode: DiffViewMode; label: string; icon: typeof AlignLeftIcon }> = [
  { mode: "inline", label: "Inline", icon: StrikethroughIcon },
  { mode: "unified", label: "Unified", icon: AlignLeftIcon },
  { mode: "split", label: "Split", icon: Columns2Icon },
]

/** IntelliJ's choices of what the diff ignores, in its order */
const WHITESPACE_POLICIES: Array<{ policy: WhitespacePolicy; label: string }> = [
  { policy: "default", label: "Do Not Ignore" },
  { policy: "trim", label: "Trim Whitespace" },
  { policy: "ignore", label: "Ignore Whitespace" },
  { policy: "ignoreBlankLines", label: "Ignore Whitespace and Blank Lines" },
]

/**
 * The layout switch of every diff view (`diff-view-settings.ts`) and the Whitespace menu beside it, above the diffs.
 * `responsive`: inside a title bar `@container`, collapses layout labels below `@3xl` and the Whitespace label below `@4xl`
 * so the stack bar and actions fit one line in narrow IDE editor tabs.
 */
export function DiffViewToggle({ responsive = false }: { responsive?: boolean }) {
  return (
    <div className={cn("flex items-center", responsive ? "gap-1.5" : "gap-2")}>
      <DiffLayoutButtons responsive={responsive} />
      <WhitespaceMenu responsive={responsive} />
    </div>
  )
}

/**
 * Inline · Unified · Split, one option set (the stock `ToggleGroup`), the pressed one the layout of every diff view; also
 * in Settings → Diffs. A press of the pressed one keeps it
 */
export function DiffLayoutButtons({ responsive = false }: { responsive?: boolean }) {
  const current = useDiffViewMode()
  return (
    <ToggleGroup
      aria-label="Diff layout"
      variant="outline"
      size="sm"
      spacing={0}
      value={[current]}
      onValueChange={next => {
        const chosen = next.find(it => it !== current)
        if (chosen !== undefined) {
          setDiffViewMode(chosen as DiffViewMode)
        }
      }}
    >
      {modes.map(({ mode, label, icon: Icon }) =>
        responsive ? (
          <Tooltip key={mode}>
            <TooltipTrigger
              render={
                <ToggleGroupItem
                  value={mode}
                  className="group-data-[spacing=0]/toggle-group:data-[variant=outline]:px-1.5 group-data-[spacing=0]/toggle-group:data-[variant=outline]:has-data-[icon=inline-start]:pl-1.5 @3xl:group-data-[spacing=0]/toggle-group:data-[variant=outline]:px-2"
                />
              }
            >
              <Icon data-icon="inline-start" />
              <span className="sr-only @3xl:not-sr-only">{label}</span>
            </TooltipTrigger>
            <TooltipContent description={false}>{label}</TooltipContent>
          </Tooltip>
        ) : (
          <ToggleGroupItem key={mode} value={mode}>
            <Icon data-icon="inline-start" />
            {label}
          </ToggleGroupItem>
        ),
      )}
    </ToggleGroup>
  )
}

/**
 * "Whitespace": what the diff engine ignores; the button is marked while it ignores anything. `named`: the button
 * says the choice instead, as a row of Settings → Diffs labelled "Whitespace"
 */
export function WhitespaceMenu({ named = false, responsive = false }: { named?: boolean; responsive?: boolean }) {
  const policy = useDiffWhitespacePolicy()
  const trigger = (
    <DropdownMenuTrigger
      render={
        <Button
          size="xs"
          variant="outline"
          className={cn(
            !named && policy !== "default" && "border-primary/50 text-primary hover:text-primary",
            responsive &&
              !named &&
              "h-[26px] gap-0.5 px-1.5 has-data-[icon=inline-end]:pr-1 has-data-[icon=inline-start]:pl-1.5 @4xl:gap-1 @4xl:px-2.5 @4xl:has-data-[icon=inline-end]:pr-2 @4xl:has-data-[icon=inline-start]:pl-2",
          )}
        />
      }
    >
      <PilcrowIcon data-icon="inline-start" />
      {named ? WHITESPACE_POLICIES.find(it => it.policy === policy)?.label : responsive ? <span className="sr-only @4xl:not-sr-only">Whitespace</span> : "Whitespace"}
      <ChevronDownIcon data-icon="inline-end" />
    </DropdownMenuTrigger>
  )
  return (
    <DropdownMenu>
      {responsive && !named ? (
        <Tooltip>
          <TooltipTrigger render={trigger} />
          <TooltipContent description={false}>Whitespace</TooltipContent>
        </Tooltip>
      ) : (
        trigger
      )}
      <DropdownMenuContent align="end">
        <DropdownMenuRadioGroup value={policy} onValueChange={value => setDiffWhitespacePolicy(value as WhitespacePolicy)}>
          {WHITESPACE_POLICIES.map(({ policy: value, label }) => (
            <DropdownMenuRadioItem key={value} value={value}>
              {label}
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
