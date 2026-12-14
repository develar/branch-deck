import { Fragment, useContext, useState } from "react"
import type { ComponentType, ReactNode } from "react"
import { cn } from "cn"
import { ChevronRightIcon } from "lucide-react"
import { Kbd, KbdGroup } from "@/components/ui/kbd"
import { Spinner } from "@/components/ui/spinner"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { MenuOpeningContext } from "@/hooks/useMenuOpenings"
import { useShownLook } from "@/hooks/useTheme"
import { FROM_MENU, frozenMenuGroups, hasMenuItems, kbdLabel, menuItemKey, menuSections } from "@/lib/menu"
import type { MenuItem, MenuItemGroups } from "@/lib/menu"

/**
 * The primitives a menu is built of: those of `context-menu.tsx` (the right-click menu) or of `dropdown-menu.tsx` (a
 * button's menu). Both are Base UI menus with the same parts.
 */
export interface MenuComponents {
  Group: ComponentType<{ children: ReactNode }>
  /** The title of a section of a submenu (`MenuItem.section`), inside its group */
  Label: ComponentType<{ children: ReactNode }>
  /** Without children when it is the `render` element of a tooltip trigger, which passes them */
  Item: ComponentType<{ disabled?: boolean; variant?: "default" | "destructive"; className?: string; onClick?: () => void; children?: ReactNode }>
  Separator: ComponentType
  Shortcut: ComponentType<{ children: ReactNode }>
  Sub: ComponentType<{ children: ReactNode }>
  SubTrigger: ComponentType<{ disabled?: boolean; className?: string; children: ReactNode }>
  SubContent: ComponentType<{ children: ReactNode }>
  /** A checkbox item (`MenuItem.checked`); a menu without one renders a plain item */
  CheckboxItem?: ComponentType<{ checked: boolean; disabled?: boolean; closeOnClick?: boolean; onCheckedChange: () => void; children?: ReactNode }>
}

/**
 * Renders groups of menu items, separated by separators, inside the content of a menu built of `components`. While the
 * menu shows, its list doesn't move (`frozenMenuGroups`): each item stays in its place as it changes, one that leaves
 * stays there disabled until the menu closes, and one that comes shows at the next open, so a fact that arrives under a
 * resting pointer (a listing of GitHub, a sync that finds a conflict) never moves the item a click is aimed at. A menu
 * opened again (`MenuOpeningContext`) or before its items came takes them anew. A group is known by its item that opens
 * a submenu, else by its first item (`groupKey`): an open submenu stays mounted under the pointer.
 */
export function MenuItems({ groups, components }: { groups: MenuItemGroups; components: MenuComponents }) {
  const { Group, Separator } = components
  const opening = useContext(MenuOpeningContext)
  const [opened, setOpened] = useState({ opening, groups })
  // the menu opened again (its popup kept as it faded out), or before its items came: the list starts from these
  if (opened.opening !== opening || (!hasMenuItems(opened.groups) && hasMenuItems(groups))) {
    setOpened({ opening, groups })
  }
  const nonEmpty = frozenMenuGroups(opened.groups, groups).filter(group => group.length > 0)
  // every item shows its icon in the classic look; the IDE look shows only the icons of the landmark actions, as an
  // IntelliJ popup, and reserves their 16px rail when any item of the menu has one, so the labels line up
  const landmarks = useShownLook() === "ide"
  const reserveIcon = landmarks && nonEmpty.some(group => group.some(item => hasLeadingIndicator(item, landmarks)))
  return nonEmpty.map((group, groupIndex) => (
    <Fragment key={groupKey(group)}>
      {groupIndex > 0 && <Separator />}
      <Group>
        {group.map(item => (
          <MenuEntry key={itemKey(item)} item={item} components={components} landmarks={landmarks} reserveIcon={reserveIcon} />
        ))}
      </Group>
    </Fragment>
  ))
}

/** The key of a group of a menu: its item that opens a submenu (what may be open), else its first item */
function groupKey(group: readonly MenuItem[]): string {
  const item = group.find(entry => entry.children !== undefined) ?? group[0]
  return item === undefined ? "" : itemKey(item)
}

