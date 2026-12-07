import { useEffect, useState } from "react"
import { PlusIcon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { CompanionsSetting } from "@/components/settings/CompanionsSetting"
import { ConfigChoices, ConfigTextField, ScopedConfigSections } from "@/components/settings/ConfigControls"
import { ScopedConfigRow } from "@/components/settings/ScopedConfigRow"
import { SettingsSection } from "@/components/settings/SettingRow"
import { useConfigDraft } from "@/hooks/useConfigDraft"
import type { ScopedConfig } from "@/hooks/useScopedConfig"
import { useSettingsScope } from "@/hooks/useSettingsScope"
import { useWindowFocus } from "@/hooks/useWindowFocus"
import type { ConfigSetting, LandingDefault, LandingSetting, RepositoryConfig } from "@/lib/bindings"
import { commands } from "@/lib/bindings"
import {
  DEFAULT_PUSH_SIZE_LIMIT,
  LANDING_ROUTES,
  describeDefaultLanding,
  describeDetectedGitHubRepository,
  detectedGitHubRepositoryText,
  everyRepositoryValue,
  invalidGitHubRepositoryReason,
  invalidPushSizeLimitReason,
  isValidGitHubRepository,
  isValidPushSizeLimit,
  landingRouteLabel,
} from "@/lib/repository-config"

const ROUTE_CHOICES = LANDING_ROUTES.map(({ setting, label }) => ({ value: setting, label }))

/**
 * Settings → Landing (openspec/specs/repository/settings/spec.md#landing): how the work lands into master. A repository has its
 * route ("Land by", `branchdeck.landing`), the GitHub repository of its pull requests and its companions, which land in
 * an order with it; the push size limit is a value of every repository that one may override; the API of Patronus a
 * setting of the app, on "All repositories"
 */
export function LandingPage() {
  const { scope, setScope, path, name } = useSettingsScope()
  return (
    <ScopedConfigSections>
      {(config, scoped) => (
        <>
          <SettingsSection title="Route into master" description="How the work of the repository lands into master, in the app and brd">
            {scope === "all" ? (
              <p className="flex flex-wrap items-center gap-x-1 text-xs text-muted-foreground" data-testid="landing-per-repository">
                {path === ""
                  ? "Select a repository to set its route into master, its GitHub repository and its companions"
                  : "The route into master, the GitHub repository and the companions are set for each repository"}
                {path !== "" && (
                  <Button variant="link" size="xs" className="px-1" onClick={() => setScope("repository")}>
                    {`Open ${name}`}
                  </Button>
                )}
              </p>
            ) : (
              <>
                <LandingRouteRow config={config} scoped={scoped} />
                <GitHubRepositoryRow config={config} scoped={scoped} />
              </>
            )}
          </SettingsSection>
          {scope === "repository" && config !== null && (
            <SettingsSection title="Companions" description="Repositories whose branches land in an order with this one, in the app and brd">
              <CompanionsSetting path={path} config={config} showWritten={scoped.read.showWritten} />
            </SettingsSection>
          )}
          <SettingsSection title="Push" description="A push of the app or brd that adds more files is refused before it is sent">
            <PushSizeLimitRow config={config} scoped={scoped} />
          </SettingsSection>
          <SettingsSection
            title="Safe Push When Approved"
            description="Whose approval starts a Safe Push by itself: Safe Push opens the pull request, and the app starts it once they approve"
          >
            <AutoSafePushGroupsRow config={config} scoped={scoped} />
          </SettingsSection>
        </>
      )}
    </ScopedConfigSections>
  )
}

/** The route an unset `branchdeck.landing` means, with why, as a line names it */
function defaultRouteText(landingDefault: LandingDefault): string {
  return `${landingRouteLabel(landingDefault.route)}, the default ${landingDefault.patronusDefault ? "on Space or its GitHub mirror" : "off Patronus"}`
}

/**
 * "Land by": Safe Push · Push · Pull Request, the route in effect pressed (the default of the host of `origin` while no
 * config names it, which the line under it says; a click on it names it), written to `.git/config` only. The main window
 * syncs after a write (`repository_config_changed`), so its rows take the steps of the route
 */
function LandingRouteRow({ config, scoped }: { config: RepositoryConfig | null; scoped: ScopedConfig }) {
  const landingDefault = config?.landingDefault ?? null
  const route = config === null ? null : (config.landing.value ?? config.landingDefault.route)
  return (
    <ScopedConfigRow<LandingSetting | null>
      configKey="landing"
      label="Land by"
      description={LANDING_ROUTES.find(it => it.setting === route)?.description ?? ""}
      setting={config?.landing ?? null}
      words={{
        valueText: value => (value === null ? (landingDefault === null ? "" : defaultRouteText(landingDefault)) : landingRouteLabel(value)),
        repositoryOnly: { defaultText: landingDefault === null ? null : describeDefaultLanding(landingDefault) },
      }}
      busy={scoped.writing}
      onReset={() => void scoped.write({ key: "landing", value: null })}
      focusKey="landing"
      control={({ disabled, labelId }) => (
        <ConfigChoices<LandingSetting>
          choices={ROUTE_CHOICES}
          value={route}
          disabled={disabled}
          labelId={labelId}
          // the default pressed while unset: a click names it in the config
          namesPressed={config?.landing.localSet !== true}
          onChange={value => void scoped.write({ key: "landing", value })}
        />
      )}
    />
  )
}

/** "GitHub repository" (`owner/name`): where pull requests are opened; the detected one while no config names it */
function GitHubRepositoryRow({ config, scoped }: { config: RepositoryConfig | null; scoped: ScopedConfig }) {
  const { path } = useSettingsScope()
  const setting = config?.githubRepository ?? null
  const detected = config?.detectedGithubRepository ?? null
  const draft = useConfigDraft({
    path,
    shown: setting?.localSet === true ? (setting.value ?? "") : "",
    normalize: typing => typing.trim(),
    invalidReason: value => (isValidGitHubRepository(value) ? null : invalidGitHubRepositoryReason(value)),
    write: value => scoped.write({ key: "githubRepository", value }),
    notSaved: scoped.notSaved("githubRepository", "landing"),
  })
  return (
    <ScopedConfigRow<string | null>
      configKey="githubRepository"
      label="GitHub repository"
      description="Where pull requests are opened"
      setting={setting}
      words={{
        valueText: value => value ?? detectedGitHubRepositoryText(detected),
        repositoryOnly: { defaultText: config === null ? null : describeDetectedGitHubRepository(detected) },
      }}
      busy={scoped.writing}
      onReset={() => void scoped.write({ key: "githubRepository", value: null })}
      error={draft.error}
      control={({ fieldDisabled }) => (
        <ConfigTextField
          draft={draft}
          label="GitHub repository"
          placeholder={(setting?.localSet === true ? null : setting?.value) ?? detected?.fullName ?? "owner/name"}
          disabled={fieldDisabled}
          focusKey="githubRepository"
        />
      )}
    />
  )
}

/**
 * "Push size limit" (`branchdeck.pushSizeLimit`, docs/design/git-operations.md "Push size"): a push that adds more
 * files is refused before it is sent; a size, 0 or off, refused in place as the backend would (`isValidPushSizeLimit`).
 * A write syncs nothing: a push reads the limit as it starts
 */
function PushSizeLimitRow({ config, scoped }: { config: RepositoryConfig | null; scoped: ScopedConfig }) {
  const setting = config?.pushSizeLimit ?? null
  const { scope, every, draft } = useEveryRepositoryText(setting, scoped, "pushSizeLimit", value => (isValidPushSizeLimit(value) ? null : invalidPushSizeLimitReason(value)))
  return (
    <ScopedConfigRow<string | null>
      configKey="pushSizeLimit"
      label="Push size limit"
      description="A size such as 50M or 1G, 0 or off for none"
      setting={setting}
      words={{ valueText: value => value ?? DEFAULT_PUSH_SIZE_LIMIT }}
      busy={scoped.writing}
      onReset={() => void scoped.write({ key: "pushSizeLimit", value: null })}
      error={draft.error}
      control={({ fieldDisabled }) => (
        <ConfigTextField
          draft={draft}
          label="Push size limit"
          placeholder={scope === "all" ? DEFAULT_PUSH_SIZE_LIMIT : (every ?? DEFAULT_PUSH_SIZE_LIMIT)}
          disabled={fieldDisabled}
          focusKey="pushSizeLimit"
          className="w-32"
        />
      )}
    />
  )
}

/**
 * "Start by itself once approved by" (`branchdeck.autoSafePushGroups`, openspec/specs/branch/patronus/spec.md#safe-push-when-approved):
 * the code-owner groups whose approval starts a Safe Push by itself, comma-separated as Patronus names them; empty, the
 * default, starts nothing by itself, which the field says by no example of a group. Under it the groups Patronus names
 * for the branches of the repository that the field doesn't name yet (`useReviewGroups`), each a button that adds it
 * and saves at once. A write syncs the main window: the next step reads it with the route into master
 */
function AutoSafePushGroupsRow({ config, scoped }: { config: RepositoryConfig | null; scoped: ScopedConfig }) {
  const setting = config?.autoSafePushGroups ?? null
  const { scope, path, every, draft } = useEveryRepositoryText(setting, scoped, "autoSafePushGroups", () => null)
  const named = draft.value.trim()
  const offered = useReviewGroups(path, named)
  return (
    <ScopedConfigRow<string | null>
      configKey="autoSafePushGroups"
      label="Start by itself once approved by"
      description="Code-owner groups as Patronus names them, comma-separated, such as Editor Core; another team's approval stays your call"
      setting={setting}
      words={{ valueText: value => value ?? "Nobody: every Safe Push waits for you" }}
      busy={scoped.writing}
      onReset={() => void scoped.write({ key: "autoSafePushGroups", value: null })}
      error={draft.error}
      control={({ fieldDisabled }) => (
        <ConfigTextField
          draft={draft}
          label="Start by itself once approved by"
          placeholder={scope === "all" ? NOBODY : (every ?? NOBODY)}
          disabled={fieldDisabled}
          focusKey="autoSafePushGroups"
          className="w-64"
        />
      )}
      below={({ disabled }) =>
        offered.length > 0 && (
          <div className="flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground" data-testid="setting-autoSafePushGroups-offers">
            <span>Patronus names for your branches:</span>
            {offered.map(group => (
              <Button
                key={group}
                variant="outline"
                size="xs"
                disabled={disabled}
                aria-label={`Add ${group}`}
                onClick={() => draft.apply(named === "" ? group : `${named}, ${group}`)}
              >
                <PlusIcon data-icon="inline-start" />
                {group}
              </Button>
            ))}
          </div>
        )
      }
    />
  )
}

/** The field of the groups without a value: nobody's approval starts a Safe Push by itself */
const NOBODY = "Nobody"

/**
 * The groups Patronus names for the branches of the open sessions of the repository at `path` that `named` (the line of
 * the field) doesn't name, as Rust answers them (`get_review_groups`): asked again with each change of the line and as
 * the window gets the focus, since the main window may have learned more meanwhile; none without a repository
 */
function useReviewGroups(path: string, named: string): readonly string[] {
  const [read, setRead] = useState<{ key: string; groups: readonly string[] } | null>(null)
  const [askCount, setAskCount] = useState(0)
  useWindowFocus(() => setAskCount(count => count + 1))
  const key = `${path}\n${named}`
  useEffect(() => {
    if (path === "") {
      return
    }
    let current = true
    void commands.getReviewGroups({ repositoryPath: path, named }).then(result => {
      if (current) {
        setRead({ key: `${path}\n${named}`, groups: result.status === "ok" ? result.data : [] })
      }
    })
    return () => {
      current = false
    }
  }, [path, named, askCount])
  return read !== null && read.key === key ? read.groups : NO_GROUPS
}

const NO_GROUPS: readonly string[] = []

/**
 * The draft of a text of every repository that one may override (`setting` of `key` on Settings → Landing): on All
 * repositories the global value, on a repository its own; with the value of every repository and the scope shown
 */
function useEveryRepositoryText(
  setting: ConfigSetting<string | null> | null,
  scoped: ScopedConfig,
  key: "pushSizeLimit" | "autoSafePushGroups",
  invalidReason: (value: string) => string | null,
) {
  const { scope, path } = useSettingsScope()
  const every = setting === null ? null : everyRepositoryValue(setting).value
  const shown = setting === null ? "" : scope === "all" ? (every ?? "") : setting.localSet ? (setting.value ?? "") : ""
  const draft = useConfigDraft({
    path,
    shown,
    normalize: typing => typing.trim(),
    invalidReason,
    write: value => scoped.write({ key, value }),
    notSaved: scoped.notSaved(key, "landing"),
  })
  return { scope, path, every, draft }
}
