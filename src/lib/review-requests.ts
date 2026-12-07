import type { PullRequestReviewEvent, RequestRow, ReviewRequest } from "@/lib/bindings"
import { cutList } from "@/lib/text"
import { formatRelativeTime } from "@/lib/time"

/*
 * The pull requests of others that wait for the user's review ("Your Turn", openspec/specs/repository/review-requests/spec.md):
 * their ages, their words, the rows the card shows. The session lists them in their order, waiting the longest first,
 * and decides when GitHub is asked and which requests are new (`repository_model::review_request_facts`,
 * `remote_facts::scheduler`).
 */

/** The rows of the card before "Show N More" */
export const VISIBLE_ROW_CAP = 3

/** A request waits long after this much time on working days (Monday to Friday, local time) */
export const WORKING_DAY_MS = 24 * 60 * 60_000

/**
 * Whether `since` (ms) is a working day before `now` (ms) at least: Saturdays and Sundays don't count, so a request of
 * Friday afternoon is not old on Monday morning
 */
export function hasWaitedWorkingDay(since: number, now: number): boolean {
  let waited = 0
  let cursor = since
  while (cursor < now) {
    const day = new Date(cursor)
    const nextDay = new Date(day.getFullYear(), day.getMonth(), day.getDate() + 1).getTime()
    const end = Math.min(nextDay, now)
    const weekday = day.getDay()
    if (weekday !== 0 && weekday !== 6) {
      waited += end - cursor
      if (waited >= WORKING_DAY_MS) {
        return true
      }
    }
    cursor = end
  }
  return false
}

/** "5 minutes", "3 hours", "2 days": how long from `since` to `now` (both ms), at least a minute */
export function formatDuration(since: number, now: number): string {
  const minutes = Math.max(1, Math.floor((now - since) / 60_000))
  if (minutes < 60) {
    return minutes === 1 ? "1 minute" : `${minutes} minutes`
  }
  const hours = Math.floor(minutes / 60)
  if (hours < 24) {
    return hours === 1 ? "1 hour" : `${hours} hours`
  }
  const days = Math.floor(hours / 24)
  return days === 1 ? "1 day" : `${days} days`
}

/**
 * "waiting 2 days"; "alice replied 10 minutes ago" or "new commits 10 minutes ago" when the other side moved after the
 * user's comment; "re-requested 3 hours ago" after an earlier review of the user
 */
export function formatWaiting(request: Pick<ReviewRequest, "waitingSince" | "reRequested" | "backToYou">, now: number): string {
  const since = request.waitingSince * 1000
  const back = request.backToYou
  if (back !== null) {
    return `${back.repliedBy === null ? "new commits" : `${back.repliedBy} replied`} ${formatRelativeTime(back.at * 1000, now)}`
  }
  return request.reRequested ? `re-requested ${formatRelativeTime(since, now)}` : `waiting ${formatDuration(since, now)}`
}

/** "oldest waiting 4 days": after the count in the header of the collapsed card; `oldest` is the first of the sorted requests */
export function formatOldestWaiting(oldest: Pick<ReviewRequest, "waitingSince">, now: number): string {
  return `oldest waiting ${formatDuration(oldest.waitingSince * 1000, now)}`
}

/** A request as the user was asked: a re-request is a new one, a move of the other side after the user's answer is not */
export function reviewRequestKey(request: Pick<ReviewRequest, "number" | "requestedAt">): string {
  return `${request.number}@${request.requestedAt}`
}

/** The new requests one toast names; one more is named too (`cutList`) */
const NAMED_REQUESTS = 3

/**
 * "alice requested your review" / "#123 Fix the login": a toast and an OS notification, one for several requests, the
 * first ones named and the count of the rest, never "1 more"
 */
export function describeNewRequests(news: readonly ReviewRequest[]): { title: string; description: string } {
  const [first] = news
  if (news.length === 1 && first !== undefined) {
    return { title: first.requestedBy === null ? "Your review was requested" : `${first.requestedBy} requested your review`, description: `#${first.number} ${first.title}` }
  }
  const { shown, more } = cutList(news, NAMED_REQUESTS)
  const lines = shown.map(request => `#${request.number} ${request.title}`)
  return { title: `${news.length} reviews requested`, description: (more === 0 ? lines : [...lines, `${more} more`]).join(" · ") }
}

