import type { Subject } from "@/lib/bindings"
import { requestReveal } from "@/stores/commit-move"
import { showMainViewNow } from "@/stores/main-view"
import { getStackIslandHeader } from "@/stores/stack-collapse"

/**
 * Shows where `subject` stands among the branches and starts, and focuses it: the row of a branch; of a whole stack the
 * header of its island, else (a small stack, an island the filter hides) the row of its root. What names another subject
 * ("Lands with acp", "Show acp") goes there instead of starting it: only that place knows whether it can start
 */
export function revealSubject(subject: Subject): void {
  if (subject.kind === "wholeStack") {
    showMainViewNow("branches")
    const header = getStackIslandHeader(subject.root)
    if (header !== null) {
      header.scrollIntoView({ behavior: "smooth", block: "nearest" })
      header.focus({ preventScroll: true })
      return
    }
  }
  requestReveal({ branchName: subject.kind === "branch" ? subject.name : subject.root, commitIds: [], focus: true })
}
