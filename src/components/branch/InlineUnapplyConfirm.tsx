import { ArchiveXIcon } from "lucide-react"
import { StackChildrenNote } from "@/components/branch/StackChildrenNote"
import { Callout } from "@/components/shared/Callout"
import { InlineForm } from "@/components/shared/InlineForm"
import { unapplyBranch } from "@/hooks/useUnapplyBranch"
import { formatCommitCount } from "@/lib/commit"
import { useRowPart } from "@/model/store"
import { isActionEnabled } from "@/presenters/actions"
import { getStackChildren, useBranch } from "@/stores/branch-sync"
import { closeInline, inlineSurface, useInlineProcessing, withRowProgress } from "@/stores/inline-row-action"

export function InlineUnapplyConfirm({ branchName }: { branchName: string }) {
  const branch = useBranch(branchName)
  const processing = useInlineProcessing(branchName) !== null
  const commitCount = branch?.commits.length ?? 0
  // as Rust offers Unapply (`domain_policy::actions`: commits, a built branch), the form while its run of the row goes
  const offered = useRowPart(branchName, "actions", actions => isActionEnabled(actions, "unapply"))
  const canUnapply = branch !== undefined && offered && !processing
  const children = getStackChildren(branchName)

  return (
    <InlineForm
      title={`Unapply ${branchName}`}
      canSubmit={canUnapply}
      loading={processing}
      submitText="Unapply Branch"
      submitIcon={<ArchiveXIcon data-icon="inline-start" />}
      focusSubmit
      onCancel={closeInline}
      onSubmit={() => {
        if (branch !== undefined) {
          // a stopped wait for the repository lock keeps the confirmation, Unapply Branch focused again
          void withRowProgress(branchName, stopped => unapplyBranch(branch, { surface: inlineSurface(branchName), onStopped: stopped }))
        }
      }}
    >
      <Callout tone="warning" title={`This removes ${formatCommitCount(commitCount)} and their changes from HEAD`}>
        <p>
          The files they changed go back to how they are without them; uncommitted changes to those files stop the unapply. The branch waits in the Unapplied card; Reapply puts it
          back on top. An open pull request stays open: a merge on GitHub still lands it.
        </p>
        {children.length > 0 && <StackChildrenNote parent={branchName} stacked={children} />}
      </Callout>
    </InlineForm>
  )
}
