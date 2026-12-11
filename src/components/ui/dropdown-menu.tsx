// local customisation: `DropdownMenu` closes when its view of the main window hides (`useCloseWhenViewHides`) and counts
// its openings for the items it shows (`useMenuOpenings`); its hover
// (a menu of the menubar, a submenu) opens it only with a move of the pointer (`hoverOpensOnMove`), and the trigger of a
// submenu moved from under a still pointer closes it only at the next move (`hoverClosesOnMove`); `controlKey` on
// `DropdownMenu`, the trigger named as the control of its root (`useControlRef`); IntelliJ popup styling (8px radius,
// crisp border + elevation shadow, 26px rows with selection highlight, inset dividers, muted icons and flat shortcuts)
// with instant open/close (no animation)
import * as React from "react"
import { Menu as MenuPrimitive } from "@base-ui/react/menu"
import { cn } from "cn"
import { ChevronRightIcon, CheckIcon } from "lucide-react"
import { useCloseWhenViewHides } from "@/hooks/useCloseWhenViewHides"
import { ControlKeyContext, useControlKey, useControlRef } from "@/hooks/useControlKey"
import { MenuOpeningContext, useMenuOpenings } from "@/hooks/useMenuOpenings"
import { hoverClosesOnMove, hoverOpensOnMove } from "@/lib/pointer-moves"

/** `controlKey`: the action and its subject of a control that renders this root anew, else the root is its own control */
function DropdownMenu({ controlKey, open, onOpenChange, ...props }: Omit<MenuPrimitive.Root.Props, "actionsRef"> & { controlKey?: string }) {
  const openings = useMenuOpenings(hoverOpensOnMove(onOpenChange))
  const closing = useCloseWhenViewHides(open, openings.onOpenChange)
  const key = useControlKey(controlKey)
  return (
    <ControlKeyContext value={key}>
      <MenuOpeningContext value={openings.openings}>
        <MenuPrimitive.Root data-slot="dropdown-menu" open={open} {...props} actionsRef={closing.actionsRef} onOpenChange={closing.onOpenChange} />
      </MenuOpeningContext>
    </ControlKeyContext>
  )
}

function DropdownMenuPortal({ ...props }: MenuPrimitive.Portal.Props) {
  return <MenuPrimitive.Portal data-slot="dropdown-menu-portal" {...props} />
}

function DropdownMenuTrigger({ ref, ...props }: MenuPrimitive.Trigger.Props) {
  const controlRef = useControlRef(ref)
  return <MenuPrimitive.Trigger data-slot="dropdown-menu-trigger" {...props} ref={controlRef} />
}

function DropdownMenuContent({
  align = "start",
  alignOffset = 0,
  side = "bottom",
  sideOffset = 4,
  className,
  ...props
}: MenuPrimitive.Popup.Props & Pick<MenuPrimitive.Positioner.Props, "align" | "alignOffset" | "side" | "sideOffset">) {
  return (
    <MenuPrimitive.Portal>
      <MenuPrimitive.Positioner className="isolate z-50 outline-none" align={align} alignOffset={alignOffset} side={side} sideOffset={sideOffset}>
        <MenuPrimitive.Popup
          data-slot="dropdown-menu-content"
          className={cn(
            "z-50 max-h-(--available-height) w-(--anchor-width) min-w-36 overflow-x-hidden overflow-y-auto rounded-3xl border border-button-border bg-popover p-1.5 text-popover-foreground shadow-menu outline-none",
            className,
          )}
          {...props}
        />
      </MenuPrimitive.Positioner>
    </MenuPrimitive.Portal>
  )
}

function DropdownMenuGroup({ ...props }: MenuPrimitive.Group.Props) {
  return <MenuPrimitive.Group data-slot="dropdown-menu-group" {...props} />
}

function DropdownMenuLabel({
  className,
  inset,
  ...props
}: MenuPrimitive.GroupLabel.Props & {
  inset?: boolean
}) {
  return (
    <MenuPrimitive.GroupLabel
      data-slot="dropdown-menu-label"
      data-inset={inset}
      className={cn("px-2 py-1 text-xs font-medium text-muted-foreground data-inset:pl-8", className)}
      {...props}
    />
  )
}

function DropdownMenuItem({
  className,
  inset,
  variant = "default",
  ...props
}: MenuPrimitive.Item.Props & {
  inset?: boolean
  variant?: "default" | "destructive"
}) {
  return (
    <MenuPrimitive.Item
      data-slot="dropdown-menu-item"
      data-inset={inset}
      data-variant={variant}
      className={cn(
        "group/dropdown-menu-item relative flex min-h-6.5 cursor-default items-center gap-2 rounded-lg px-2 py-0.5 text-sm outline-hidden select-none focus:bg-selection focus:text-selection-foreground data-inset:pl-8 data-[variant=destructive]:text-destructive data-[variant=destructive]:focus:bg-destructive/15 data-[variant=destructive]:focus:text-destructive data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg.lucide]:stroke-[1.5] [&_svg:not([class*='size-'])]:size-4 [&>svg]:text-icon-foreground focus:[&>svg]:text-selection-foreground/80 data-[variant=destructive]:[&>svg]:text-destructive data-[variant=destructive]:focus:[&>svg]:text-destructive",
        className,
      )}
      {...props}
    />
  )
}

function DropdownMenuSub({ onOpenChange, ...props }: MenuPrimitive.SubmenuRoot.Props) {
  return <MenuPrimitive.SubmenuRoot data-slot="dropdown-menu-sub" {...props} onOpenChange={hoverOpensOnMove(hoverClosesOnMove(onOpenChange))} />
}

