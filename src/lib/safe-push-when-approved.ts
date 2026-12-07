// Safe Push When Approved (openspec/specs/branch/patronus/spec.md#safe-push-when-approved): the pull request of a branch
// marked so that the app starts its Safe Push once a new approval of its head arrives (`domain_policy::armed`, Rust's).
// The page only words it and runs its cancel; Rust decides when it marks and when it starts.
import type { News } from "@/lib/bindings"
import { notifyError } from "@/lib/errors"
import { showEventToast, toastKeys } from "@/lib/event-toast"
import { openPullRequestUrl } from "@/lib/pull-request"
import { formatReadinessSubject } from "@/lib/whole-stack"
import { failedEffects, runFailure, runIntent } from "@/model/intents"

/** "Air Plugin", "Air Plugin and IJPL": the groups an armed start waits for, as a line names them */
export function formatApprovingGroups(groups: readonly string[]): string {
  if (groups.length === 0) {
    return "the code owners"
  }
  return groups.length === 1 ? groups[0]! : `${groups.slice(0, -1).join(", ")} and ${groups.at(-1)!}`
}

/**
 * Cancel Safe Push When Approved of the open pull request `number` of `subject` (`Intent::DisarmPullRequest`): its
 * approval starts nothing by itself any more; a failure "Cannot cancel Safe Push When Approved of #7"
 */
export async function cancelSafePushWhenApproved(repositoryPath: string, number: number, subject: string): Promise<void> {
  const run = await runIntent(repositoryPath, { kind: "disarmPullRequest", number })
  const failed = run.kind === "ran" ? failedEffects(run.outcome)[0]?.error : run.kind === "noPlan" ? null : runFailure(run, "")
  if (failed != null) {
    notifyError(`Cannot cancel Safe Push When Approved of #${number}`, failed)
    return
  }
  showEventToast({
    key: toastKeys.autoMerge(repositoryPath, number),
    render: () => ({
      type: "info",
      title: `Canceled Safe Push When Approved of #${number}`,
      description: `An approval starts no Safe Push of ${formatReadinessSubject(subject)} by itself`,
    }),
  })
}

/**
 * The news of the session of `repositoryPath` that a review bot asks for a person to read a pull request
 * (`NewsEvent::PersonAsked`): "intellij-air-bot asks for a person to read #124", Open Verdict; once per comment
 */
export function tellPersonAskedNews(repositoryPath: string, news: readonly News[]): void {
  for (const { event } of news) {
    if (event.kind !== "personAsked") {
      continue
    }
    const { by, number, url, subject } = event
    showEventToast({
      key: toastKeys.autoMerge(repositoryPath, number),
      render: () => ({
        type: "warning",
        title: `${by} asks for a person to read #${number}`,
        description: `Request Review… of ${formatReadinessSubject(subject)} asks the code owners`,
        action: { label: "Open Verdict", onClick: () => openPullRequestUrl(url) },
      }),
    })
  }
}

/**
 * The news of the session of `repositoryPath` that a new approval started the Safe Push of a marked pull request
 * (`NewsEvent::ArmedStarted`): "Safe Push of auth started by the approval of intellij-air-bot", Open Pull Request
 */
export function tellArmedStartedNews(repositoryPath: string, news: readonly News[]): void {
  for (const { event } of news) {
    if (event.kind !== "armedStarted") {
      continue
    }
    const { number, subject, by, url } = event
    showEventToast({
      key: toastKeys.autoMerge(repositoryPath, number),
      render: () => ({
        type: "success",
        title: `Safe Push of ${formatReadinessSubject(subject)} started${by == null ? "" : ` by the approval of ${by}`}`,
        description: `#${number} was approved: Branch Deck started its Safe Push from its comment`,
        action: { label: `Open Pull Request #${number}`, onClick: () => openPullRequestUrl(url) },
      }),
    })
  }
}
