// The words of the ways out of a refusal (`Exit`), which Rust decides (`domain_policy::exits`): the same beside the
// refused start, in its toast and under a disabled item of a menu.
import {
  ArrowRightIcon,
  CloudUploadIcon,
  ExternalLinkIcon,
  EyeIcon,
  GitPullRequestIcon,
  ListTreeIcon,
  ParkingCircleOffIcon,
  RefreshCwIcon,
  ShieldQuestionIcon,
  UploadIcon,
} from "lucide-react"
import type { LucideIcon } from "lucide-react"
import type { Exit, FactFamily, LandFact } from "@/lib/bindings"

/** How a way out looks on every surface; `id` tells it from another one, of the same object once in a menu */
export interface ExitLook {
  readonly id: string
  readonly label: string
  readonly icon: LucideIcon
}

export function presentExit(exit: Exit): ExitLook {
  switch (exit.kind) {
    case "showBranch":
      return { id: `exit-show:${exit.branch}`, label: `Show ${exit.branch}`, icon: ArrowRightIcon }
    case "unpark":
      return { id: `exit-unpark:${exit.branch}`, label: `Unpark ${exit.branch}`, icon: ParkingCircleOffIcon }
    case "openPullRequest":
      return { id: `exit-pull-request:${exit.number}`, label: "Open Pull Request", icon: GitPullRequestIcon }
    case "openRobot":
      return { id: `exit-robot:${exit.robotId}`, label: "Open in Patronus", icon: ExternalLinkIcon }
    case "reviewRemoteCommits":
      return { id: "exit-remote-commits", label: "Review Remote Commits…", icon: EyeIcon }
    case "landInPieces":
      return { id: `exit-pieces:${exit.root}`, label: "Land in Pieces", icon: ListTreeIcon }
    case "pushAlone":
      return { id: "exit-push", label: "Push Branch", icon: UploadIcon }
    case "showReview":
      return { id: "exit-review", label: "Show Approvals…", icon: ShieldQuestionIcon }
    case "updateProject":
      return { id: "exit-update-project", label: "Update Project", icon: CloudUploadIcon }
    case "sync":
      return { id: "exit-sync", label: "Sync", icon: RefreshCwIcon }
  }
}

/** The family of facts Retry reads again for a fact of a start whose read failed; null: the sync computes it */
export function retriedFamily(fact: LandFact): FactFamily | null {
  switch (fact.kind) {
    case "profiles":
      return "profiles"
    case "pullRequests":
    case "mergeState":
      return "pullRequests"
    case "readiness":
      return "readiness"
    case "rules":
    case "permission":
    case "targetRules":
      return "branchRules"
    case "remote":
    case "landingNeeds":
      return null
  }
}