function DropdownMenuSubTrigger({
  className,
  inset,
  children,
  ...props
}: MenuPrimitive.SubmenuTrigger.Props & {
  inset?: boolean
}) {
  return (
    <MenuPrimitive.SubmenuTrigger
      data-slot="dropdown-menu-sub-trigger"
      data-inset={inset}
      className={cn(
        "flex min-h-6.5 cursor-default items-center gap-2 rounded-lg px-2 py-0.5 text-sm outline-hidden select-none focus:bg-selection focus:text-selection-foreground data-inset:pl-8 data-popup-open:bg-selection data-popup-open:text-selection-foreground data-open:bg-selection data-open:text-selection-foreground data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg.lucide]:stroke-[1.5] [&_svg:not([class*='size-'])]:size-4 [&>svg]:text-icon-foreground focus:[&>svg]:text-selection-foreground/80 data-popup-open:[&>svg]:text-selection-foreground/80 data-open:[&>svg]:text-selection-foreground/80",
        className,
      )}
      {...props}
    >
      {children}
      <ChevronRightIcon className="ml-auto size-3.5 text-muted-foreground" />
    </MenuPrimitive.SubmenuTrigger>
  )
}

function DropdownMenuSubContent({ align = "start", alignOffset = -6, side = "right", sideOffset = 2, className, ...props }: React.ComponentProps<typeof DropdownMenuContent>) {
  return (
    <DropdownMenuContent
      data-slot="dropdown-menu-sub-content"
      className={cn("w-auto min-w-36", className)}
      align={align}
      alignOffset={alignOffset}
      side={side}
      sideOffset={sideOffset}
      {...props}
    />
  )
}

function DropdownMenuCheckboxItem({
  className,
  children,
  checked,
  inset,
  ...props
}: MenuPrimitive.CheckboxItem.Props & {
  inset?: boolean
}) {
  return (
    <MenuPrimitive.CheckboxItem
      data-slot="dropdown-menu-checkbox-item"
      data-inset={inset}
      className={cn(
        "group/dropdown-menu-checkbox-item relative flex min-h-6.5 cursor-default items-center gap-2 rounded-lg px-2 py-0.5 text-sm outline-hidden select-none focus:bg-selection focus:text-selection-foreground data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg.lucide]:stroke-[1.5] [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      checked={checked}
      {...props}
    >
      <span
        className="pointer-events-none flex size-4 shrink-0 items-center justify-center text-icon-foreground group-focus/dropdown-menu-checkbox-item:text-selection-foreground/80"
        data-slot="dropdown-menu-checkbox-item-indicator"
      >
        <MenuPrimitive.CheckboxItemIndicator>
          <CheckIcon />
        </MenuPrimitive.CheckboxItemIndicator>
      </span>
      {children}
    </MenuPrimitive.CheckboxItem>
  )
}

function DropdownMenuRadioGroup({ ...props }: MenuPrimitive.RadioGroup.Props) {
  return <MenuPrimitive.RadioGroup data-slot="dropdown-menu-radio-group" {...props} />
}

function DropdownMenuRadioItem({
  className,
  children,
  inset,
  ...props
}: MenuPrimitive.RadioItem.Props & {
  inset?: boolean
}) {
  return (
    <MenuPrimitive.RadioItem
      data-slot="dropdown-menu-radio-item"
      data-inset={inset}
      className={cn(
        "group/dropdown-menu-radio-item relative flex min-h-6.5 cursor-default items-center gap-2 rounded-lg px-2 py-0.5 text-sm outline-hidden select-none focus:bg-selection focus:text-selection-foreground data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg.lucide]:stroke-[1.5] [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      {...props}
    >
      <span
        className="pointer-events-none flex size-4 shrink-0 items-center justify-center text-icon-foreground group-focus/dropdown-menu-radio-item:text-selection-foreground/80"
        data-slot="dropdown-menu-radio-item-indicator"
      >
        <MenuPrimitive.RadioItemIndicator>
          <CheckIcon />
        </MenuPrimitive.RadioItemIndicator>
      </span>
      {children}
    </MenuPrimitive.RadioItem>
  )
}

function DropdownMenuSeparator({ className, ...props }: MenuPrimitive.Separator.Props) {
  return <MenuPrimitive.Separator data-slot="dropdown-menu-separator" className={cn("mx-1.5 my-1.5 h-px bg-menu-separator", className)} {...props} />
}

function DropdownMenuShortcut({ className, ...props }: React.ComponentProps<"span">) {
  return (
    <span
      data-slot="dropdown-menu-shortcut"
      className={cn(
        "ml-auto pl-6 text-sm font-normal tracking-normal text-muted-foreground group-focus/dropdown-menu-item:text-selection-foreground/75 [&_[data-slot=kbd-group]]:gap-0.5 [&_kbd]:h-auto [&_kbd]:min-h-0 [&_kbd]:min-w-0 [&_kbd]:border-0 [&_kbd]:bg-transparent [&_kbd]:p-0 [&_kbd]:text-sm [&_kbd]:font-normal [&_kbd]:text-inherit [&_kbd]:shadow-none",
        className,
      )}
      {...props}
    />
  )
}

export {
  DropdownMenu,
  DropdownMenuPortal,
  DropdownMenuTrigger,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuLabel,
  DropdownMenuItem,
  DropdownMenuCheckboxItem,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuShortcut,
  DropdownMenuSub,
  DropdownMenuSubTrigger,
  DropdownMenuSubContent,
}
