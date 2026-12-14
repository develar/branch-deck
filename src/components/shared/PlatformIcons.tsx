import type { ComponentType, SVGProps } from "react"
import { cn } from "cn"
import { ChevronsDownUpIcon, ChevronsUpDownIcon, GitBranchIcon, HistoryIcon as LucideHistoryIcon, InfoIcon, RefreshCwIcon, SettingsIcon as LucideSettingsIcon } from "lucide-react"
import { useShownLook } from "@/hooks/useTheme"

/*
 * Icons of the IntelliJ Platform New UI (`platform/icons/src/expui/` of intellij-community) in the IDE look, so the
 * controls that the IDE also has look as they do there: the 16 px grid, 1 px strokes, `currentColor` for `#6C707E`; in
 * the classic look the lucide icon of the same control, as everywhere else in the app (a structural swap,
 * docs/design/ui-theme.md "Looks"). Each takes the size of its place (`size-4` in a button) and the colour of its text;
 * `text-icon-foreground` gives the colour of the IDE in the IDE look and the colour of the text in the classic look.
 */

type PlatformIconProps = SVGProps<SVGSVGElement>

/** The icon of the look: `ide` in the IDE look, `classic` (lucide) in the classic look */
function LookIcon({ ide: Ide, classic: Classic, ...props }: PlatformIconProps & { ide: ComponentType<PlatformIconProps>; classic: ComponentType<PlatformIconProps> }) {
  return useShownLook() === "ide" ? <Ide {...props} /> : <Classic {...props} />
}

/** The icon named `name`, its file name in kebab case: `platform-icon platform-icon-<name>` say which one it is in the DOM */
function PlatformIcon({ name, className, children, ...props }: PlatformIconProps & { name: string }) {
  return (
    <svg viewBox="0 0 16 16" fill="none" aria-hidden className={cn("platform-icon", `platform-icon-${name}`, "shrink-0", className)} {...props}>
      {children}
    </svg>
  )
}

/** `expui/general/vcs.svg`: a branch */
function IdeBranchIcon({ className, ...props }: PlatformIconProps) {
  return (
    <PlatformIcon name="vcs" className={cn("size-4", className)} {...props}>
      <circle cx="4.5" cy="4" r="2" stroke="currentColor" />
      <path d="M4.5 11.5H8.5C9.60457 11.5 10.5 10.6046 10.5 9.5V8" stroke="currentColor" />
      <path d="M4.5 6.5L4.5 14.5" stroke="currentColor" strokeLinecap="round" strokeLinejoin="round" />
      <circle cx="10.5" cy="6" r="2" stroke="currentColor" />
    </PlatformIcon>
  )
}

/** `expui/general/refresh.svg`: Sync, Refresh */
function IdeRefreshIcon(props: PlatformIconProps) {
  return (
    <PlatformIcon name="refresh" {...props}>
      <path d="M2.5 9V8C2.5 4.96243 4.96243 2.5 8 2.5C9.10679 2.5 10.1372 2.82692 11 3.38947" stroke="currentColor" strokeLinecap="round" />
      <path d="M5 12.6105C5.86278 13.1731 6.89321 13.5 8 13.5C11.0376 13.5 13.5 11.0376 13.5 8V7" stroke="currentColor" strokeLinecap="round" />
      <path d="M0.49997 7.50027L2.5 9.5L4.49998 7.50023" stroke="currentColor" strokeLinecap="round" />
      <path d="M11.5 8.49982L13.5 6.5L15.5 8.49982" stroke="currentColor" strokeLinecap="round" />
    </PlatformIcon>
  )
}

/** `expui/general/history.svg`: Activity */
function IdeHistoryIcon(props: PlatformIconProps) {
  return (
    <PlatformIcon name="history" {...props}>
      <circle cx="8" cy="8" r="6.5" stroke="currentColor" />
      <path d="M8 5V8L10.5 9.5" stroke="currentColor" strokeLinecap="round" strokeLinejoin="round" />
    </PlatformIcon>
  )
}

