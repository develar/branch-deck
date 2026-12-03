import { useEffect, useState } from "react"
import type { Commit, MoveCommitsResult } from "@/lib/bindings"
import { commands } from "@/lib/bindings"
import { useBranchSync } from "@/stores/branch-sync"
import { useSelectedProjectPath } from "@/stores/repository"

/** Waits for the typing to pause before the dry run */
const PREVIEW_DELAY_MS = 150

export interface MovePreview {
  /** What the move would do; null before the first dry run and after an error */
  result: MoveCommitsResult | null
  /** Why the move is refused (an invalid plan: a fixup separated from its target, a stack problem) */
  error: string | null
}

const NO_PREVIEW: MovePreview = { result: null, error: null }

/**
 * A dry run of moving `commits` to `targetBranch` while `enabled` (a valid name), debounced and repeated whenever the
 * commits of the table or their grouping change (`commitsRevision`): the "Move to…" form says what the move does from it, the issues that go by their key and the commits that get
 * a prefix, before anything is written.
 */
export function useMovePreview(commits: readonly Commit[], targetBranch: string, enabled: boolean): MovePreview {
  const repositoryPath = useSelectedProjectPath() ?? ""
  const commitsRevision = useBranchSync(state => state.commitsRevision)
  const commitKey = commits.map(commit => commit.originalHash).join(",")
  // a new table of the commits repeats the dry run, the last result stays until the new one is there
  const requestKey = enabled && commitKey !== "" ? `${repositoryPath}\n${targetBranch}\n${commitKey}` : null
  const [preview, setPreview] = useState<{ key: string; preview: MovePreview } | null>(null)

  useEffect(() => {
    if (requestKey === null) {
      return
    }
    let isCurrent = true
    const timer = setTimeout(() => {
      // a dry run of the move: nothing written, no lock
      void commands.previewMove({ repositoryPath, commitIds: commitKey.split(","), targetBranch }).then(result => {
        if (isCurrent) {
          setPreview({ key: requestKey, preview: result.status === "ok" ? { result: result.data, error: null } : { result: null, error: result.error.message } })
        }
      })
    }, PREVIEW_DELAY_MS)
    return () => {
      isCurrent = false
      clearTimeout(timer)
    }
  }, [requestKey, repositoryPath, targetBranch, commitKey, commitsRevision])

  return requestKey !== null && preview?.key === requestKey ? preview.preview : NO_PREVIEW
}
