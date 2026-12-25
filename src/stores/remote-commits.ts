import { useStore } from "zustand"
import { createStore } from "zustand/vanilla"
import { onRowsForgotten } from "@/stores/view-rows"

/** The dialog of the remote commits a push would drop, asked for a subject */
export interface RemoteCommitsRequest {
  /** The branch, or the key of the whole stack of a root (`stackReadinessKey`) */
  readonly key: string
  /**
   * What replaces them, over the remote head the dialog shows: an action whose push drops them ("Replace and Restart");
   * without it the push of the subject alone ("Replace Remote Commits")
   */
  readonly replace?: { readonly label: string; readonly run: (remoteTip: string) => void }
}

/**
 * The commits of a remote branch its subject lacks, asked where no push button shows them: the stack branch of a whole
 * stack has no row ("Review Remote Commits…" of its header and its menu, the toast of a refused restart). A branch's own
 * push button asks in its row instead (`push-confirm.ts`)
 */
const remoteCommitsStore = createStore<{ readonly request: RemoteCommitsRequest | null }>(() => ({ request: null }))

// the rows are of another session of the repository: its stacks are other ones
onRowsForgotten(() => remoteCommitsStore.setState({ request: null }))

export function useRemoteCommitsRequest(): RemoteCommitsRequest | null {
  return useStore(remoteCommitsStore, state => state.request)
}

export function requestRemoteCommits(request: RemoteCommitsRequest): void {
  remoteCommitsStore.setState({ request })
}

export function closeRemoteCommits(): void {
  remoteCommitsStore.setState({ request: null })
}
