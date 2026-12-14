// local customisation: `DropdownMenu` closes when its view of the main window hides (`useCloseWhenViewHides`) and counts
// its openings for the items it shows (`useMenuOpenings`); its hover
// (a menu of the menubar, a submenu) opens it only with a move of the pointer (`hoverOpensOnMove`), and the trigger of a
// submenu moved from under a still pointer closes it only at the next move (`hoverClosesOnMove`); `controlKey` on
// `DropdownMenu`, the trigger named as the control of its root (`useControlRef`); the radius, edge, shadow, width and
// padding of the popup, the height, padding and focus of an item, its icons, the separators and the shortcuts are tokens
// of the look (src/index.css, "Looks"): the shadcn menu in the classic look (its zoom, the check after the text, key
// caps), the IntelliJ popup in the IDE look (8px radius, crisp edge and elevation shadow, 26px rows with the selection
// highlight, inset dividers, muted icons, no animation, the check in a slot before the text, shortcuts as text)
import * as React from "react"
import { Menu as MenuPrimitive } from "@base-ui/react/menu"
import { cn } from "cn"
import { ChevronRightIcon, CheckIcon } from "lucide-react"
import { useCloseWhenViewHides } from "@/hooks/useCloseWhenViewHides"
import { ControlKeyContext, useControlKey, useControlRef } from "@/hooks/useControlKey"
import { MenuOpeningContext, useMenuOpenings } from "@/hooks/useMenuOpenings"
import { useShownLook } from "@/hooks/useTheme"
import { hoverClosesOnMove, hoverOpensOnMove } from "@/lib/pointer-moves"
import { POPUP_MOTION } from "@/lib/popup-motion"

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
            "z-50 max-h-(--available-height) w-(--anchor-width) min-w-(--bd-dropdown-min-w) overflow-x-hidden overflow-y-auto rounded-(--bd-popup-radius) bg-popover p-(--bd-menu-pad) text-popover-foreground shadow-menu ring-1 ring-popup-border outline-none not-ide:data-closed:overflow-hidden",
            POPUP_MOTION,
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
      className={cn("px-2 py-1 text-xs font-(--bd-menu-label-weight) text-muted-foreground data-inset:pl-(--bd-menu-inset)", className)}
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
        "group/dropdown-menu-item relative flex min-h-(--bd-menu-item-h) cursor-default items-center gap-2 rounded-xl px-2 py-(--bd-menu-item-y) text-sm outline-hidden select-none focus:bg-menu-focus focus:text-menu-focus-foreground not-ide:not-data-[variant=destructive]:focus:**:text-accent-foreground data-inset:pl-(--bd-menu-inset) data-[variant=destructive]:text-destructive data-[variant=destructive]:focus:bg-menu-destructive-focus data-[variant=destructive]:focus:text-destructive data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg.lucide]:[stroke-width:var(--bd-icon-stroke)] [&_svg:not([class*='size-'])]:size-4 [&>svg]:text-icon-foreground focus:[&>svg]:text-menu-focus-icon data-[variant=destructive]:[&>svg]:text-destructive data-[variant=destructive]:focus:[&>svg]:text-destructive",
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
        "flex min-h-(--bd-menu-item-h) cursor-default items-center gap-2 rounded-xl px-2 py-(--bd-menu-item-y) text-sm outline-hidden select-none focus:bg-menu-focus focus:text-menu-focus-foreground not-ide:focus:**:text-accent-foreground data-inset:pl-(--bd-menu-inset) data-popup-open:bg-menu-focus data-popup-open:text-menu-focus-foreground data-open:bg-menu-focus data-open:text-menu-focus-foreground data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg.lucide]:[stroke-width:var(--bd-icon-stroke)] [&_svg:not([class*='size-'])]:size-4 [&>svg]:text-icon-foreground focus:[&>svg]:text-menu-focus-icon data-popup-open:[&>svg]:text-menu-focus-icon data-open:[&>svg]:text-menu-focus-icon",
        className,
      )}
      {...props}
    >
      {children}
      <ChevronRightIcon className="ml-auto size-(--bd-menu-chevron) text-menu-chevron" />
    </MenuPrimitive.SubmenuTrigger>
  )
}

function DropdownMenuSubContent({ align = "start", alignOffset, side = "right", sideOffset, className, ...props }: React.ComponentProps<typeof DropdownMenuContent>) {
  // the IntelliJ popup of a submenu lines its first item up with its trigger, beside the popup's edge
  const ide = useShownLook() === "ide"
  return (
    <DropdownMenuContent
      data-slot="dropdown-menu-sub-content"
      className={cn("w-auto min-w-(--bd-submenu-min-w)", className)}
      align={align}
      alignOffset={alignOffset ?? (ide ? -6 : -3)}
      side={side}
      sideOffset={sideOffset ?? (ide ? 2 : 0)}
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
        "group/dropdown-menu-checkbox-item relative flex min-h-(--bd-menu-item-h) cursor-default items-center gap-2 rounded-xl px-2 py-(--bd-menu-item-y) text-sm outline-hidden select-none not-ide:pr-8 focus:bg-menu-focus focus:text-menu-focus-foreground not-ide:focus:**:text-accent-foreground data-inset:pl-(--bd-menu-inset) data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg.lucide]:[stroke-width:var(--bd-icon-stroke)] [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      checked={checked}
      {...props}
    >
      <span
        // the check after the text in the classic look, in a slot before it in the IDE look
        className="pointer-events-none flex size-4 shrink-0 items-center justify-center text-icon-foreground not-ide:absolute not-ide:right-2 group-focus/dropdown-menu-checkbox-item:text-menu-focus-icon"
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
        "group/dropdown-menu-radio-item relative flex min-h-(--bd-menu-item-h) cursor-default items-center gap-2 rounded-xl px-2 py-(--bd-menu-item-y) text-sm outline-hidden select-none not-ide:pr-8 focus:bg-menu-focus focus:text-menu-focus-foreground not-ide:focus:**:text-accent-foreground data-inset:pl-(--bd-menu-inset) data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg.lucide]:[stroke-width:var(--bd-icon-stroke)] [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      {...props}
    >
      <span
        // the check after the text in the classic look, in a slot before it in the IDE look
        className="pointer-events-none flex size-4 shrink-0 items-center justify-center text-icon-foreground not-ide:absolute not-ide:right-2 group-focus/dropdown-menu-radio-item:text-menu-focus-icon"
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
  return (
    <MenuPrimitive.Separator data-slot="dropdown-menu-separator" className={cn("mx-(--bd-menu-separator-x) my-(--bd-menu-pad) h-px bg-menu-separator", className)} {...props} />
  )
}

function DropdownMenuShortcut({ className, ...props }: React.ComponentProps<"span">) {
  return (
    <span
      data-slot="dropdown-menu-shortcut"
      className={cn(
        // key caps in the classic look, the keys as text in the IDE look
        "ml-auto text-(length:--bd-menu-shortcut-text) tracking-(--bd-menu-shortcut-tracking) text-muted-foreground group-focus/dropdown-menu-item:text-menu-focus-shortcut ide:pl-6 ide:font-normal ide:[&_[data-slot=kbd-group]]:gap-0.5 ide:[&_kbd]:h-auto ide:[&_kbd]:min-h-0 ide:[&_kbd]:min-w-0 ide:[&_kbd]:border-0 ide:[&_kbd]:bg-transparent ide:[&_kbd]:p-0 ide:[&_kbd]:text-(length:--bd-menu-shortcut-text) ide:[&_kbd]:font-normal ide:[&_kbd]:text-inherit ide:[&_kbd]:shadow-none",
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
