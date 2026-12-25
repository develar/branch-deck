// @spec openspec/specs/branch/refusals/spec.md
import { describe, expect, it, vi } from "vite-plus/test"
import type { ExitStarts } from "@/hooks/exits"
import { withExits } from "@/hooks/exits"
import type { Exit } from "@/lib/bindings"
import type { MenuItem } from "@/lib/menu"
import { FROM_MENU } from "@/lib/menu"

function starts(): ExitStarts & { readonly calls: string[] } {
  const calls: string[] = []
  return { calls, landInPieces: root => void calls.push(`pieces ${root}`), pushAlone: key => void calls.push(`push ${key}`), showReview: key => void calls.push(`review ${key}`) }
}

function item(id: string, exits?: Exit[]): MenuItem {
  return { id, label: id, onSelect: vi.fn(), ...(exits !== undefined && { exits, disabled: true }) }
}

const ids = (groups: MenuItem[][]) => groups.map(group => group.map(it => it.id))

describe("withExits", () => {
  it("puts the way out under the first disabled item it helps, once in the menu", () => {
    const show: Exit = { kind: "showBranch", branch: "auth" }
    const groups = withExits([[item("safe-push", [show]), item("dry-run", [show])], [item("push", [show])]], "login", starts())
    expect(ids(groups)).toEqual([["safe-push", "exit-show:auth", "dry-run"], ["push"]])
    expect(groups[0]![1]).toMatchObject({ label: "Show auth" })
    expect(groups[0]![1]!.disabled).toBeUndefined()
  })

  it("adds none the menu offers itself: its own row, an item that can run", () => {
    const own: Exit = { kind: "showBranch", branch: "login" }
    const unpark: Exit = { kind: "unpark", branch: "login" }
    expect(ids(withExits([[item("safe-push", [own, unpark])], [item("unpark")]], "login", starts()))).toEqual([["safe-push"], ["unpark"]])
    // disabled, it offers nothing
    expect(ids(withExits([[item("safe-push", [unpark])], [item("unpark", [])]], "login", starts()))).toEqual([["safe-push", "exit-unpark:login"], ["unpark"]])
  })

  it("goes into submenus, and runs what the exit names", () => {
    const run = starts()
    const stack: MenuItem = { ...item("stack"), children: [item("stack:safe-push", [{ kind: "landInPieces", root: "air" }])] }
    const [[parent]] = withExits([[stack]], "stack:air", run) as [[MenuItem]]
    const way = parent.children![1]!
    expect(way.label).toBe("Land in Pieces")
    way.onSelect(FROM_MENU)
    expect(run.calls).toEqual(["pieces air"])
  })
})
