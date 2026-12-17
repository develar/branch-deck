import { beforeEach, describe, expect, it, vi } from "vite-plus/test"
import { cancelAutoMerge } from "@/lib/auto-merge-news"
import type { ApiError, Intent, Outcome, Plan } from "@/lib/bindings"
import { toastKeys } from "@/lib/event-toast"
import { cancelSafePushWhenApproved } from "@/lib/safe-push-when-approved"
import type { IntentRun } from "@/model/intents"

const { runIntent, notifyError, showEventToast } = vi.hoisted(() => ({
  runIntent: vi.fn<(_repositoryPath: string, _intent: Intent) => Promise<IntentRun>>(),
  notifyError: vi.fn(),
  showEventToast: vi.fn(),
}))

vi.mock("@/model/intents", async importOriginal => ({ ...(await importOriginal<typeof import("@/model/intents")>()), runIntent }))
vi.mock("@/lib/errors", async importOriginal => ({ ...(await importOriginal<typeof import("@/lib/errors")>()), notifyError }))
vi.mock("@/lib/event-toast", async importOriginal => ({ ...(await importOriginal<typeof import("@/lib/event-toast")>()), showEventToast }))

const NETWORK_ERROR = { code: "network_error", message: "GitHub is down" } as ApiError

function ranOutcome(error?: ApiError): IntentRun {
  const outcome = {
    op: "op",
    newsKey: null,
    versionAfter: null,
    undo: null,
    stats: {},
    result: { kind: "none" },
    effects: error == null ? [] : [{ effect: { kind: "disableAutoMerge", number: 7 }, status: { kind: "failed", error } }],
  }
  return {
    kind: "ran",
    plan: { effects: [] } as unknown as Plan,
    outcome: outcome as unknown as Outcome,
  }
}

describe("cancelPullRequestAutomation", () => {
  beforeEach(() => {
    runIntent.mockReset()
    notifyError.mockReset()
    showEventToast.mockReset()
  })

  it("disables auto-merge and updates the pull request toast on success", async () => {
    runIntent.mockResolvedValueOnce(ranOutcome())
    await cancelAutoMerge("/repo", 7, "auth")
    expect(runIntent).toHaveBeenCalledWith("/repo", { kind: "disableAutoMerge", number: 7 })
    expect(notifyError).not.toHaveBeenCalled()
    expect(showEventToast).toHaveBeenCalledTimes(1)
    const call = showEventToast.mock.calls[0]![0] as { key: string; render: () => unknown }
    expect(call.key).toBe(toastKeys.autoMerge("/repo", 7))
    expect(call.render()).toEqual({
      type: "info",
      title: "Canceled the auto-merge of #7",
      description: "GitHub merges auth no more by itself",
    })
  })

  it("notifies with the auto-merge failure title when disabling auto-merge fails", async () => {
    runIntent.mockResolvedValueOnce(ranOutcome(NETWORK_ERROR))
    await cancelAutoMerge("/repo", 7, "auth")
    expect(notifyError).toHaveBeenCalledWith("Cannot cancel the auto-merge of #7", NETWORK_ERROR)
    expect(showEventToast).not.toHaveBeenCalled()
  })

  it("disarms Safe Push When Approved and updates the pull request toast on success", async () => {
    runIntent.mockResolvedValueOnce(ranOutcome())
    await cancelSafePushWhenApproved("/repo", 12, "login")
    expect(runIntent).toHaveBeenCalledWith("/repo", { kind: "disarmPullRequest", number: 12 })
    expect(notifyError).not.toHaveBeenCalled()
    expect(showEventToast).toHaveBeenCalledTimes(1)
    const call = showEventToast.mock.calls[0]![0] as { key: string; render: () => unknown }
    expect(call.key).toBe(toastKeys.autoMerge("/repo", 12))
    expect(call.render()).toEqual({
      type: "info",
      title: "Canceled Safe Push When Approved of #12",
      description: "An approval starts no Safe Push of login by itself",
    })
  })

  it("notifies with the Safe Push When Approved failure title when disarming fails", async () => {
    runIntent.mockResolvedValueOnce({ kind: "failed", error: NETWORK_ERROR })
    await cancelSafePushWhenApproved("/repo", 12, "login")
    expect(notifyError).toHaveBeenCalledWith("Cannot cancel Safe Push When Approved of #12", NETWORK_ERROR)
    expect(showEventToast).not.toHaveBeenCalled()
  })
})