/** The key of an item among its siblings */
function itemKey(item: MenuItem): string {
  return menuItemKey(item)
}

/**
 * Whether `item` shows its icon inside a menu: every icon in the classic look; with `landmarks` (the IDE look) a submenu
 * shows none and a secondary action opts out with `menuIcon: false`
 */
function showsMenuIcon(item: MenuItem, landmarks: boolean): boolean {
  return item.icon !== undefined && (!landmarks || (item.children === undefined && item.menuIcon !== false))
}

/** Whether `item` occupies the leading 16px icon rail in a menu */
function hasLeadingIndicator(item: MenuItem, landmarks: boolean): boolean {
  return showsMenuIcon(item, landmarks) || item.running === true || item.checked !== undefined
}

function MenuEntry({ item, components, landmarks, reserveIcon }: { item: MenuItem; components: MenuComponents; landmarks: boolean; reserveIcon: boolean }) {
  const { Group, Label, Separator, Item, Shortcut, Sub, SubTrigger, SubContent, CheckboxItem } = components
  if (item.checked !== undefined && CheckboxItem !== undefined) {
    return (
      // closes as the other items and a native checkbox item do
      <CheckboxItem checked={item.checked} disabled={item.disabled} closeOnClick onCheckedChange={() => item.onSelect(FROM_MENU)}>
        <span className="truncate">{item.label}</span>
      </CheckboxItem>
    )
  }
  const leadingIcon =
    item.running === true ? (
      <Spinner />
    ) : showsMenuIcon(item, landmarks) && item.icon !== undefined ? (
      <item.icon />
    ) : reserveIcon ? (
      <span aria-hidden="true" className="size-4 shrink-0" />
    ) : null
  // a disabled submenu opens nothing: an item that says why on hover, as any disabled item
  if (item.children !== undefined && item.disabled !== true) {
    const subReserveIcon = landmarks && item.children.some(child => hasLeadingIndicator(child, landmarks))
    return (
      <Sub>
        <SubTrigger disabled={item.disabled}>
          {leadingIcon}
          <span className="truncate">{item.label}</span>
        </SubTrigger>
        <SubContent>
          {menuSections(item.children).map((section, index) => (
            <Fragment key={section.title ?? ""}>
              {index > 0 && <Separator />}
              <Group>
                {section.title !== undefined && <Label>{section.title}</Label>}
                {section.items.map(child => (
                  <MenuEntry key={itemKey(child)} item={child} components={components} landmarks={landmarks} reserveIcon={subReserveIcon} />
                ))}
              </Group>
            </Fragment>
          ))}
        </SubContent>
      </Sub>
    )
  }

  // a running action has the spinner in place of its icon
  const content = (
    <>
      {leadingIcon}
      <span className="truncate">{item.label}</span>
      {item.children !== undefined && <ChevronRightIcon className="ml-auto size-(--bd-menu-chevron) text-menu-chevron" />}
      {item.kbds && item.kbds.length > 0 && (
        <Shortcut>
          <KbdGroup>
            {item.kbds.map(kbd => (
              <Kbd key={kbd}>{kbdLabel(kbd)}</Kbd>
            ))}
          </KbdGroup>
        </Shortcut>
      )}
    </>
  )
  if (item.description === undefined) {
    return (
      <Item disabled={item.disabled} variant={item.color ?? "default"} onClick={() => item.onSelect(FROM_MENU)}>
        {content}
      </Item>
    )
  }
  return (
    <Tooltip
      onOpenChange={(open, details) => {
        // Escape closes the menu too, not only the description
        if (!open && details.reason === "escape-key") {
          details.allowPropagation()
        }
      }}
    >
      <TooltipTrigger
        render={
          <Item
            disabled={item.disabled}
            variant={item.color ?? "default"}
            // a disabled item says why on hover: it keeps the pointer (Base UI ignores the click)
            className={cn(item.disabled && "data-disabled:pointer-events-auto")}
            onClick={() => item.onSelect(FROM_MENU)}
          />
        }
      >
        {content}
      </TooltipTrigger>
      <TooltipContent side="inline-end">{item.description}</TooltipContent>
    </Tooltip>
  )
}
