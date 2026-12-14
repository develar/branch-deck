import { FolderIcon } from "lucide-react"
import { LinkedText } from "@/components/commit/LinkedText"
import { formatBranchesAndCommits } from "@/lib/branch"
import { useBranchSync } from "@/stores/branch-sync"

export interface IssueFamilyRowProps {
  issueKey: string
  /** The branches nested under the row: the family and the stacks on it */
  members: readonly string[]
}

/** Heading row of the branches of an issue that has no branch of its own (all its commits were split off). */
export function IssueFamilyRow({ issueKey, members }: IssueFamilyRowProps) {
  const commitCount = useBranchSync(state => members.reduce((sum, name) => sum + (state.branches[name]?.commitCount ?? 0), 0))
  return (
    <tr data-testid="issue-family-row" data-issue-key={issueKey}>
      {/* the icon where the chevron buttons are (after the lanes of a table with stacks), its name at the branch names */}
      <td colSpan={4} className="py-(--bd-cell-y) pr-(--bd-tree-end) pl-(--bd-tree-x)">
        <div className="flex min-h-(--bd-row-control-h) items-center gap-(--bd-row-gap)">
          <span className="flex size-5 shrink-0 items-center justify-center text-muted-foreground">
            <FolderIcon className="size-3.5" />
          </span>
          <LinkedText text={issueKey} className="text-[13px] font-semibold" linkClassName="text-foreground hover:underline" />
          <span className="text-xs text-muted-foreground tabular-nums" data-testid="issue-family-size">
            {formatBranchesAndCommits(members.length, commitCount)}
          </span>
        </div>
      </td>
    </tr>
  )
}
