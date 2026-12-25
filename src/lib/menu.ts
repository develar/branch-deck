import type { LucideIcon } from "lucide-react"
import type { ActionId, Exit } from "@/lib/bindings"
import { isMac } from "@/lib/platform"

/** Where an item was chosen: a surface that stays shows the spinner of the action it starts (`useIndicatorClaim`) */
export interface SelectContext {
  /** The key of the button that started it; null for a menu, a key or a toast, whose row shows the spinner */
  readonly surface: string | null
}

/**
 * The id of an item of a whole stack: `stack:` and the id of its action. "Stack ›" is a submenu of the menu of a branch,
 * which has the same actions (`ActionId` names an action, the subject says whose), and a key, the palette and the review
 * window find an item of a menu by its id, so S must never meet the start of the other subject
 */
export function stackItemId(action: ActionId | (string & {})): string {
  return `${STACK_ITEM_PREFIX}${action}`
}

const STACK_ITEM_PREFIX = "stack:"

/** The action the item `id` runs, of a branch or of a whole stack (`stackItemId`) alike */
export function actionOfItem(id: string | undefined): string | undefined {
  return id?.startsWith(STACK_ITEM_PREFIX) === true ? id.slice(STACK_ITEM_PREFIX.length) : id
}

/** The context of a choice in a menu, by a key or in a toast */
export const FROM_MENU: SelectContext = { surface: null }

/** Menu item; rendered by `MenuItems` in a context menu (`ContextMenuItems`) or a button's menu (`DropdownMenuItems`). */
export interface MenuItem {
  /**
   * Names the action across the surfaces that render it (a menu, the buttons of a popover or a footer), which pick
   * their items by it; the key of the item, else the label
   */
  id?: string
  label: string
  /**
   * The label in a column of steps (the Safe Push slot of a row and of an island header, the landing overview), where
   * the place says the rest and its hover the detail: "Retarget #7", "Awaiting Review"; `label` everywhere else
   */
  compactLabel?: string
  icon?: LucideIcon
  /**
   * When false, `MenuItems` omits the icon in context and dropdown menus of the IDE look (only landmark actions carry one
   * there) while buttons, the command palette and the menus of the classic look still use `icon`
   */
  menuIcon?: boolean
  disabled?: boolean
  /** Keyboard shortcut hints, e.g. `["mod", "c"]` */
  kbds?: string[]
  color?: "default" | "destructive"
  /** Shown on hover beside the item: what it does, or why it is disabled */
  description?: string
  /** A checkbox item ("Auto-sync on Focus"): `onSelect` toggles it */
  checked?: boolean
  /** The action runs in the session (`Availability.running`, `queued`): disabled, with the spinner where it was started */
  running?: boolean
  /** Not called for an item with `children` */
  onSelect: (context: SelectContext) => void
  /** Makes the item a submenu */
  children?: MenuItem[]
  /**
   * The titled section of a submenu it opens ("Whole Stack"): its run of adjacent children of the same section shows
   * after a separator under that title; the children before the first section show untitled
   */
  section?: string
  /**
   * A submenu that only gathers items of the menu in one place ("Stack ›"): a surface without submenus (the command
   * palette, the "⋯" of a review) names its items as they are, an item of a section by its title ("Whole Stack › …")
   */
  gathering?: boolean
  /**
   * The place it shares with the items that take it as the facts change ("Create Pull Request…" and "Open Pull
   * Request #7"): a menu open while one takes the other shows the new one there (`frozenMenuGroups`); its id otherwise
   */
  slot?: string
  /** The ways out of what disables it (`ActionState.exits`), which the menu shows under it (`withExits`) */
  exits?: readonly Exit[]
}

/** Groups are separated by a separator. */
export type MenuItemGroups = MenuItem[][]

/** A run of the children of a submenu in one section (`MenuItem.section`), untitled before the first one */
export interface MenuSection {
  readonly title: string | undefined
  readonly items: readonly MenuItem[]
}

/** The path of the items of a section in a command id: "whole-stack" of "Whole Stack" */
export function sectionPath(section: string): string {
  return section.toLowerCase().replaceAll(" ", "-")
}

/** The children of a submenu by their sections, in menu order */
export function menuSections(children: readonly MenuItem[]): MenuSection[] {
  const sections: { title: string | undefined; items: MenuItem[] }[] = []
  for (const child of children) {
    const last = sections.at(-1)
    if (last !== undefined && last.title === child.section) {
      last.items.push(child)
    } else {
      sections.push({ title: child.section, items: [child] })
    }
  }
  return sections
}

/** The key of an item among the items of its menu: its slot, else its id, else its label */
export function menuItemKey(item: MenuItem): string {
  return item.slot ?? item.id ?? item.label
}

/**
 * What a menu open since `opened` shows of its items `now`: the items as it opened, each in its place as it is now
 * (known by `menuItemKey`); an item that left stays there, disabled, and an item that came shows at the next open. So
 * the list never moves under a resting pointer while a fact arrives (a listing of GitHub, a sync that finds a conflict
 * and leads with "Fix Conflict…"): a click lands on the item it was aimed at, or on nothing
 */
export function frozenMenuGroups(opened: MenuItemGroups, now: MenuItemGroups): MenuItemGroups {
  const pool = itemPool(now.flat())
  return opened.map(group => group.map(item => frozenItem(item, pool)))
}

/** The items of `items` by their keys, each key's in the order of the menu */
function itemPool(items: readonly MenuItem[]): Map<string, MenuItem[]> {
  const pool = new Map<string, MenuItem[]>()
  for (const item of items) {
    const key = menuItemKey(item)
    pool.set(key, [...(pool.get(key) ?? []), item])
  }
  return pool
}

