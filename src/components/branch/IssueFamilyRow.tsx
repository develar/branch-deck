import { cn } from "cn"
import { CircleDotIcon, FolderIcon } from "lucide-react"
import { LinkedText } from "@/components/commit/LinkedText"
import { useShownLook } from "@/hooks/useTheme"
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
  // the size of the folder button of a branch row in the classic look, of the icon slot of a tree row in the IDE look,
  // so the family guide lines up
  const tree = useShownLook() === "ide"
  const Icon = tree ? FolderIcon : CircleDotIcon
  return (
    <tr data-testid="issue-family-row" data-issue-key={issueKey}>
      {/* the icon where the folder (or chevron) buttons are (after the lanes of a table with stacks), its name at the branch names */}
      <td colSpan={4} className="py-(--bd-cell-y) pr-(--bd-tree-end) pl-(--bd-tree-x)">
        <div className="flex min-h-(--bd-row-control-h) items-center gap-(--bd-row-gap)">
          <span className={cn("flex shrink-0 items-center justify-center text-muted-foreground", tree ? "size-5" : "size-6")}>
            <Icon className={tree ? "size-3.5" : "size-4"} />
          </span>
          <LinkedText
            text={issueKey}
            className={cn("text-(length:--bd-row-name-text) leading-(--bd-row-name-leading)", tree ? "font-semibold" : "font-medium")}
            linkClassName="text-foreground hover:underline"
          />
          <span className="text-xs text-muted-foreground tabular-nums" data-testid="issue-family-size">
            {formatBranchesAndCommits(members.length, commitCount)}
          </span>
        </div>
      </td>
    </tr>
  )
}
