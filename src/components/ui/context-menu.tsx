// local customisation: `ContextMenu` closes when its view of the main window hides (`useCloseWhenViewHides`) and counts
// its openings for the items it shows (`useMenuOpenings`); the hover of a submenu opens it only with a move of the
// pointer (`hoverOpensOnMove`), and its trigger moved from under a still pointer closes it only at the next move
// (`hoverClosesOnMove`); the radius, edge, shadow, width and padding of the popup, the height, padding and focus of an
// item, its icons, the separators and the shortcuts are tokens of the look (src/index.css, "Looks"): the shadcn menu in
// the classic look (its zoom, the check after the text, key caps), the IntelliJ popup in the IDE look (8px radius, crisp
// edge and elevation shadow, 26px rows with the selection highlight, inset dividers, muted icons, no animation, the check
// in a slot before the text, shortcuts as text)
"use client"

import * as React from "react"
import { ContextMenu as ContextMenuPrimitive } from "@base-ui/react/context-menu"
import { cn } from "cn"
import { ChevronRightIcon, CheckIcon } from "lucide-react"
import { useCloseWhenViewHides } from "@/hooks/useCloseWhenViewHides"
import { MenuOpeningContext, useMenuOpenings } from "@/hooks/useMenuOpenings"
import { useShownLook } from "@/hooks/useTheme"
import { hoverClosesOnMove, hoverOpensOnMove } from "@/lib/pointer-moves"
import { POPUP_MOTION } from "@/lib/popup-motion"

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
            "z-50 max-h-(--available-height) min-w-(--bd-context-menu-min-w) overflow-x-hidden overflow-y-auto rounded-(--bd-popup-radius) bg-popover p-(--bd-menu-pad) text-popover-foreground shadow-menu ring-1 ring-popup-border outline-none",
            POPUP_MOTION,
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
      className={cn("px-2 py-1 text-xs font-(--bd-menu-label-weight) text-muted-foreground data-inset:pl-(--bd-menu-inset)", className)}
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
        "group/context-menu-item relative flex min-h-(--bd-menu-item-h) cursor-default items-center gap-2 rounded-xl px-2 py-(--bd-menu-item-y) text-sm outline-hidden select-none focus:bg-menu-focus focus:text-menu-focus-foreground data-inset:pl-(--bd-menu-inset) data-[variant=destructive]:text-destructive data-[variant=destructive]:focus:bg-menu-destructive-focus data-[variant=destructive]:focus:text-destructive data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg.lucide]:[stroke-width:var(--bd-icon-stroke)] [&_svg:not([class*='size-'])]:size-4 [&>svg]:text-icon-foreground focus:[&>svg]:text-menu-focus-icon data-[variant=destructive]:[&>svg]:text-destructive data-[variant=destructive]:focus:[&>svg]:text-destructive",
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
        "flex min-h-(--bd-menu-item-h) cursor-default items-center gap-2 rounded-xl px-2 py-(--bd-menu-item-y) text-sm outline-hidden select-none focus:bg-menu-focus focus:text-menu-focus-foreground data-inset:pl-(--bd-menu-inset) data-open:bg-menu-focus data-open:text-menu-focus-foreground data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg.lucide]:[stroke-width:var(--bd-icon-stroke)] [&_svg:not([class*='size-'])]:size-4 [&>svg]:text-icon-foreground focus:[&>svg]:text-menu-focus-icon data-open:[&>svg]:text-menu-focus-icon",
        className,
      )}
      {...props}
    >
      {children}
      <ChevronRightIcon className="ml-auto size-(--bd-menu-chevron) text-menu-chevron" />
    </ContextMenuPrimitive.SubmenuTrigger>
  )
}

function ContextMenuSubContent({ alignOffset, sideOffset, ...props }: React.ComponentProps<typeof ContextMenuContent>) {
  // the IntelliJ popup of a submenu lines its first item up with its trigger, beside the popup's edge
  const ide = useShownLook() === "ide"
  return (
    <ContextMenuContent
      data-slot="context-menu-sub-content"
      alignOffset={alignOffset ?? (ide ? -6 : undefined)}
      side="right"
      sideOffset={sideOffset ?? (ide ? 2 : undefined)}
      {...props}
    />
  )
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
        "group/context-menu-checkbox-item relative flex min-h-(--bd-menu-item-h) cursor-default items-center gap-2 rounded-xl px-2 py-(--bd-menu-item-y) text-sm outline-hidden select-none not-ide:pr-8 focus:bg-menu-focus focus:text-menu-focus-foreground data-inset:pl-(--bd-menu-inset) data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg.lucide]:[stroke-width:var(--bd-icon-stroke)] [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      checked={checked}
      {...props}
    >
      {/* the check after the text in the classic look, in a slot before it in the IDE look */}
      <span className="pointer-events-none flex size-4 shrink-0 items-center justify-center text-icon-foreground not-ide:absolute not-ide:right-2 group-focus/context-menu-checkbox-item:text-menu-focus-icon">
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
        "group/context-menu-radio-item relative flex min-h-(--bd-menu-item-h) cursor-default items-center gap-2 rounded-xl px-2 py-(--bd-menu-item-y) text-sm outline-hidden select-none not-ide:pr-8 focus:bg-menu-focus focus:text-menu-focus-foreground data-inset:pl-(--bd-menu-inset) data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg.lucide]:[stroke-width:var(--bd-icon-stroke)] [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      {...props}
    >
      {/* the check after the text in the classic look, in a slot before it in the IDE look */}
      <span className="pointer-events-none flex size-4 shrink-0 items-center justify-center text-icon-foreground not-ide:absolute not-ide:right-2 group-focus/context-menu-radio-item:text-menu-focus-icon">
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
        // key caps in the classic look, the keys as text in the IDE look
        "ml-auto text-(length:--bd-menu-shortcut-text) tracking-(--bd-menu-shortcut-tracking) text-muted-foreground group-focus/context-menu-item:text-menu-focus-shortcut ide:pl-6 ide:font-normal ide:[&_[data-slot=kbd-group]]:gap-0.5 ide:[&_kbd]:h-auto ide:[&_kbd]:min-h-0 ide:[&_kbd]:min-w-0 ide:[&_kbd]:border-0 ide:[&_kbd]:bg-transparent ide:[&_kbd]:p-0 ide:[&_kbd]:text-(length:--bd-menu-shortcut-text) ide:[&_kbd]:font-normal ide:[&_kbd]:text-inherit ide:[&_kbd]:shadow-none",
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
