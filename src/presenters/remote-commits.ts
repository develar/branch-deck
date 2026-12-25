// The words of the remote commits a push of a subject would drop, where a surface shows them with the push that replaces
// them: the dialog of the remote commits, the popover of a Safe Push, the dialog of a new pull request.
import type { Reason } from "@/lib/bindings"
import { formatCommitCount } from "@/lib/commit"
import { formatReadinessSubject, stackReadinessKey, stackRootOfReadinessKey } from "@/lib/whole-stack"
import type { DroppedCommits } from "@/presenters/push-button"
import type { RemoteStatus } from "@/stores/branch-sync"

/** The key of the subject whose push drops them (`Subject::key`): the branch, `stack:<root>` the whole stack */
export function subjectKeyOf(subject: Extract<Reason, { code: "dropsRemote" }>["subject"]): string {
  return subject.kind === "branch" ? subject.name : stackReadinessKey(subject.root)
}

/** The commits a push over `status` drops, the newest listed; null while it drops none */
export function droppedBy(status: RemoteStatus | null | undefined): DroppedCommits | null {
  if (status == null || status.commitsBehind === 0) {
    return null
  }
  return { commits: status.droppedCommits, more: Math.max(0, status.commitsBehind - status.droppedCommits.length) }
}

/** "The remote branch of the whole air stack has 2 commits that the stack lacks": a remote branch of a push that asks */
export function formatRemoteLead(key: string, commits: number): string {
  const what = stackRootOfReadinessKey(key) === null ? key : "the stack"
  return `The remote branch of ${formatReadinessSubject(key)} has ${commits === 1 ? "a commit" : `${commits} commits`} that ${what} lacks`
}

/** The title and the sentence of the dialog of the remote commits of `key`, `commits` of them (none left: a push or a fetch took them) */
export function describeRemoteCommits(key: string, commits: number): { readonly title: string; readonly description: string; readonly subject: string } {
  const subject = formatReadinessSubject(key)
  return {
    subject,
    title: `Remote commits of ${subject}`,
    description:
      commits === 0
        ? `The remote branch of ${subject} has no commits it lacks: a push drops nothing.`
        : `${formatRemoteLead(key, commits)}. A push replaces the remote branch and drops ${commits === 1 ? "it" : `these ${formatCommitCount(commits)}`}.`,
  }
}
