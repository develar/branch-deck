import { Fragment, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react"
import { cn } from "cn"
import { FolderSearchIcon, PlusIcon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Select, SelectContent, SelectGroup, SelectItem, SelectLabel, SelectSeparator, SelectTrigger, SelectValue } from "@/components/ui/select"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { FieldGroup } from "@/components/layout/FieldGroup"
import { logError } from "@/lib/errors"
import { pathForms, resolveHomeDir, tildePath } from "@/lib/home-path"
import { observeSize } from "@/lib/observe-size"
import { formatRelativeTime } from "@/lib/time"
import { hasFolderDialog } from "@/lib/title-bar"
import { projectSections } from "@/presenters/repository-links"
import type { ProjectItem, ProjectSection } from "@/presenters/repository-links"
import { useBranchSyncField } from "@/stores/branch-sync"
import { browseRepository, selectProject, useRepository } from "@/stores/repository"
import { useRecentProjects } from "@/stores/settings/repositorySettings"
import { useRepositoryStateField } from "@/stores/settings/repositoryState"

interface RepositorySelectorProps {
  disabled?: boolean
}

interface ProjectOption extends ProjectItem {
  label: string
  value: string
  error?: string | null
}

interface ProjectOptionSection extends ProjectSection {
  items: ProjectOption[]
}

export function RepositorySelector({ disabled }: RepositorySelectorProps) {
  const [open, setOpen] = useState(false)
  const emptyMessageId = useId()
  const pathValidation = useRepository(state => state.pathValidation)
  const recentProjects = useRecentProjects(projects => projects)
  const companions = useBranchSyncField("companions", links => links)
  const homeDir = useHomeDir()
  const value = !pathValidation.valid && pathValidation.path ? pathValidation.path : (recentProjects[0]?.path ?? null)

  const sections = useMemo<ProjectOptionSection[]>(() => {
    const result = projectSections(value, companions, recentProjects).map(section => ({
      label: section.label,
      items: section.items.map(item => projectOption(item, homeDir)),
    }))

    // an invalid path is not added to recent projects, but it is shown as the current value together with its error
    if (!pathValidation.valid && pathValidation.path) {
      const invalidPath = pathValidation.path
      const invalidItem: ProjectOption = {
        project: { path: invalidPath },
        link: null,
        isRecent: false,
        label: formatPathWithTruncation(invalidPath, homeDir),
        value: invalidPath,
        // the message of the error, under the path
        error: pathValidation.errorDetails ?? pathValidation.error,
      }
      const [first, ...rest] = result
      return first === undefined ? [{ label: null, items: [invalidItem] }] : [{ ...first, items: [invalidItem, ...first.items] }, ...rest]
    }
    return result
  }, [value, companions, recentProjects, pathValidation, homeDir])

  const items = useMemo(() => sections.flatMap(section => section.items), [sections])

  const onValueChange = (newValue: string | null) => {
    if (!newValue) {
      logError("Cannot select a repository", new Error("the selector chose no repository"))
      return
    }
    // the path is validated explicitly on browse; an invalid saved path is reported on prefix load or sync
    const selected = items.find(item => item.value === newValue)
    if (selected?.link?.problem != null) {
      return
    }
    const project = selected?.project ?? { path: newValue }
    selectProject(project)
  }

  const hasError = !!pathValidation.error
  // the path the trigger shows is cut to its room: then its tooltip says it whole
  const [isPathCut, setPathCut] = useState(false)
  const shownPath = value === null ? null : tildePath(value, homeDir)
  // the IDE with one root: there is nothing to pick and no folder to add, so the root renders as an IDE filter chip
  // (`Root: ultimate`) with the full path in its tooltip
  if (!hasFolderDialog && !hasError && shownPath !== null && items.length === 1 && items[0]!.value === value) {
    const rootName = shownPath.split(/[/\\]/).filter(Boolean).at(-1) ?? shownPath
    return (
      <Tooltip>
        <TooltipTrigger
          render={<span className="ide-filter flex h-6 max-w-44 min-w-0 items-center gap-1 rounded-[4px] px-1.5 text-[13px] whitespace-nowrap" data-testid="repository-text" />}
        >
          <span className="ide-filter-key shrink-0 text-muted-foreground">Root:</span>
          <span className="truncate font-medium text-foreground">{rootName}</span>
        </TooltipTrigger>
        <TooltipContent description={shownPath}>
          <WrappedPath path={shownPath} />
        </TooltipContent>
      </Tooltip>
    )
  }
  return (
    // the selected path explains itself: the tooltip only invites to choose one or says why it fails
    <Tooltip disabled={value !== null && !hasError}>
      {/* gives way first on a narrow window */}
      <TooltipTrigger render={<FieldGroup className="min-w-0" />}>
        <Select items={items} value={value} onValueChange={onValueChange} disabled={disabled} open={open} onOpenChange={setOpen}>
          <Tooltip disabled={shownPath === null || hasError || !isPathCut}>
            <TooltipTrigger
              render={
                <SelectTrigger
                  size="sm"
                  className="w-3xs min-w-0 border-input bg-background"
                  aria-label="Repository"
                  aria-describedby={open && items.length === 0 ? emptyMessageId : undefined}
                  aria-invalid={hasError || undefined}
                />
              }
            >
              <SelectValue>{() => (shownPath === null ? "Select repository…" : <FittedPath path={shownPath} onCut={setPathCut} />)}</SelectValue>
            </TooltipTrigger>
            <TooltipContent description={shownPath ?? false}>{shownPath !== null && <WrappedPath path={shownPath} />}</TooltipContent>
          </Tooltip>
          <SelectContent
            alignItemWithTrigger={false}
            className="w-auto min-w-(--anchor-width)"
            data-testid="repository-selector-popup"
            footer={
              hasFolderDialog ? (
                <Button
                  variant="ghost"
                  size="xs"
                  className="w-full justify-start"
                  disabled={disabled}
                  onClick={() => {
                    setOpen(false)
                    void browseRepository()
                  }}
                >
                  <PlusIcon data-icon="inline-start" />
                  Add Repository…
                </Button>
              ) : undefined
            }
          >
            {items.length === 0 && (
              <div id={emptyMessageId} className="flex max-w-72 flex-col gap-1 p-3 text-sm">
                <p className="font-medium">{hasFolderDialog ? "No recent repositories" : "No repositories available"}</p>
                <p className="text-muted-foreground">
                  {hasFolderDialog ? "Use Add Repository… to open a Git repository. Repositories you open appear here." : "Open a Git repository in your IDE project."}
                </p>
              </div>
            )}
            {sections.map((section, index) => (
              <Fragment key={section.label ?? "recent"}>
                {index > 0 && <SelectSeparator />}
                {section.label === null ? (
                  section.items.map(item => renderProjectOption(item, homeDir))
                ) : (
                  <SelectGroup>
                    <SelectLabel>{section.label}</SelectLabel>
                    {section.items.map(item => renderProjectOption(item, homeDir))}
                  </SelectGroup>
                )}
              </Fragment>
            ))}
          </SelectContent>
        </Select>
        {/* the folder dialog of the host; none in the IDE, whose roots are the repositories of the selector */}
        {hasFolderDialog && (
          <Button
            variant="outline"
            size="icon-sm"
            disabled={disabled}
            aria-label="Open Repository"
            className={cn(hasError && "border-destructive/50 text-destructive hover:bg-destructive/10 hover:text-destructive")}
            data-testid="browse-repository-button"
            onClick={() => void browseRepository()}
          >
            <FolderSearchIcon />
          </Button>
        )}
      </TooltipTrigger>
      <TooltipContent>{pathValidation.error || "Select a Git repository to manage branches"}</TooltipContent>
    </Tooltip>
  )
}

function projectOption(item: ProjectItem, homeDir: string): ProjectOption {
  return {
    ...item,
    label: formatPathWithTruncation(item.project.path, homeDir),
    value: item.project.path,
    error: undefined,
  }
}

function renderProjectOption(item: ProjectOption, homeDir: string) {
  return (
    <SelectItem key={item.value} value={item.value} disabled={item.link?.problem != null}>
      <div className="flex flex-col">
        <div className="whitespace-nowrap">{item.label}</div>
        {item.error ? (
          <div className="truncate text-xs text-destructive">{item.error}</div>
        ) : item.link?.problem ? (
          <div className="truncate text-xs text-warning">{`Not readable: ${item.link.problem}`}</div>
        ) : (
          <LastSyncLine path={item.value} unsyncedPath={item.link === null ? undefined : tildePath(item.value, homeDir)} />
        )}
      </div>
    </SelectItem>
  )
}

function useHomeDir(): string {
  const [homeDir, setHomeDir] = useState("")
  useEffect(() => {
    let cancelled = false
    void resolveHomeDir().then(dir => {
      if (!cancelled) {
        setHomeDir(dir)
      }
    })
    return () => {
      cancelled = true
    }
  }, [])
  return homeDir
}

/** Shortens a path for the dropdown, keeping the project name and as many trailing segments as fit. */
function formatPathWithTruncation(path: string, homeDir: string, maxLength: number = 36): string {
  const formatted = tildePath(path, homeDir)
  if (formatted.length <= maxLength) {
    return formatted
  }

  const segments = formatted.split("/").filter(it => it.length > 0)
  if (segments.length === 0) {
    return formatted
  }

  const projectName = segments[segments.length - 1]!
  // if the project name alone is too long, truncate it
  if (projectName.length > maxLength - 1) {
    return "…" + projectName.slice(-(maxLength - 1))
  }

  // build the path from the end, keeping as much as possible
  let result = projectName
  let i = segments.length - 2
  while (i >= 0) {
    const newSegment = segments[i]! + "/"
    // reserve space for "…/" at the beginning
    if (result.length + newSegment.length + 2 > maxLength) {
      const remainingSpace = maxLength - result.length - 2
      if (remainingSpace > 0 && i === 0 && segments[0]!.length <= remainingSpace) {
        // the first segment fits
        result = segments[0]! + "/…/" + result
      } else {
        result = "…/" + result
      }
      break
    }
    result = newSegment + result
    i--
  }
  return result
}

/**
 * The path in its room, cut at a separator (`pathForms`): the whole path where it fits, else as many of its last
 * segments as fit behind "…", at last the name alone, which its end cuts. The forms are measured in the font of the
 * trigger, once and again when a font loads, by a probe that lives only while it measures (no form stays in the page);
 * the room on every resize, so a room that moves picks another form, never a cut in a segment
 */
function FittedPath({ path, onCut }: { path: string; onCut: (isCut: boolean) => void }) {
  const forms = useMemo(() => pathForms(path), [path])
  const roomRef = useRef<HTMLSpanElement>(null)
  const [shown, setShown] = useState(0)
  useLayoutEffect(() => {
    const room = roomRef.current
    if (room === null) {
      return
    }
    let widths: number[] = []
    const measure = () => {
      const probe = document.createElement("span")
      probe.style.cssText = "position: absolute; visibility: hidden; white-space: pre; width: max-content"
      room.append(probe)
      widths = forms.map(form => {
        probe.textContent = form
        return probe.getBoundingClientRect().width
      })
      probe.remove()
    }
    const fit = () => {
      const roomWidth = room.getBoundingClientRect().width
      const index = widths.findIndex(width => width <= roomWidth)
      setShown(index === -1 ? forms.length - 1 : index)
    }
    const refit = () => {
      measure()
      fit()
    }
    // before the first paint
    refit()
    const observer = observeSize(fit)
    observer.observe(room)
    document.fonts.addEventListener("loadingdone", refit)
    return () => {
      observer.disconnect()
      document.fonts.removeEventListener("loadingdone", refit)
    }
  }, [forms])
  const isCut = shown > 0
  useLayoutEffect(() => onCut(isCut), [isCut, onCut])
  return (
    <span ref={roomRef} className="relative min-w-0 flex-1 overflow-hidden">
      <span className="block truncate" data-testid="repository-path">
        {forms[shown] ?? path}
      </span>
    </span>
  )
}

/** A whole path over lines: a line breaks after a separator (`<wbr>`), in a segment only where one is wider than a line */
function WrappedPath({ path }: { path: string }) {
  const parts = path.split(/(?<=[/\\])/)
  return (
    <span className="wrap-break-word">
      {parts.map((part, index) => (
        <Fragment key={index}>
          {index > 0 && <wbr />}
          {part}
        </Fragment>
      ))}
    </span>
  )
}

/** How many branches the last sync of the repository at `path` had and when it ran; nothing for one never synced */
function LastSyncLine({ path, unsyncedPath }: { path: string; unsyncedPath?: string }) {
  const lastSyncTime = useRepositoryStateField(path, "lastSyncTime")
  const lastBranchCount = useRepositoryStateField(path, "lastBranchCount") ?? 0
  if (!lastSyncTime) {
    return unsyncedPath === undefined ? null : (
      <div className="text-xs text-muted-foreground">
        <WrappedPath path={unsyncedPath} />
      </div>
    )
  }
  return (
    <div className="text-xs whitespace-nowrap text-muted-foreground">
      {lastBranchCount === 1 ? "1 branch" : `${lastBranchCount} branches`}
      {` · ${formatRelativeTime(lastSyncTime)}`}
    </div>
  )
}
