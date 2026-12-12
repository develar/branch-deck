import { cn } from "cn"
import type { LucideIcon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Kbd } from "@/components/ui/kbd"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"

export interface ActionButtonProps {
  label: string
  icon?: LucideIcon
  /** The single key that runs the action where the button is (`S`) */
  keyHint?: string
  /** The container width at which an icon action expands its label and key hint (`3xl` = 48rem, `6xl` = 72rem) */
  labelAt?: "3xl" | "6xl"
  /** The action can't run: the button is dimmed, stays focusable for its hover, and does nothing */
  disabled?: boolean
  /** The hover: why a disabled action can't run, else what it does; the label by default */
  description?: string
  onClick: () => void
  "data-testid"?: string
}

const COMPACT_CLASSES = {
  "3xl": {
    button: "w-7 px-0 has-data-[icon=inline-start]:pl-0 @3xl:w-auto @3xl:px-3 @3xl:has-data-[icon=inline-start]:pl-2",
    label: "sr-only @3xl:not-sr-only",
    kbd: "hidden @3xl:inline-flex",
  },
  "6xl": {
    button: "w-7 px-0 has-data-[icon=inline-start]:pl-0 @6xl:w-auto @6xl:px-3 @6xl:has-data-[icon=inline-start]:pl-2",
    label: "sr-only @6xl:not-sr-only",
    kbd: "hidden @6xl:inline-flex",
  },
} as const

/**
 * An action of a title bar or a toolbar, the one renderer of an action as a button: the icon, the label and the key; a
 * disabled action says why on hover. In a narrow title bar (its `@container`) the label of an action with an icon
 * gives way to the icon alone, and the hover names it.
 */
export function ActionButton({ label, icon: Icon, keyHint, labelAt = "3xl", disabled = false, description, onClick, "data-testid": testId }: ActionButtonProps) {
  const compact = COMPACT_CLASSES[labelAt]
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            variant="ghost"
            size="sm"
            className={cn(Icon !== undefined && compact.button)}
            disabled={disabled}
            // the hover says why: Base UI keeps the button focusable, dimmed by `Button`
            focusableWhenDisabled
            data-testid={testId}
            onClick={onClick}
          />
        }
      >
        {Icon !== undefined && <Icon data-icon="inline-start" />}
        <span className={cn(Icon !== undefined && compact.label)}>{label}</span>
        {keyHint !== undefined && <Kbd className={cn(Icon !== undefined && compact.kbd)}>{keyHint.toUpperCase()}</Kbd>}
      </TooltipTrigger>
      <TooltipContent className="flex items-center gap-2" description={description ?? (keyHint !== undefined && !disabled ? `Shortcut: ${keyHint.toUpperCase()}` : false)}>
        {description ?? label}
        {keyHint !== undefined && !disabled && <Kbd>{keyHint.toUpperCase()}</Kbd>}
      </TooltipContent>
    </Tooltip>
  )
}
