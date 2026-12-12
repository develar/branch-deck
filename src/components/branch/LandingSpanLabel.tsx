import type { ReactNode } from "react"
import { LandedWithChip } from "@/components/branch/LandedChip"
import { formatLandedWith } from "@/lib/patronus"
import { useBranchLanded } from "@/stores/landed"
import { useLandedBy, useLandingSpan } from "@/stores/patronus"

/**
 * The third item of the Status cell: once a merged robot of a branch built on it or of its whole stack landed the
 * branch, "Landed with oauth" (`useLandedBy`, `LandedWithChip`; "Landed with oauth · 1 commit after it" while a commit
 * added since is the work left, "Landed · 1 commit after it" of its own robot's branch) until the fetched baseline has
 * the commits, which the Landed chip beside it shows then. While such a robot runs the first column says it ("lands
 * with oauth", `RowFact.landsWith`): nothing here. Else `fallback` ("on master" of a branch built elsewhere).
 */
export function LandingSpanLabel({ name, fallback }: { name: string; fallback: ReactNode }) {
  const landing = useLandingSpan(name)
  const landedWith = useLandedBy(name)
  const landed = useBranchLanded(name)
  // its own robot's branch landed whole: the robot chip says "Merged"
  if (landedWith !== null && formatLandedWith(landedWith) !== null) {
    return landed === null ? <LandedWithChip landed={landedWith} /> : null
  }
  return landing === null ? fallback : null
}
