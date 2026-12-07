// Safe Push When Approved (openspec/specs/branch/patronus/spec.md#safe-push-when-approved): the pull request of a branch
// marked so that the app starts its Safe Push once a new approval of its head arrives (`domain_policy::armed`, Rust's).
// The page only words it and runs its cancel; Rust decides when it marks and when it starts.
import { notifyError } from "@/lib/errors"
import { showEventToast, toastKeys } from "@/lib/event-toast"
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
