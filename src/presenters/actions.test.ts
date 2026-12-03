// @spec openspec/specs/branch/branch-row/spec.md
import { describe, expect, it } from "vite-plus/test"
import type { ActionBlocker, ActionId, ActionState, Intent, Reason, RunningOperation } from "@/lib/bindings"
import { ACTION_LOOKS, formatActionBlocker, getStartActionItems, presentAction } from "@/presenters/actions"
import type { OperationNames, OperationWords } from "@/presenters/operations"
import { presentOperationBusy, presentOperationLabel } from "@/presenters/operations"
import { formatStackHold } from "@/presenters/reasons"
import { disabled, enabled } from "@/test-support/actions"

/** The operation `id` of the view of the session with `intent` at `step`, of this app unless `origin` says otherwise */
function operation(id: string, intent: Intent, step: RunningOperation["step"], origin: RunningOperation["origin"] = { kind: "thisProcess" }): RunningOperation {
  return { id, intent, resources: [], step, origin, moves: [] }
}

/** Every action Rust offers and an example of every blocker it gives (`action_catalog_test.rs` writes it) */
const CATALOG = Object.values(
  import.meta.glob<{ ids: ActionId[]; blockers: [ActionId, ActionBlocker][] }>("/crates/domain-policy/actions.json", { eager: true, import: "default" }),
)[0]!

