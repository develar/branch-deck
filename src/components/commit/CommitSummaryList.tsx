import { CommitSubject } from "@/components/commit/CommitSubject"
import type { Commit } from "@/lib/bindings"
import { getCommitHash, getCommitSubject } from "@/lib/commit"
import { formatShortHash } from "@/lib/hash"

export interface CommitSummaryListProps {
  commits: readonly Commit[]
  testId: string
}

/** A scrollable list of commits with their short hash and subject, as confirmations and dialogs show them */
export function CommitSummaryList({ commits, testId }: CommitSummaryListProps) {
  return (
    <ul data-testid={testId} className="flex max-h-32 flex-col gap-1 overflow-y-auto">
      {commits.map(commit => {
        const hash = getCommitHash(commit)
        return (
          <li key={hash} className="flex min-w-0 items-baseline gap-2">
            <span className="shrink-0 font-mono text-xs text-muted-foreground">{formatShortHash(hash)}</span>
            <span className="min-w-0 truncate">
              <CommitSubject subject={getCommitSubject(commit)} clamp={false} />
            </span>
          </li>
        )
      })}
    </ul>
  )
}
