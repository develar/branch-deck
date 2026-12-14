import { MonitorIcon, MoonIcon, RotateCwIcon, SunIcon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Kbd, KbdGroup } from "@/components/ui/kbd"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { FieldGroup } from "@/components/layout/FieldGroup"
import { SettingRow, SettingsSection } from "@/components/settings/SettingRow"
import { zoomMenuItems } from "@/lib/main-menu"
import { formatKbds, FROM_MENU, kbdLabel } from "@/lib/menu"
import type { MenuItem } from "@/lib/menu"
import { isMac } from "@/lib/platform"
import { restartBranchDeck } from "@/lib/restart"
import type { Look, Theme } from "@/lib/theme"
import { titleBar } from "@/lib/title-bar"
import type { NativeTitleBarReason } from "@/lib/title-bar"
import { setLook, setSystemTitleBar, setTheme, useAppSettings } from "@/stores/settings/appSettings"

/** Settings → Appearance: the theme, the look and the zoom of every window; off macOS, the system title bar */
export function AppearancePage() {
  return (
    <>
      <SettingsSection title="Theme" description="The colours of every window: as the system, light or dark">
        <ThemePicker />
      </SettingsSection>
      <SettingsSection title="Look" description="The density and the surfaces of the windows of the app; a view of the IDE always shows IDE">
        <LookPicker />
      </SettingsSection>
      <SettingsSection title="Zoom" description="The size of the text and the controls in every window, also in the View menu">
        <ZoomStepper />
      </SettingsSection>
      {!isMac && (
        <SettingsSection title="Title bar" description="The title bar of the windows">
          <SystemTitleBarSwitch />
        </SettingsSection>
      )}
    </>
  )
}

const themes: ReadonlyArray<Choice<Theme>> = [
  { value: "system", label: "System", icon: MonitorIcon },
  { value: "light", label: "Light", icon: SunIcon },
  { value: "dark", label: "Dark", icon: MoonIcon },
]

/** System · Light · Dark: every window changes at once (`useTheme`) */
function ThemePicker() {
  const current = useAppSettings(state => state.theme)
  return <ChoicePicker label="Theme" testId="setting-theme" choices={themes} current={current} onChoose={setTheme} />
}

const looks: ReadonlyArray<Choice<Look>> = [
  { value: "auto", label: "Default" },
  { value: "classic", label: "Classic" },
  { value: "ide", label: "IDE" },
]

/** Default · Classic · IDE: every window of the app changes at once (`useTheme`); a view of the IDE keeps the IDE look */
function LookPicker() {
  const current = useAppSettings(state => state.look)
  return <ChoicePicker label="Look" testId="setting-look" choices={looks} current={current} onChoose={setLook} />
}

/** A choice of a picker: its value, its label, its icon */
interface Choice<T extends string> {
  readonly value: T
  readonly label: string
  readonly icon?: typeof SunIcon
}

/** One of a few values as pressed buttons; a press of the pressed one keeps it */
function ChoicePicker<T extends string>({
  label,
  testId,
  choices,
  current,
  onChoose,
}: {
  label: string
  testId: string
  choices: ReadonlyArray<Choice<T>>
  current: T
  onChoose: (value: T) => void
}) {
  return (
    <ToggleGroup
      aria-label={label}
      data-testid={testId}
      className="self-start"
      variant="outline"
      size="sm"
      spacing={0}
      value={[current]}
      onValueChange={next => {
        const chosen = choices.find(choice => choice.value !== current && next.includes(choice.value))
        if (chosen !== undefined) {
          onChoose(chosen.value)
        }
      }}
    >
      {choices.map(({ value, label: choiceLabel, icon: Icon }) => (
        <ToggleGroupItem key={value} value={value}>
          {Icon !== undefined && <Icon data-icon="inline-start" />}
          {choiceLabel}
        </ToggleGroupItem>
      ))}
    </ToggleGroup>
  )
}

/** Zoom Out · the level · Zoom In, then Actual Size: the items of the View menu, which run the same command */
function ZoomStepper() {
  const zoom = useAppSettings(state => state.zoom)
  const items = new Map(zoomMenuItems().map(item => [item.id, item]))
  return (
    <div className="flex items-center gap-2" data-testid="setting-zoom">
      <FieldGroup>
        <ZoomButton item={items.get("zoom_out")!} />
        <span className="inline-flex h-7 min-w-14 items-center justify-center border border-input px-2 text-sm tabular-nums" data-testid="setting-zoom-level">
          {`${Math.round(zoom * 100)}%`}
        </span>
        <ZoomButton item={items.get("zoom_in")!} />
      </FieldGroup>
      <ZoomButton item={items.get("zoom_reset")!} />
    </div>
  )
}

/** An item of the View menu as a button: its icon (else its label), its keys in the tooltip */
function ZoomButton({ item }: { item: MenuItem }) {
  const Icon = item.icon
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            variant="outline"
            size={Icon === undefined ? "sm" : "icon-sm"}
            aria-label={Icon === undefined ? undefined : item.label}
            onClick={() => item.onSelect(FROM_MENU)}
          />
        }
      >
        {Icon === undefined ? item.label : <Icon />}
      </TooltipTrigger>
      <TooltipContent className="flex items-center gap-1.5" description={item.kbds === undefined ? false : `Shortcut: ${formatKbds(item.kbds)}`}>
        {item.label}
        {item.kbds !== undefined && (
          <KbdGroup>
            {item.kbds.map(kbd => (
              <Kbd key={kbd}>{kbdLabel(kbd)}</Kbd>
            ))}
          </KbdGroup>
        )}
      </TooltipContent>
    </Tooltip>
  )
}

/** Why the system title bar stays whatever the setting says (`titleBar.reason`) */
const fixedTitleBarReasons: Partial<Record<NativeTitleBarReason, string>> = {
  wsl: "WSL draws the frame of its windows",
  "tiling-wm": "A tiling window manager draws the titles",
  "no-desktop": "The desktop is unknown (no XDG_CURRENT_DESKTOP)",
  env: "Set by BRANCH_DECK_NATIVE_TITLE_BAR",
}

/**
 * The system title bar and menu bar instead of the page's (IntelliJ's "Merge main menu with window title", inverted).
 * The backend decides at startup, so a change applies after a restart; where the system title bar is fixed the switch
 * is on, disabled, and says why.
 */
function SystemTitleBarSwitch() {
  const setting = useAppSettings(state => state.systemTitleBar)
  const fixedReason = titleBar.kind === "native" && titleBar.reason !== undefined ? fixedTitleBarReasons[titleBar.reason] : undefined
  // what the windows show now: the setting applies to the next start
  const showsSystem = titleBar.kind === "native"
  const pending = fixedReason === undefined && setting !== showsSystem
  return (
    <div className="flex flex-col gap-2">
      <SettingRow
        testId="setting-systemTitleBar"
        label="Use the system title bar"
        description={fixedReason ?? "The title bar and the menu bar of the system, instead of the window buttons and ☰ in the toolbar"}
        checked={fixedReason !== undefined || setting}
        disabled={fixedReason !== undefined}
        onCheckedChange={setSystemTitleBar}
      />
      {pending && (
        <p className="flex items-center gap-2 pl-10 text-xs text-muted-foreground" data-testid="setting-systemTitleBar-restart">
          Applies after a restart
          <Button
            size="xs"
            variant="outline"
            onClick={() => {
              // the backend's writer saves the setting before the restart, whose new process reads the file
              restartBranchDeck(setting)
            }}
          >
            <RotateCwIcon data-icon="inline-start" />
            Restart
          </Button>
        </p>
      )}
    </div>
  )
}
