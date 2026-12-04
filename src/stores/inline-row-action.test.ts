// @spec openspec/specs/branch/unapply/spec.md
import { beforeEach, describe, expect, it } from "vite-plus/test"
import { inlineRowActionStore, openInline, withRowProgress } from "@/stores/inline-row-action"

beforeEach(() => {
  inlineRowActionStore.setState({ activeInline: null })
})

describe("withRowProgress", () => {
  it("keeps the form of a run whose wait for the repository lock the user stopped, and closes it after a failure or once done", async () => {
    openInline("squash-fixups", "auth")
    expect(
      await withRowProgress("auth", async stopped => {
        stopped()
        return false
      }),
    ).toBe(false)
    expect(inlineRowActionStore.getState().activeInline).toMatchObject({ type: "squash-fixups", branchName: "auth" })

    expect(await withRowProgress("auth", async () => false)).toBe(false)
    expect(inlineRowActionStore.getState().activeInline).toBeNull()

    openInline("unapply", "auth")
    expect(await withRowProgress("auth", async () => true)).toBe(true)
    expect(inlineRowActionStore.getState().activeInline).toBeNull()
  })

  it("shows the form again after a failure with keepFormOnFailure, and after a stop too", async () => {
    openInline("rename", "auth")
    expect(await withRowProgress("auth", async () => false, { keepFormOnFailure: true })).toBe(false)
    expect(inlineRowActionStore.getState().activeInline?.type).toBe("rename")
    await withRowProgress(
      "auth",
      async stopped => {
        stopped()
        return false
      },
      { keepFormOnFailure: true },
    )
    expect(inlineRowActionStore.getState().activeInline?.type).toBe("rename")
  })
})