describe("the actions Rust offers", () => {
  const unstack: Intent = { kind: "rewrite", rewrite: "unstack", branchName: "oauth", witness: { head: "h", storeTips: { issueGroups: null, stackParents: null, parked: null } } }

  it("presents every action of the catalog Rust writes by its id, with its look", () => {
    expect(CATALOG.ids.length).toBeGreaterThan(0)
    for (const id of CATALOG.ids) {
      const item = presentAction(enabled(id), id, { onSelect: () => {} }, { subject: "auth", operations: {}, named: {} })
      expect(item).toMatchObject({ id, label: ACTION_LOOKS[id].label, icon: ACTION_LOOKS[id].icon })
      expect(item?.disabled).toBeUndefined()
    }
    // the look covers no id Rust doesn't offer
    expect(Object.keys(ACTION_LOOKS).toSorted()).toEqual(CATALOG.ids.toSorted())
  })

  it("words every blocker of the catalog as the page says it", () => {
    const restart = operation("01JBUSY0000000000000000000", { kind: "restartRobot", robotId: "r1" }, { kind: "starting" })
    const words = { subject: "auth", statusText: "merge conflict", operations: { [restart.id]: restart }, named: {} }
    expect(CATALOG.blockers.map(([id, blocker]) => formatActionBlocker(id, blocker, words))).toEqual([
      "Parked: Unpark it to push",
      "Wait for the sync to finish",
      "Waits for GitHub to list the pull requests",
      "Waits for the answer of Patronus",
      "Patronus didn't tell why the Safe Push failed (502 Bad Gateway): Check Approvals Again asks again",
      "Wait for the sync to finish",
      "Waits for the first sync",
      "The branch failed to sync: merge conflict",
      "auth is in a stack cycle",
      "No commits to push",
      "No commits to review",
      "The branch has no commits",
      "The remote branch is up to date",
      "#7 is a draft: mark it ready for review on GitHub first",
      "auth has no open pull request: Create Pull Request… asks for a review as it opens one",
      "No GitHub token to see pull requests",
      "A comment on #7 runs the default checks: it can't choose a profile",
      "Every commit of the branch has an issue reference",
      "A Safe Push of auth is running: wait until it merges, or restart it on the current branch: it lands whatever a park says",
      "login asks first in its row: the push drops remote commits",
      "Only auth has commits to push: its own push sends them",
      "Landed in master with deploy and side-test: nothing of auth and its children is left to push",
      "The branches of the stack are on the remote. Its stack branch goes there with the pull request or the Safe Push of the whole stack",
      "The branches of the stack are on the remote. The whole stack branch stays: its push would drop remote commits it lacks",
      "Nothing to push: the stack is on the remote",
      "Landed in origin/master",
      "Your own pull request: GitHub takes no review of its author",
      "You approved 01234567",
      "You approved every pull request of the stack on the commits it shows",
      "Pull request #101 is merged",
      "Reading the branch Patronus pushes into…",
      "Patronus pushes into a branch of origin: the baseline is none",
      "Patronus starts a Safe Push only from a pull request into master: #101 goes into release/253",
      "#102 is a review after landing: its change is in master already, so there is nothing to Safe Push",
      "Restarting robot r1…",
    ])
  })

  it("says why Push with Children leaves the stack branch of the whole stack as it is, and names the children that ask first", () => {
    const words = { subject: "auth", operations: {}, named: {} }
    const nothing = (why: Extract<ActionBlocker, { code: "nothingBeyond" }>["why"]) => formatActionBlocker("push-with-children", { code: "nothingBeyond", why }, words)
    const conflict = { commit: "0123456789abcdef", files: ["a.kt"] }
    const notBuilt: Reason = { code: "stackNotBuilt", root: "auth", state: "Conflict", blockedBy: null, conflict, error: null }
    expect(nothing({ kind: "stackBranch", along: { kind: "notBuilt", reason: notBuilt } })).toBe(
      "The branches of the stack are on the remote. The stack branch conflicts at 01234567 in a.kt: the stack lands in pieces",
    )
    const held: Reason = { code: "stackHeld", root: "auth", robotId: "robot-1", mode: "rebaseAutosquash" }
    expect(nothing({ kind: "stackBranch", along: { kind: "held", reason: held } })).toBe(`The branches of the stack are on the remote. ${formatStackHold(held)}`)
    expect(nothing({ kind: "askFirst", names: ["login", "oauth"] })).toBe("login and oauth ask first in their rows: the push drops remote commits")
    expect(nothing({ kind: "landed", by: [], own: true, target: "master" })).toBe("Merged by Patronus: nothing of auth and its children is left to push")
  })

  it("disables an item with the words of its blocker, the step's for a reason of the next step, and offers none Rust doesn't", () => {
    const step: ActionBlocker = { code: "step", blocker: { code: "step" } }
    expect(
      presentAction(
        [disabled("safe-push", step)],
        "safe-push",
        { label: "Safe Push · 3", onSelect: () => {} },
        { subject: "auth", step: "Waits for the approval of Ann", operations: {}, named: {} },
      ),
    ).toMatchObject({
      id: "safe-push",
      label: "Safe Push · 3",
      kbds: ["s"],
      disabled: true,
      description: "Waits for the approval of Ann",
    })
    expect(presentAction(enabled("push"), "dry-run", { onSelect: () => {} }, { subject: "auth", operations: {}, named: {} })).toBeNull()
    // a surface without the key leaves it out
    expect(presentAction(enabled("push"), "push", { onSelect: () => {}, kbds: null }, { subject: "auth", operations: {}, named: {} })?.kbds).toBeUndefined()
  })

  it("lays the operations of the session over an item as Rust decides it: its own runs, a rewrite waits behind HEAD, a remote action is busy", () => {
    const push: Intent = { kind: "push", subject: { kind: "branch", name: "auth" }, scope: { kind: "alone" }, expectRemote: null, force: false, restartRunning: false }
    const operations = {
      u1: operation("u1", unstack, { kind: "rewriting" }),
      u2: operation("u2", { ...unstack, branchName: "auth" } as Intent, { kind: "queued", behind: "u1" }),
      l1: operation("l1", unstack, { kind: "waitingForLock", holder: { tool: "bd", command: "brd pick", pid: 4242, held_for: 12 } }),
      p1: operation("p1", push, { kind: "pushing" }, { kind: "otherProcess", tool: "bd", pid: 4242 }),
    }
    const item = (action: ActionState, named: OperationNames = {}) => presentAction([action], action.id, { onSelect: () => {} }, { subject: "auth", operations, named })
    expect(item({ id: "unstack", availability: { kind: "running", op: "u1" } })).toMatchObject({ running: true, disabled: true, description: "Unstacking oauth…" })
    expect(item({ id: "unstack", availability: { kind: "queued", op: "u2", behind: "u1" } })).toMatchObject({
      running: true,
      disabled: true,
      description: "Queued behind Unstacking oauth…",
    })
    expect(item({ id: "unstack", availability: { kind: "running", op: "l1" } })?.description).toBe("Waiting for `brd pick` (pid 4242, for 12 s)…")
    // its start goes to the session, which queues it
    const waits = item({ id: "rename", availability: { kind: "waits", op: "u1" } })
    expect(waits).toMatchObject({ description: "Waits for Unstacking oauth…" })
    expect(waits?.disabled).toBeUndefined()
    expect(item({ id: "push", availability: { kind: "disabled", reason: { code: "busy", op: "p1" } } })).toMatchObject({ disabled: true, description: "bd: Pushing branch auth…" })
  })

  it("names an operation this window started as its surface named it, from the names the caller passes", () => {
    const operations = {
      u1: operation("u1", unstack, { kind: "rewriting" }),
      u2: operation("u2", { ...unstack, branchName: "auth" } as Intent, { kind: "queued", behind: "u1" }),
      u3: operation("u3", { ...unstack, branchName: "auth" } as Intent, { kind: "rewriting" }),
    }
    const named: OperationNames = { u1: { label: "Unstacking oauth from auth" } }
    const item = (action: ActionState) => presentAction([action], action.id, { onSelect: () => {} }, { subject: "auth", operations, named })
    expect(item({ id: "unstack", availability: { kind: "running", op: "u1" } })?.description).toBe("Unstacking oauth from auth…")
    expect(item({ id: "unstack", availability: { kind: "queued", op: "u2", behind: "u1" } })?.description).toBe("Queued behind Unstacking oauth from auth…")
    expect(item({ id: "push", availability: { kind: "disabled", reason: { code: "busy", op: "u1" } } })?.description).toBe("Unstacking oauth from auth…")
    // the one it didn't start, as the view names it
    expect(item({ id: "unstack", availability: { kind: "running", op: "u3" } })?.description).toBe("Unstacking auth…")
  })

  it("says on an item that runs as an operation its busy state as its row does, and names the one an item waits for or is busy behind", () => {
    const push: Intent = { kind: "push", subject: { kind: "branch", name: "auth" }, scope: { kind: "alone" }, expectRemote: null, force: false, restartRunning: false }
    const holder = { tool: "bd", command: "brd pick", pid: 4242, held_for: 12 } as const
    const operations = {
      u1: operation("u1", unstack, { kind: "rewriting" }),
      s1: operation("s1", unstack, { kind: "waitingForSync" }),
      l1: operation("l1", unstack, { kind: "waitingForLock", holder }),
      q1: operation("q1", { ...unstack, branchName: "auth" } as Intent, { kind: "queued", behind: "u1" }),
      b1: operation("b1", push, { kind: "pushing" }, { kind: "otherProcess", tool: "bd", pid: 4242 }),
    }
    const words: OperationWords = { operations, named: { u1: { label: "Unstacking oauth from auth" } } }
    const item = (action: ActionState) => presentAction([action], action.id, { onSelect: () => {} }, { subject: "auth", ...words })
    const row = (op: keyof typeof operations) => `${presentOperationBusy(operations[op], words)}…`
    // its own intent of this process runs or waits: the item says what the "⋯" of its row says
    for (const op of ["u1", "s1", "l1"] as const) {
      expect(item({ id: "unstack", availability: { kind: "running", op } })?.description).toBe(row(op))
    }
    expect(item({ id: "unstack", availability: { kind: "running", op: "s1" } })?.description).toBe("Unstacking oauth after the sync…")
    expect(item({ id: "unstack", availability: { kind: "queued", op: "q1", behind: "u1" } })?.description).toBe(row("q1"))
    expect(row("q1")).toBe("Queued behind Unstacking oauth from auth…")
    // a start that waits behind an operation, and an item an operation keeps busy, name it as its row does
    for (const op of ["u1", "s1"] as const) {
      const name = presentOperationLabel(operations[op], words.named)
      expect(item({ id: "rename", availability: { kind: "waits", op } })?.description).toBe(`Waits for ${name}…`)
      expect(item({ id: "push", availability: { kind: "disabled", reason: { code: "busy", op } } })?.description).toBe(`${name}…`)
    }
    // an operation of another process only keeps an item busy (`with_operations`): named as its row
    expect(item({ id: "push", availability: { kind: "disabled", reason: { code: "busy", op: "b1" } } })?.description).toBe(row("b1"))
    expect(row("b1")).toBe("bd: Pushing branch auth…")
  })
})

