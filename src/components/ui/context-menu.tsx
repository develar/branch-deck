// local customisation: `ContextMenu` closes when its view of the main window hides (`useCloseWhenViewHides`) and counts
// its openings for the items it shows (`useMenuOpenings`); the hover of a submenu opens it only with a move of the
// pointer (`hoverOpensOnMove`), and its trigger moved from under a still pointer closes it only at the next move
// (`hoverClosesOnMove`); instant open/close (no animation), the check of an item in a slot before its text, muted icons;
// the radius, edge, shadow and padding of the popup, the height, padding and focus of an item, the separators and the
// shortcuts are tokens of the look (src/index.css, "Looks"): the shadcn menu in the classic look, the IntelliJ popup
// (8px radius, crisp border + elevation shadow, 26px rows with selection highlight, inset dividers) in the IDE look
"use client"

import * as React from "react"
import { ContextMenu as ContextMenuPrimitive } from "@base-ui/react/context-menu"
import { cn } from "cn"
import { ChevronRightIcon, CheckIcon } from "lucide-react"
import { useCloseWhenViewHides } from "@/hooks/useCloseWhenViewHides"
import { MenuOpeningContext, useMenuOpenings } from "@/hooks/useMenuOpenings"
import { hoverClosesOnMove, hoverOpensOnMove } from "@/lib/pointer-moves"

function ContextMenu({ open, onOpenChange, ...props }: Omit<ContextMenuPrimitive.Root.Props, "actionsRef">) {
  const openings = useMenuOpenings(onOpenChange)
  const closing = useCloseWhenViewHides(open, openings.onOpenChange)
  return (
    <MenuOpeningContext value={openings.openings}>
      <ContextMenuPrimitive.Root data-slot="context-menu" open={open} {...props} actionsRef={closing.actionsRef} onOpenChange={closing.onOpenChange} />
    </MenuOpeningContext>
  )
}

function ContextMenuPortal({ ...props }: ContextMenuPrimitive.Portal.Props) {
  return <ContextMenuPrimitive.Portal data-slot="context-menu-portal" {...props} />
}

function ContextMenuTrigger({ className, ...props }: ContextMenuPrimitive.Trigger.Props) {
  return <ContextMenuPrimitive.Trigger data-slot="context-menu-trigger" className={cn("select-none", className)} {...props} />
}

function ContextMenuContent({
  className,
  align = "start",
  alignOffset = 4,
  side = "right",
  sideOffset = 0,
  ...props
}: ContextMenuPrimitive.Popup.Props & Pick<ContextMenuPrimitive.Positioner.Props, "align" | "alignOffset" | "side" | "sideOffset">) {
  return (
    <ContextMenuPrimitive.Portal>
      <ContextMenuPrimitive.Positioner className="isolate z-50 outline-none" align={align} alignOffset={alignOffset} side={side} sideOffset={sideOffset}>
        <ContextMenuPrimitive.Popup
          data-slot="context-menu-content"
          className={cn(
            "z-50 max-h-(--available-height) min-w-40 overflow-x-hidden overflow-y-auto rounded-(--bd-popup-radius) border border-popup-border bg-popover p-(--bd-menu-pad) text-popover-foreground shadow-menu outline-none",
            className,
          )}
          {...props}
        />
      </ContextMenuPrimitive.Positioner>
    </ContextMenuPrimitive.Portal>
  )
}

function ContextMenuGroup({ ...props }: ContextMenuPrimitive.Group.Props) {
  return <ContextMenuPrimitive.Group data-slot="context-menu-group" {...props} />
}

function ContextMenuLabel({
  className,
  inset,
  ...props
}: ContextMenuPrimitive.GroupLabel.Props & {
  inset?: boolean
}) {
  return (
    <ContextMenuPrimitive.GroupLabel
      data-slot="context-menu-label"
      data-inset={inset}
      className={cn("px-2 py-1 text-xs font-medium text-muted-foreground data-inset:pl-8", className)}
      {...props}
    />
  )
}

function ContextMenuItem({
  className,
  inset,
  variant = "default",
  ...props
}: ContextMenuPrimitive.Item.Props & {
  inset?: boolean
  variant?: "default" | "destructive"
}) {
  return (
    <ContextMenuPrimitive.Item
      data-slot="context-menu-item"
      data-inset={inset}
      data-variant={variant}
      className={cn(
        "group/context-menu-item relative flex min-h-(--bd-menu-item-h) cursor-default items-center gap-2 rounded-xl px-2 py-(--bd-menu-item-y) text-sm outline-hidden select-none focus:bg-menu-focus focus:text-menu-focus-foreground data-inset:pl-8 data-[variant=destructive]:text-destructive data-[variant=destructive]:focus:bg-destructive/15 data-[variant=destructive]:focus:text-destructive data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg.lucide]:stroke-[1.5] [&_svg:not([class*='size-'])]:size-4 [&>svg]:text-icon-foreground focus:[&>svg]:text-menu-focus-foreground/80 data-[variant=destructive]:[&>svg]:text-destructive data-[variant=destructive]:focus:[&>svg]:text-destructive",
        className,
      )}
      {...props}
    />
  )
}

function ContextMenuSub({ onOpenChange, ...props }: ContextMenuPrimitive.SubmenuRoot.Props) {
  return <ContextMenuPrimitive.SubmenuRoot data-slot="context-menu-sub" {...props} onOpenChange={hoverOpensOnMove(hoverClosesOnMove(onOpenChange))} />
}