/** The Activity entry of a request: "alice requested your review on #123" / "Fix the login" */
export function describeRequestActivity(request: ReviewRequest): { title: string; description: string } {
  const on = `#${request.number}`
  return { title: request.requestedBy === null ? `Review requested on ${on}` : `${request.requestedBy} requested your review on ${on}`, description: request.title }
}

function sameRequest(a: ReviewRequest, b: ReviewRequest): boolean {
  for (const key of Object.keys(a) as (keyof ReviewRequest)[]) {
    if (a[key] !== b[key]) {
      return false
    }
  }
  return Object.keys(a).length === Object.keys(b).length
}

/**
 * The requests of an answer (in the session's order) with the objects of `previous` kept where nothing changed, and
 * `previous` itself when the whole list is the same: a poll that brings nothing new re-renders nothing
 */
export function mergeReviewRequests(previous: readonly ReviewRequest[], incoming: readonly ReviewRequest[]): readonly ReviewRequest[] {
  const byNumber = new Map(previous.map(request => [request.number, request]))
  const next = incoming.map(request => {
    const known = byNumber.get(request.number)
    return known !== undefined && sameRequest(known, request) ? known : request
  })
  return next.length === previous.length && next.every((request, index) => request === previous[index]) ? previous : next
}

/** A row of the card: a request alone, or the requests of a stack Rust found (`RequestRow`), the bottom first */
export type RequestGroup =
  | { readonly kind: "single"; readonly request: ReviewRequest }
  | {
      readonly kind: "stack"
      /** The row's key, by its bottom layer: "stack:979" */
      readonly key: string
      /** The layers of `requests` (all of them, or those a filter matched), the bottom first */
      readonly layers: readonly ReviewRequest[]
      /** All layers of the stack, also those a filter left out */
      readonly size: number
      /** The numbers of all its layers, the bottom first: what Review Stack opens */
      readonly numbers: readonly number[]
    }

/**
 * The groups of `requests` (all, or those a filter matched) by the rows of the session (`rows`, in their order): a stack
 * with none of its layers left goes; a request no row names (rows behind the requests) is a row of its own at the end
 */
export function requestGroups(rows: readonly RequestRow[], requests: readonly ReviewRequest[]): readonly RequestGroup[] {
  const byNumber = new Map(requests.map(request => [request.number, request]))
  const groups: RequestGroup[] = []
  for (const row of rows) {
    if (row.kind === "single") {
      const request = byNumber.get(row.number)
      if (request !== undefined) {
        byNumber.delete(row.number)
        groups.push({ kind: "single", request })
      }
      continue
    }
    const layers = row.layers.flatMap(number => byNumber.get(number) ?? [])
    if (layers.length > 0) {
      row.layers.forEach(number => byNumber.delete(number))
      groups.push({ kind: "stack", key: `stack:${row.layers[0]}`, layers, size: row.layers.length, numbers: row.layers })
    }
  }
  for (const request of byNumber.values()) {
    groups.push({ kind: "single", request })
  }
  return groups
}

/** The requests of a group */
export function requestsOf(group: RequestGroup): readonly ReviewRequest[] {
  return group.kind === "single" ? [group.request] : group.layers
}

/**
 * The rows the card shows before "Show N More": the oldest `cap`, and every unread row on top of them, in their order;
 * an unread row takes the place of a read one while the rows are full, so a poll doesn't grow the list. The named
 * exception to the cut rule of `cutList`: "Show 1 More" stays, a fourth row would come and go with the polls
 */
function pickVisible<T>(sorted: readonly T[], isUnread: (row: T) => boolean, cap: number): readonly T[] {
  const unreadCount = sorted.filter(isUnread).length
  let readSlots = Math.max(0, cap - unreadCount)
  const visible = sorted.filter(row => isUnread(row) || readSlots-- > 0)
  return visible.length === sorted.length ? sorted : visible
}

