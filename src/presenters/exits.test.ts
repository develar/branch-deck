// @spec openspec/specs/branch/refusals/spec.md
import { describe, expect, it } from "vite-plus/test"
import type { Exit, Reason } from "@/lib/bindings"
import { presentExit, retriedFamily } from "@/presenters/exits"

const { reasons, exits } = {
  reasons: Object.values(import.meta.glob<Reason[]>("/crates/domain-policy/reasons.json", { eager: true, import: "default" }))[0]!,
  exits: Object.values(import.meta.glob<Exit[][]>("/crates/domain-policy/exits.json", { eager: true, import: "default" }))[0]!,
}

describe("presentExit", () => {
  it("words the ways out of every reason of the catalog Rust writes", () => {
    const worded = Object.fromEntries(reasons.map((reason, index) => [reason.code, exits[index]!.map(exit => presentExit(exit).label)]))
    expect(Object.keys(worded).length).toBeGreaterThan(50)
    expect(worded).toMatchObject({
      held: ["Open in Patronus"],
      stackParked: [expect.stringMatching(/^Unpark /), "Land in Pieces"],
      cantPush: [expect.stringMatching(/^Show /)],
      dropsRemote: ["Review Remote Commits…"],
      draft: ["Open Pull Request"],
      approvalsMissing: ["Show Approvals…"],
      dismissesApprovals: ["Push Branch"],
      baselineAhead: ["Update Project"],
      // the repository decides it: nothing here helps
      noWriteAccess: [],
    })
  })
})

describe("retriedFamily", () => {
  it("names the facts Retry reads again, and the sync for what it computes", () => {
    expect(retriedFamily({ kind: "profiles" })).toBe("profiles")
    expect(retriedFamily({ kind: "permission" })).toBe("branchRules")
    expect(retriedFamily({ kind: "readiness" })).toBe("readiness")
    expect(retriedFamily({ kind: "landingNeeds" })).toBeNull()
  })
})