/** `expui/general/settings.svg`: Settings */
function IdeSettingsIcon(props: PlatformIconProps) {
  return (
    <PlatformIcon name="settings" {...props}>
      <path
        fillRule="evenodd"
        clipRule="evenodd"
        d="M3.22655 4.36961C2.92233 4.76924 2.66735 5.20781 2.47037 5.67626L3.30992 7.0943C3.6406 7.65283 3.6406 8.34718 3.30992 8.9057L2.47037 10.3237C2.66736 10.7922 2.92233 11.2308 3.22656 11.6304L4.87261 11.6124C5.52165 11.6053 6.12297 11.9524 6.44133 12.5181L7.24899 13.953C7.49593 13.984 7.74792 14 8.00408 14C8.2602 14 8.51214 13.984 8.75904 13.9531L9.56671 12.5181C9.88507 11.9524 10.4864 11.6053 11.1354 11.6124L12.7816 11.6304C13.0858 11.2308 13.3408 10.7923 13.5377 10.3239L12.6981 8.9057C12.3674 8.34718 12.3674 7.65283 12.6981 7.0943L13.5377 5.67613C13.3408 5.20773 13.0858 4.76921 12.7816 4.36961L11.1354 4.38764C10.4864 4.39475 9.88507 4.04758 9.56671 3.48194L8.75904 2.04693C8.51214 2.01599 8.2602 2 8.00408 2C7.74792 2 7.49594 2.016 7.24899 2.04695L6.44133 3.48194C6.12297 4.04758 5.52165 4.39475 4.87261 4.38764L3.22655 4.36961ZM10.655 8.00001C10.655 9.46412 9.46811 10.651 8.004 10.651C6.5399 10.651 5.353 9.46412 5.353 8.00001C5.353 6.53591 6.5399 5.34902 8.004 5.34902C9.46811 5.34902 10.655 6.53591 10.655 8.00001ZM4.88356 3.3877C5.16752 3.39081 5.4306 3.23892 5.56988 2.99146L6.43817 1.44875C6.54914 1.25159 6.7401 1.1101 6.96387 1.07676C7.30327 1.0262 7.65062 1 8.00408 1C8.3575 1 8.7048 1.02619 9.04414 1.07674C9.26792 1.11007 9.45889 1.25157 9.56986 1.44873L10.4382 2.99146C10.5774 3.23892 10.8405 3.39081 11.1245 3.3877L12.8938 3.36832C13.1196 3.36585 13.3372 3.46012 13.4781 3.63661C13.9099 4.17766 14.2632 4.78416 14.5207 5.43884C14.6034 5.6491 14.5763 5.88489 14.4612 6.07931L13.5586 7.60376C13.4139 7.84811 13.4139 8.15189 13.5586 8.39625L14.4612 9.92069C14.5763 10.1151 14.6034 10.3509 14.5207 10.5612C14.2632 11.2158 13.9099 11.8223 13.4781 12.3634C13.3372 12.5399 13.1196 12.6342 12.8938 12.6317L11.1245 12.6123C10.8405 12.6092 10.5774 12.7611 10.4382 13.0085L9.56986 14.5513C9.45889 14.7484 9.26792 14.8899 9.04414 14.9233C8.7048 14.9738 8.3575 15 8.00408 15C7.65062 15 7.30327 14.9738 6.96387 14.9232C6.7401 14.8899 6.54914 14.7484 6.43817 14.5512L5.56988 13.0085C5.4306 12.7611 5.16752 12.6092 4.88356 12.6123L3.1144 12.6317C2.8886 12.6342 2.67096 12.5399 2.5301 12.3634C2.09822 11.8223 1.74489 11.2158 1.48738 10.561C1.40469 10.3508 1.43184 10.115 1.54695 9.92057L2.44942 8.39625C2.5941 8.15189 2.5941 7.84811 2.44942 7.60376L1.54695 6.07944C1.43184 5.88502 1.40469 5.64924 1.48738 5.43898C1.74489 4.78425 2.09822 4.1777 2.53009 3.63661C2.67096 3.46012 2.8886 3.36585 3.1144 3.36832L4.88356 3.3877ZM9.655 8.00001C9.655 8.91183 8.91582 9.65101 8.004 9.65101C7.09218 9.65101 6.353 8.91183 6.353 8.00001C6.353 7.08819 7.09218 6.34902 8.004 6.34902C8.91582 6.34902 9.655 7.08819 9.655 8.00001Z"
        fill="currentColor"
      />
    </PlatformIcon>
  )
}

