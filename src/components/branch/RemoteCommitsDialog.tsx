import type { RefObject } from "react"
import { useRef, useState } from "react"
import { DownloadIcon, UploadIcon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { DialogTitle } from "@/components/ui/dialog"
import { DroppedCommitList } from "@/components/branch/DroppedCommitList"
import { PreviewDialogBody, PreviewDialogFooter, PreviewDialogFrame, PreviewDialogHeader } from "@/components/shared/PreviewDialogFrame"
import { pickRemoteCommits } from "@/lib/git/pick-remote"
import { replaceRemoteCommits } from "@/lib/push-run"
import { stackRootOfReadinessKey } from "@/lib/whole-stack"
import { describeRemoteCommits, droppedBy } from "@/presenters/remote-commits"
import { useBranchSync } from "@/stores/branch-sync"
import type { RemoteCommitsRequest } from "@/stores/remote-commits"
import { closeRemoteCommits, useRemoteCommitsRequest } from "@/stores/remote-commits"

/**
 * The commits of the remote branch of a subject that a push of it would drop, with the push that replaces them: of a
 * whole stack, whose stack branch has no row, and of an action refused by them ("Replace and Restart"). The push goes
 * only over the head whose commits it shows. Loaded on the first open, then kept mounted (`PreviewDialogFrame`).
 */
export function RemoteCommitsDialog() {
  const request = useRemoteCommitsRequest()
  // the last request stays while the closing animation runs
  const [shown, setShown] = useState<RemoteCommitsRequest | null>(null)
  if (request !== null && request !== shown) {
    setShown(request)
  }
  const cancelRef = useRef<HTMLButtonElement>(null)
  return (
    <PreviewDialogFrame data-testid="remote-commits-dialog" width="form" initialFocus={cancelRef} open={request !== null} onOpenChange={open => !open && closeRemoteCommits()}>
      {shown !== null && <RemoteCommits request={shown} cancelRef={cancelRef} />}
    </PreviewDialogFrame>
  )
}

function RemoteCommits({ request, cancelRef }: { request: RemoteCommitsRequest; cancelRef: RefObject<HTMLButtonElement | null> }) {
  const { key, replace } = request
  const root = stackRootOfReadinessKey(key)
  const status = useBranchSync(state => (root === null ? state.branches[key]?.remoteStatus : state.stackBranches[root]?.remoteStatus) ?? null)
  const dropped = droppedBy(status)
  const tip = status?.remoteTip ?? null
  const words = describeRemoteCommits(key, status?.commitsBehind ?? 0)
  return (
    <>
      <PreviewDialogHeader>
        <DialogTitle className="leading-5">{words.title}</DialogTitle>
        <p className="text-xs text-muted-foreground" data-testid="remote-commits-description">
          {words.description}
        </p>
      </PreviewDialogHeader>
      <PreviewDialogBody>{dropped !== null && <DroppedCommitList dropped={dropped} reviewOf={words.subject} />}</PreviewDialogBody>
      <PreviewDialogFooter>
        <Button ref={cancelRef} size="xs" variant="ghost" onClick={closeRemoteCommits}>
          Cancel
        </Button>
        {root === null && dropped !== null && (
          <Button
            size="xs"
            variant="outline"
            data-testid="remote-commits-pick"
            onClick={() => {
              closeRemoteCommits()
              void pickRemoteCommits(key, tip)
            }}
          >
            <DownloadIcon data-icon="inline-start" />
            Pick Remote Commits
          </Button>
        )}
        <Button
          size="xs"
          variant="destructive"
          data-testid="remote-commits-replace"
          disabled={dropped === null || tip === null}
          onClick={() => {
            if (tip === null) {
              return
            }
            closeRemoteCommits()
            if (replace === undefined) {
              void replaceRemoteCommits(key, tip)
            } else {
              replace.run(tip)
            }
          }}
        >
          <UploadIcon data-icon="inline-start" />
          {replace?.label ?? "Replace Remote Commits"}
        </Button>
      </PreviewDialogFooter>
    </>
  )
}