describe("the actions of a start", () => {
  const NO_WORDS: OperationWords = { operations: {}, named: {} }

  /** A Safe Push of auth whose answer was lost, sent through the API, or as a comment on #7 */
  function lost(pullRequest: number | null): RunningOperation {
    return {
      id: "01LOST",
      intent: { kind: "land", subject: { kind: "branch", name: "auth" }, mode: "rebaseAutosquash", profile: { kind: "default" } },
      resources: [],
      step: { kind: "startUnknown", sentAt: 1_800_000_000, url: "https://patronus.example", pullRequest },
      origin: { kind: "otherProcess", tool: "bd", pid: 4242 },
      moves: [],
    }
  }

  it("offers Open in Patronus where its robot would be and Forget This Start, which says Patronus may still run it", () => {
    const offered = [...enabled("open-unknown-start"), ...enabled("forget-start")]
    expect(getStartActionItems(lost(null), offered, NO_WORDS).map(item => [item.id, item.label, item.description ?? null])).toEqual([
      ["open-unknown-start", "Open in Patronus", null],
      ["forget-start", "Forget This Start", "Lets auth start again. Patronus may still run the start that was sent: its robot shows once Patronus lists it"],
    ])
    expect(getStartActionItems(lost(7), offered, NO_WORDS)[0]?.label).toBe("Open Pull Request #7")
    expect(getStartActionItems(lost(null), undefined, NO_WORDS)).toEqual([])
  })

  it("offers Cancel of a start that runs as Rust offers it, which says what a cancel at its step leaves", () => {
    const running = (step: RunningOperation["step"], mode: "rebaseAutosquash" | "dryRun" = "rebaseAutosquash"): RunningOperation => ({
      ...lost(null),
      id: "01RUN",
      intent: { kind: "land", subject: { kind: "branch", name: "auth" }, mode, profile: { kind: "default" } },
      step,
      origin: { kind: "thisProcess" },
    })
    const offered = enabled("cancel-start")
    const words = (operation: RunningOperation) => getStartActionItems(operation, offered, NO_WORDS).map(item => [item.id, item.label, item.description ?? null])
    expect(words(running({ kind: "checking" }))).toEqual([["cancel-start", "Cancel", "Cancel the Safe Push of auth: nothing is pushed or started"]])
    expect(words(running({ kind: "pushing" }, "dryRun"))).toEqual([["cancel-start", "Cancel", "Cancel the Dry Run of auth: the push goes to its end, no robot starts"]])
  })
})
