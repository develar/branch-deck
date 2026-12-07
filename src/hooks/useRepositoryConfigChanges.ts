import { resetStackIndependence } from "@/hooks/useStackIndependence"
import { useTauriListen } from "@/hooks/useTauriListen"
import type { RepositoryConfigChanged } from "@/lib/repository-config"
import { resubscribeSession } from "@/model/store"
import { branchSyncStore, syncBranches } from "@/stores/branch-sync"
import { refreshPullRequests } from "@/stores/pull-requests"
import { getSelectedProject } from "@/stores/repository"

/**
 * The main window after a write of Settings → Repository, → Diffs & Merge, → Landing or → Agents (`repository_config_changed`, sent by the
 * backend): what the key changes for the selected repository, nothing for another one. A repository synced before
 * syncs again, as the branches are grouped, reviewed or merged by the key; a write of the prefix subscribes the window
 * again (the session of a new prefix syncs as it opens); one never synced waits for the user's first sync.
 */
export function useRepositoryConfigChanges(): void {
  useTauriListen<RepositoryConfigChanged>("repository_config_changed", ({ repositoryPath, key }) => {
    const project = getSelectedProject()
    if (project?.path !== repositoryPath) {
      return
    }
    // a repository the session syncs of itself (`RepositoryView.synced`); one never synced waits for the user
    const resync = () => {
      if (branchSyncStore.getState().syncedBefore) {
        void syncBranches("afterRewrite")
      }
    }
    switch (key) {
      case "branchPrefix":
        // the names the page shows: the window subscribes again, and Rust resolves the prefix; a changed one is another
        // session, which syncs as it opens, the same one again changes nothing
        void resubscribeSession()
        break
      case "symbols":
        // the mode On orders and stacks the branches, and decides what a stacked branch needs of its parent
        resetStackIndependence()
        resync()
        break
      case "githubRepository":
        resync()
        void refreshPullRequests("manual")
        break
      case "resolveByWords":
        // a conflict of git that its words resolve is a commit of the sync, or a conflict again
        resync()
        break
      case "companions":
        // the states of the branches of the companions a need names are read by the sync
        resync()
        break
      case "landing":
        // the route into master is read by the sync with its config: the steps of the rows follow it
        resync()
        break
      case "reviewExperimental":
        // the sync reads it with its config into the header of the view, which the review windows take it from
        resync()
        break
      case "pushSizeLimit":
        // a push reads it as it starts: nothing to sync
        break
      case "autoSafePushGroups":
        // the sync reads it with the route into master: the steps of the rows follow it (Safe Push When Approved)
        resync()
        break
      case "agentLease":
      case "agentSubjectBranch":
      case "agentPullRequest":
        // only coding agents read them (`brd workspace`): the branches stay as they are
        break
    }
  })
}