/** The item of the place of `opened` as it is now (its submenu frozen too), else `opened` disabled: it left */
function frozenItem(opened: MenuItem, pool: Map<string, MenuItem[]>): MenuItem {
  const now = pool.get(menuItemKey(opened))?.shift()
  if (now === undefined) {
    return { ...opened, disabled: true, running: false, children: undefined }
  }
  if (opened.children === undefined || now.children === undefined) {
    return now
  }
  const children = itemPool(now.children)
  return { ...now, children: opened.children.map(child => frozenItem(child, children)) }
}

/** Whether `groups` have an item */
export function hasMenuItems(groups: MenuItemGroups): boolean {
  return groups.some(group => group.length > 0)
}

/** The items of `groups` that act, the items of their submenus too, in menu order */
export function actingMenuItems(groups: MenuItemGroups): MenuItem[] {
  const acting = (item: MenuItem): MenuItem[] => (item.children === undefined ? [item] : item.children.flatMap(acting))
  return groups.flat().flatMap(acting)
}

/** The item `id` of `groups` that acts (not a submenu), also inside a submenu, as a menu lists it now */
export function findMenuItem(groups: MenuItemGroups, id: string): MenuItem | undefined {
  return actingMenuItems(groups).find(item => item.id === id)
}

/**
 * Runs the item `id` of `groups` as a click on it does, for a surface that is no menu (a key, the review window): an
 * item disabled now runs nothing and tells why (`onRefused`, with its `description`). Resolves to the item, undefined
 * when the groups have none.
 */
export function selectMenuItemById(groups: MenuItemGroups, id: string, context: SelectContext, onRefused: (item: MenuItem) => void): MenuItem | undefined {
  const item = findMenuItem(groups, id)
  if (item === undefined) {
    return undefined
  }
  if (item.disabled === true) {
    onRefused(item)
  } else {
    item.onSelect(context)
  }
  return item
}

/** The name of a key on a Mac and elsewhere: the symbols of macOS there, the words of Windows and Linux here */
const kbdNames: Record<string, readonly [mac: string, other: string]> = {
  // the primary modifier of the platform
  mod: ["⌘", "Ctrl"],
  ctrl: ["⌃", "Ctrl"],
  alt: ["⌥", "Alt"],
  shift: ["⇧", "Shift"],
  enter: ["↵", "Enter"],
  escape: ["Esc", "Esc"],
  delete: ["⌫", "Del"],
  arrowleft: ["←", "←"],
  arrowright: ["→", "→"],
  arrowup: ["↑", "↑"],
  arrowdown: ["↓", "↓"],
}

/**
 * What a `Kbd` of one key of `MenuItem.kbds` shows on the platform (`mac`): ⌘ or Ctrl for `mod`, a modifier, Enter
 * and Delete by their symbol on a Mac and by their word elsewhere, any other key in capitals
 */
export function kbdLabel(kbd: string, mac: boolean = isMac): string {
  return kbdNames[kbd]?.[mac ? 0 : 1] ?? kbd.toUpperCase()
}

/**
 * A key with its modifiers in one text, as one `Kbd` shows it and a description says it (`Shortcut: ⌘1`): on a Mac the
 * keys side by side (⌘1, ⌘↵, ⌥←), elsewhere joined by "+" (Ctrl+1, Ctrl+Enter, Alt+←)
 */
export function formatKbds(kbds: readonly string[], mac: boolean = isMac): string {
  return kbds.map(kbd => kbdLabel(kbd, mac)).join(mac ? "" : "+")
}

/**
 * The menu of a row inside its preview: an item that opens a form of the row, a dialog or a window closes the preview
 * first (`close`), a copy keeps it; a key hint stays only for the keys the preview handles itself (`keys`)
 */
export function toPreviewMenu(groups: MenuItemGroups, close: (() => void) | null, keys: ReadonlySet<string>): MenuItemGroups {
  const inPreview = (item: MenuItem): MenuItem => {
    const kbds = item.kbds?.every(kbd => keys.has(kbd)) === true ? item.kbds : undefined
    const keepsPreview = item.label.startsWith("Copy ")
    return {
      ...item,
      kbds,
      onSelect: keepsPreview
        ? item.onSelect
        : context => {
            close?.()
            item.onSelect(context)
          },
      ...(item.children !== undefined && { children: item.children.map(inPreview) }),
    }
  }
  return groups.map(group => group.map(inPreview))
}

/**
 * The `finalFocus` of a menu of a row, whose `popup` it was: an item that opens an inline form gives the focus to it; any
 * other gives it back to the trigger of the menu, so the keys of the row go on (Stop Waiting of the "⋯" by Enter among
 * them). True only while the focus is on the page or in this menu, its popup or a submenu of it (the popups of one root
 * of Base UI share its `data-rootownerid`): another menu that opened as this one closed keeps it. Escape on the "⋯" of
 * the island, then the right-click menu of a row within the exit of the first: the focus went back to the "⋯", whose
 * tooltip took the next Escape, so the right-click menu stayed open over the page (stack-island.spec.ts, 2026-10-30)
 */
export function focusBackFromMenu(popup: Element | null): boolean {
  const active = document.activeElement
  if (!(active instanceof HTMLElement) || active === document.body) {
    return true
  }
  const root = popup?.getAttribute("data-rootownerid")
  return root != null && active.closest("[data-rootownerid]")?.getAttribute("data-rootownerid") === root
}