/** The requests the card shows before "Show N More" (`pickVisible`), unread by `unread` (`reviewRequestKey`s) */
export function pickVisibleRequests(sorted: readonly ReviewRequest[], unread: ReadonlySet<string>, cap: number = VISIBLE_ROW_CAP): readonly ReviewRequest[] {
  return pickVisible(sorted, request => unread.has(reviewRequestKey(request)), cap)
}

/** The rows the card shows before "Show N More" (`pickVisible`): a stack is one row, unread with an unread layer */
export function pickVisibleGroups(sorted: readonly RequestGroup[], unread: ReadonlySet<string>, cap: number = VISIBLE_ROW_CAP): readonly RequestGroup[] {
  return pickVisible(sorted, group => requestsOf(group).some(request => unread.has(reviewRequestKey(request))), cap)
}

/** "Stack of 12 pull requests" */
export function formatStackTitle(size: number): string {
  return `Stack of ${size} pull requests`
}

/** "Approve 3 Pull Requests", "Approve 1 Pull Request": Approve N Pull Requests of a stack, by how many it approves */
export function formatApproveStack(count: number): string {
  return count === 1 ? "Approve 1 Pull Request" : `Approve ${count} Pull Requests`
}

/**
 * "#979–#991 · alice": the start of the muted meta of a stack, its bottom and its top, then its author, or "3 authors"
 * when several opened its layers
 */
export function formatStackMeta(layers: readonly ReviewRequest[]): string {
  const bottom = layers[0]!
  const top = layers.at(-1)!
  const authors = new Set(layers.flatMap(layer => layer.author ?? []))
  const parts = [bottom === top ? `#${bottom.number}` : `#${bottom.number}–#${top.number}`]
  if (authors.size === 1) {
    parts.push([...authors][0]!)
  } else if (authors.size > 1) {
    parts.push(`${authors.size} authors`)
  }
  return parts.join(" · ")
}

/** The labels a row shows before the rest: one more is shown too (`cutList`) */
export const SHOWN_LABELS = 2

/** `owner/name` of a pull request URL (`https://github.com/acme/monorepo/pull/12`); null for another URL */
export function repositoryOfPullRequestUrl(url: string): { owner: string; name: string } | null {
  const match = /^https:\/\/github\.com\/([^/]+)\/([^/]+)\/pull\/\d+/.exec(url)
  return match === null ? null : { owner: match[1]!, name: match[2]! }
}

/** A GitHub search with the typed words of a filter after it */
export function withSearchText(query: string, text: string): string {
  const words = text.trim()
  return words === "" ? query : `${query} ${words}`
}

/**
 * The GitHub search of all pull requests that wait for the user's review in the repository: "Open All on GitHub"; with
 * the words of a filter, "Search on GitHub"
 */
export function reviewRequestsSearchUrl(repository: { owner: string; name: string }, text = ""): string {
  const query = withSearchText("is:pr is:open archived:false draft:false user-review-requested:@me", text)
  return `https://github.com/${repository.owner}/${repository.name}/pulls?q=${encodeURIComponent(query)}`
}

/**
 * "#123 · alice": the start of the muted meta of a row; "#123 · agent-bot · requested by dave" when someone else than the
 * author asked for the review (a pull request a bot opened): that one waits for the user
 */
export function formatRequestMeta(request: ReviewRequest): string {
  const parts = [`#${request.number}`]
  if (request.author !== null) {
    parts.push(request.author)
  }
  if (request.requestedBy !== null && request.requestedBy !== request.author) {
    parts.push(`requested by ${request.requestedBy}`)
  }
  return parts.join(" · ")
}

/** The comment of Formal Approve: an approval of the head at once, no review of the changes asked first */
export const FORMAL_APPROVAL_COMMENT = "Formally approved. If a review or discussion is needed, contact me in Slack."

/**
 * A review of the user, as its toast and its Activity entry say it: "Approved #123", "Formally approved #123" (an
 * approval with `FORMAL_APPROVAL_COMMENT`), "Requested changes on #123"
 */
export function describeReview(event: PullRequestReviewEvent, number: number, body: string | null = null): string {
  if (event === "requestChanges") {
    return `Requested changes on #${number}`
  }
  return body === FORMAL_APPROVAL_COMMENT ? `Formally approved #${number}` : `Approved #${number}`
}
