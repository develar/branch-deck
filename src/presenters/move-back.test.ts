// @spec openspec/specs/branch/move-commits/spec.md
import { describe, expect, it } from "vite-plus/test"
import type { Commit, WayBack } from "@/lib/bindings"
import { formatMoveBack, formatUngroupLabel } from "@/presenters/move-back"
import { testSubject } from "@/test-support/subject-parts"

/** The commit `id`, its subject split as Rust splits it: with or without a `(prefix)` */
function commit(id: string, prefix: string | null): Commit {
  return { originalHash: id, strippedSubject: id, subjectParts: testSubject(id, { prefix }), message: id, hasBody: false, author: "a", authorTime: 1, committerTime: 1 }
}

function into(to: string, leavesIssueGroup = false): WayBack {
  return { to, leavesIssueGroup }
}

describe("formatMoveBack", () => {
  it("names the one place the commits go back to, as Rust names it, and the unassigned commits for a prefix it lists nowhere", () => {
    expect(formatMoveBack([commit("a", "lexer")], { a: into("parser") })).toBe("Move Back to parser")
    expect(formatMoveBack([commit("a", "lexer")], {})).toBe("Move to Unassigned")
    expect(formatMoveBack([commit("a", null)], { a: into("ABC-1", true) })).toBe("Move Back to ABC-1")
    expect(formatMoveBack([commit("a", null)], {})).toBeNull()
  })

  it("says what goes of commits that go back to several places: the prefixes, or a move back when one leaves an issue group", () => {
    expect(formatMoveBack([commit("a", "lexer"), commit("b", "lexer")], { a: into("parser"), b: into("ABC-2") })).toBe("Remove Prefix")
    expect(formatMoveBack([commit("a", "lexer"), commit("b", "lexer")], { a: into("parser") })).toBe("Remove Prefix")
    expect(formatMoveBack([commit("a", null), commit("b", null)], { a: into("ABC-1", true), b: into("ABC-2", true) })).toBe("Move Back")
    expect(formatMoveBack([commit("a", null), commit("b", "lexer")], { a: into("ABC-1", true), b: into("parser") })).toBe("Move Back")
  })
})

describe("formatUngroupLabel", () => {
  it("is Ungroup of a branch whose commits go back to several places, and names the one place of one whose commits go to one", () => {
    expect(formatUngroupLabel([commit("a", "lexer"), commit("b", "lexer")], {})).toBe("Ungroup: Move to Unassigned")
    expect(formatUngroupLabel([commit("a", "lexer")], { a: into("parser") })).toBe("Ungroup: Move Back to parser")
    expect(formatUngroupLabel([commit("a", "lexer"), commit("b", "lexer")], { a: into("ABC-2"), b: into("ABC-3") })).toBe("Ungroup")
    expect(formatUngroupLabel([commit("a", null), commit("b", null)], { a: into("ABC-5", true), b: into("ABC-6", true) })).toBe("Ungroup")
    expect(formatUngroupLabel([commit("a", null)], { a: into("ABC-7", true) })).toBe("Ungroup: Move Back to ABC-7")
  })
})