/** `expui/status/infoOutline.svg`: the trigger of a help popover */
function IdeInfoOutlineIcon(props: PlatformIconProps) {
  return (
    <PlatformIcon name="info-outline" {...props}>
      <path
        fillRule="evenodd"
        clipRule="evenodd"
        d="M8 1C4.13401 1 1 4.13401 1 8C1 11.866 4.13401 15 8 15C11.866 15 15 11.866 15 8C15 4.13401 11.866 1 8 1ZM8 2C4.68629 2 2 4.68629 2 8C2 11.3137 4.68629 14 8 14C11.3137 14 14 11.3137 14 8C14 4.68629 11.3137 2 8 2Z"
        fill="currentColor"
      />
      <path d="M7 11C7 11.5523 7.44772 12 8 12C8.55228 12 9 11.5523 9 11L9 8C9 7.44771 8.55228 7 8 7C7.44771 7 7 7.44772 7 8L7 11Z" fill="currentColor" />
      <path d="M8 4C7.44771 4 7 4.44772 7 5C7 5.55228 7.44771 6 8 6C8.55228 6 9 5.55228 9 5C9 4.44772 8.55228 4 8 4Z" fill="currentColor" />
    </PlatformIcon>
  )
}

/** `expui/general/expandAll.svg`: Expand all */
function IdeExpandAllIcon(props: PlatformIconProps) {
  return (
    <PlatformIcon name="expand-all" {...props}>
      <path d="M4.5 5.5L8 2L11.5 5.5" stroke="currentColor" strokeLinecap="round" strokeLinejoin="round" />
      <path d="M4.5 10.5L8 14L11.5 10.5" stroke="currentColor" strokeLinecap="round" strokeLinejoin="round" />
    </PlatformIcon>
  )
}

/** `expui/general/collapseAll.svg`: Collapse all */
function IdeCollapseAllIcon(props: PlatformIconProps) {
  return (
    <PlatformIcon name="collapse-all" {...props}>
      <path d="M4.5 2.5L8 6L11.5 2.5" stroke="currentColor" strokeLinecap="round" strokeLinejoin="round" />
      <path d="M4.5 13.5L8 10L11.5 13.5" stroke="currentColor" strokeLinecap="round" strokeLinejoin="round" />
    </PlatformIcon>
  )
}

/** A branch: the name cell of a row without commits, the slot of a collapsed row of the IDE look */
export function BranchIcon(props: PlatformIconProps) {
  return <LookIcon ide={IdeBranchIcon} classic={GitBranchIcon} {...props} />
}

/** Sync, Refresh */
export function RefreshIcon(props: PlatformIconProps) {
  return <LookIcon ide={IdeRefreshIcon} classic={RefreshCwIcon} {...props} />
}

/** Activity */
export function HistoryIcon(props: PlatformIconProps) {
  return <LookIcon ide={IdeHistoryIcon} classic={LucideHistoryIcon} {...props} />
}

/** Settings */
export function SettingsIcon(props: PlatformIconProps) {
  return <LookIcon ide={IdeSettingsIcon} classic={LucideSettingsIcon} {...props} />
}

/** The trigger of a help popover */
export function InfoOutlineIcon(props: PlatformIconProps) {
  return <LookIcon ide={IdeInfoOutlineIcon} classic={InfoIcon} {...props} />
}

/** Expand all */
export function ExpandAllIcon(props: PlatformIconProps) {
  return <LookIcon ide={IdeExpandAllIcon} classic={ChevronsUpDownIcon} {...props} />
}

/** Collapse all */
export function CollapseAllIcon(props: PlatformIconProps) {
  return <LookIcon ide={IdeCollapseAllIcon} classic={ChevronsDownUpIcon} {...props} />
}
