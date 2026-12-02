import { useMemo } from "react"
import type { MouseEvent } from "react"
import { openUrl } from "@tauri-apps/plugin-opener"
import { cn } from "cn"
import { notifyError } from "@/lib/errors"
import { parseTextSegments, useIssuePatterns } from "@/lib/issue-links"
import type { CompiledIssuePattern } from "@/lib/issue-links"
import { youTrackKeyOf } from "@/lib/youtrack"
import { useYouTrackUrl } from "@/stores/auth"

export interface LinkedTextProps {
  text: string
  className?: string
  /** Colour of the issue links; muted by default, so prose links stay quiet */
  linkClassName?: string
}

/**
 * Text with its web addresses and issue references (per the project's issue navigation config) rendered as external
 * links (`parseTextSegments`). A link to an issue of the YouTrack signed in to carries its key (`data-issue-key`):
 * hovering it shows the issue (`IssueHoverHost`). A click on a link opens it in the browser and nothing else
 * (`openLink`): the row, the header or the toast it is in takes no click of it.
 */
export function LinkedText({ text, className, linkClassName = "text-muted-foreground" }: LinkedTextProps) {
  const patterns = useIssuePatterns()
  const youTrackUrl = useYouTrackUrl()
  const content = useMemo(() => renderLinks(text, patterns, linkClassName, youTrackUrl), [text, patterns, linkClassName, youTrackUrl])

  return <span className={className}>{content}</span>
}

/**
 * Opens the link through the opener: the one of Tauri opens a link only from a click that reaches `window`, which a
 * popup that keeps its clicks from the row under it (the hover of a landing node) stopped before, so its links opened
 * nothing
 */
function openLink(event: MouseEvent<HTMLAnchorElement>) {
  event.preventDefault()
  event.stopPropagation()
  const url = event.currentTarget.href
  void openUrl(url).catch((error: unknown) => notifyError(`Cannot open ${url}`, error))
}

function renderLinks(text: string, patterns: readonly CompiledIssuePattern[], linkClassName: string, youTrackUrl: string | null) {
  const segments = parseTextSegments(text, patterns)
  if (segments.length === 1 && segments[0]?.type === "text") {
    return segments[0].content
  }

  // segments of the same text never reorder, so the index is a stable key
  return segments.map((segment, index) =>
    segment.type === "link" ? (
      <a
        key={index}
        href={segment.href}
        data-issue-key={youTrackUrl === null || segment.href === undefined ? undefined : (youTrackKeyOf(segment.href, youTrackUrl) ?? undefined)}
        target="_blank"
        rel="noopener noreferrer"
        className={cn("rounded-sm transition-colors outline-none hover:text-foreground focus-visible:bd-focus", linkClassName)}
        onClick={openLink}
      >
        {segment.content}
      </a>
    ) : (
      <span key={index}>{segment.content}</span>
    ),
  )
}
