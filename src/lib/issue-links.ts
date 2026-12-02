/**
 * Converts the web addresses (`https://…`, `http://…`) in text and its issue references, by the IntelliJ IDEA issue
 * navigation configuration (`.idea/vcs.xml`) of the selected project, to links.
 */
import type { IssueNavigationConfig } from "@/lib/bindings"
import { logWarning } from "@/lib/errors"
import { useRecentProjects } from "@/stores/settings/repositorySettings"

export interface CompiledIssuePattern {
  regex: RegExp
  linkTemplate: string
}

export interface TextSegment {
  type: "text" | "link"
  content: string
  href?: string
}

const noPatterns: readonly CompiledIssuePattern[] = []
const compiledCache = new WeakMap<IssueNavigationConfig, readonly CompiledIssuePattern[]>()

/** Compiles the issue patterns of a config; cached per config object. */
export function compileIssuePatterns(config: IssueNavigationConfig | null | undefined): readonly CompiledIssuePattern[] {
  if (!config?.links) {
    return noPatterns
  }

  const cached = compiledCache.get(config)
  if (cached !== undefined) {
    return cached
  }

  const compiled: CompiledIssuePattern[] = []
  for (const link of config.links) {
    try {
      // IntelliJ uses Java regex syntax; `\b` works the same in JavaScript
      compiled.push({ regex: new RegExp(link.issueRegexp, "g"), linkTemplate: link.linkRegexp })
    } catch (error) {
      logWarning(`Cannot read the issue pattern ${link.issueRegexp} of the IntelliJ settings`, error)
    }
  }
  compiledCache.set(config, compiled)
  return compiled
}

interface IssueMatch {
  start: number
  end: number
  href: string
  content: string
}

/**
 * A web address as written in prose: `http://` or `https://` and what follows up to a space, a quote or an angle bracket
 * (`trimUrl` takes the punctuation of the sentence off its end)
 */
const URL_PATTERN = /\bhttps?:\/\/[^\s<>"]+/gi
/** The punctuation that ends a sentence or a quote after an address, never the last character of one */
const URL_TRAILING_PUNCTUATION = new Set([".", ",", ";", ":", "!", "?", "'", "*"])
const URL_CLOSING_BRACKETS: Readonly<Record<string, string>> = { ")": "(", "]": "[", "}": "{" }

/**
 * The address without the punctuation after it: "(see https://x.org/a)." links `https://x.org/a`, while a bracket the
 * address opened itself stays (`https://en.wikipedia.org/wiki/Fold_(higher-order_function)`)
 */
function trimUrl(url: string): string {
  let end = url.length
  while (end > 0) {
    const last = url[end - 1]!
    if (URL_TRAILING_PUNCTUATION.has(last)) {
      end--
      continue
    }
    const opening = URL_CLOSING_BRACKETS[last]
    if (opening !== undefined && countChar(url, opening, end) < countChar(url, last, end)) {
      end--
      continue
    }
    break
  }
  return url.slice(0, end)
}

/** How many times `char` is in the first `end` characters of `text` */
function countChar(text: string, char: string, end: number): number {
  let result = 0
  for (let i = 0; i < end; i++) {
    if (text[i] === char) {
      result++
    }
  }
  return result
}

/** An address has a host: "https://." alone is prose */
const URL_WITH_HOST = /^https?:\/\/[^/?#]/i

/**
 * Splits text into plain text and link segments: the web addresses first, as written, then the issue references in the
 * text between them, so an issue key inside an address leaves the address whole. Earlier patterns win on overlapping
 * matches.
 */
export function parseTextSegments(text: string, patterns: readonly CompiledIssuePattern[]): TextSegment[] {
  if (!text) {
    return [{ type: "text", content: text }]
  }

  const segments: TextSegment[] = []
  let lastEnd = 0
  URL_PATTERN.lastIndex = 0
  let match: RegExpExecArray | null
  while ((match = URL_PATTERN.exec(text)) !== null) {
    const url = trimUrl(match[0])
    if (!URL_WITH_HOST.test(url)) {
      continue
    }
    if (match.index > lastEnd) {
      segments.push(...issueSegments(text.substring(lastEnd, match.index), patterns))
    }
    segments.push({ type: "link", content: url, href: url })
    lastEnd = match.index + url.length
    // the punctuation trimmed off is prose again, the start of the next address too
    URL_PATTERN.lastIndex = lastEnd
  }
  if (segments.length === 0) {
    return issueSegments(text, patterns)
  }
  if (lastEnd < text.length) {
    segments.push(...issueSegments(text.substring(lastEnd), patterns))
  }
  return segments
}

/** Splits text with no web address into plain text and the links of its issue references */
function issueSegments(text: string, patterns: readonly CompiledIssuePattern[]): TextSegment[] {
  if (patterns.length === 0) {
    return [{ type: "text", content: text }]
  }

  const matches: IssueMatch[] = []
  for (const pattern of patterns) {
    pattern.regex.lastIndex = 0

    let match: RegExpExecArray | null
    while ((match = pattern.regex.exec(text)) !== null) {
      const fullMatch = match[0]
      // guard against zero-length matches looping forever
      if (fullMatch.length === 0) {
        pattern.regex.lastIndex++
        continue
      }

      const start = match.index
      const end = start + fullMatch.length
      const overlaps = matches.some(it => (start >= it.start && start < it.end) || (end > it.start && end <= it.end))
      if (overlaps) {
        continue
      }

      // $0 is the full match, $1, $2, ... are the capture groups
      let href = pattern.linkTemplate.replace(/\$0/g, encodeURIComponent(fullMatch))
      for (let i = 1; i < match.length; i++) {
        href = href.replace(new RegExp(`\\$${i}`, "g"), encodeURIComponent(match[i] || ""))
      }
      matches.push({ start, end, href, content: fullMatch })
    }
  }

  if (matches.length === 0) {
    return [{ type: "text", content: text }]
  }

  matches.sort((a, b) => a.start - b.start)

  const segments: TextSegment[] = []
  let lastEnd = 0
  for (const match of matches) {
    if (match.start > lastEnd) {
      segments.push({ type: "text", content: text.substring(lastEnd, match.start) })
    }
    segments.push({ type: "link", content: match.content, href: match.href })
    lastEnd = match.end
  }
  if (lastEnd < text.length) {
    segments.push({ type: "text", content: text.substring(lastEnd) })
  }
  return segments
}

/** Compiled issue patterns of the selected project; re-renders only when its issue navigation config changes. */
export function useIssuePatterns(): readonly CompiledIssuePattern[] {
  const config = useRecentProjects(projects => projects[0]?.issueNavigationConfig)
  return compileIssuePatterns(config)
}