function ContextMenuSubTrigger({
  className,
  inset,
  children,
  ...props
}: ContextMenuPrimitive.SubmenuTrigger.Props & {
  inset?: boolean
}) {
  return (
    <ContextMenuPrimitive.SubmenuTrigger
      data-slot="context-menu-sub-trigger"
      data-inset={inset}
      className={cn(
        "flex min-h-(--bd-menu-item-h) cursor-default items-center gap-2 rounded-xl px-2 py-(--bd-menu-item-y) text-sm outline-hidden select-none focus:bg-menu-focus focus:text-menu-focus-foreground data-inset:pl-8 data-open:bg-menu-focus data-open:text-menu-focus-foreground data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg.lucide]:stroke-[1.5] [&_svg:not([class*='size-'])]:size-4 [&>svg]:text-icon-foreground focus:[&>svg]:text-menu-focus-foreground/80 data-open:[&>svg]:text-menu-focus-foreground/80",
        className,
      )}
      {...props}
    >
      {children}
      <ChevronRightIcon className="ml-auto size-3.5 text-muted-foreground" />
    </ContextMenuPrimitive.SubmenuTrigger>
  )
}

function ContextMenuSubContent({ alignOffset = -6, sideOffset = 2, ...props }: React.ComponentProps<typeof ContextMenuContent>) {
  return <ContextMenuContent data-slot="context-menu-sub-content" alignOffset={alignOffset} side="right" sideOffset={sideOffset} {...props} />
}

function ContextMenuCheckboxItem({
  className,
  children,
  checked,
  inset,
  ...props
}: ContextMenuPrimitive.CheckboxItem.Props & {
  inset?: boolean
}) {
  return (
    <ContextMenuPrimitive.CheckboxItem
      data-slot="context-menu-checkbox-item"
      data-inset={inset}
      className={cn(
        "group/context-menu-checkbox-item relative flex min-h-(--bd-menu-item-h) cursor-default items-center gap-2 rounded-xl px-2 py-(--bd-menu-item-y) text-sm outline-hidden select-none focus:bg-menu-focus focus:text-menu-focus-foreground data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg.lucide]:stroke-[1.5] [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      checked={checked}
      {...props}
    >
      <span className="pointer-events-none flex size-4 shrink-0 items-center justify-center text-icon-foreground group-focus/context-menu-checkbox-item:text-menu-focus-foreground/80">
        <ContextMenuPrimitive.CheckboxItemIndicator>
          <CheckIcon />
        </ContextMenuPrimitive.CheckboxItemIndicator>
      </span>
      {children}
    </ContextMenuPrimitive.CheckboxItem>
  )
}

function ContextMenuRadioGroup({ ...props }: ContextMenuPrimitive.RadioGroup.Props) {
  return <ContextMenuPrimitive.RadioGroup data-slot="context-menu-radio-group" {...props} />
}

function ContextMenuRadioItem({
  className,
  children,
  inset,
  ...props
}: ContextMenuPrimitive.RadioItem.Props & {
  inset?: boolean
}) {
  return (
    <ContextMenuPrimitive.RadioItem
      data-slot="context-menu-radio-item"
      data-inset={inset}
      className={cn(
        "group/context-menu-radio-item relative flex min-h-(--bd-menu-item-h) cursor-default items-center gap-2 rounded-xl px-2 py-(--bd-menu-item-y) text-sm outline-hidden select-none focus:bg-menu-focus focus:text-menu-focus-foreground data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg.lucide]:stroke-[1.5] [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      {...props}
    >
      <span className="pointer-events-none flex size-4 shrink-0 items-center justify-center text-icon-foreground group-focus/context-menu-radio-item:text-menu-focus-foreground/80">
        <ContextMenuPrimitive.RadioItemIndicator>
          <CheckIcon />
        </ContextMenuPrimitive.RadioItemIndicator>
      </span>
      {children}
    </ContextMenuPrimitive.RadioItem>
  )
}

function ContextMenuSeparator({ className, ...props }: ContextMenuPrimitive.Separator.Props) {
  return (
    <ContextMenuPrimitive.Separator
      data-slot="context-menu-separator"
      className={cn("mx-(--bd-menu-separator-x) my-(--bd-menu-pad) h-px bg-menu-separator", className)}
      {...props}
    />
  )
}

function ContextMenuShortcut({ className, ...props }: React.ComponentProps<"span">) {
  return (
    <span
      data-slot="context-menu-shortcut"
      className={cn(
        "ml-auto pl-6 text-(length:--bd-menu-shortcut-text) font-normal tracking-(--bd-menu-shortcut-tracking) text-muted-foreground group-focus/context-menu-item:text-menu-focus-foreground/75 [&_[data-slot=kbd-group]]:gap-0.5 [&_kbd]:h-auto [&_kbd]:min-h-0 [&_kbd]:min-w-0 [&_kbd]:border-0 [&_kbd]:bg-transparent [&_kbd]:p-0 [&_kbd]:text-(length:--bd-menu-shortcut-text) [&_kbd]:font-normal [&_kbd]:text-inherit [&_kbd]:shadow-none",
        className,
      )}
      {...props}
    />
  )
}

export {
  ContextMenu,
  ContextMenuTrigger,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuCheckboxItem,
  ContextMenuRadioItem,
  ContextMenuLabel,
  ContextMenuSeparator,
  ContextMenuShortcut,
  ContextMenuGroup,
  ContextMenuPortal,
  ContextMenuSub,
  ContextMenuSubContent,
  ContextMenuSubTrigger,
  ContextMenuRadioGroup,
}
