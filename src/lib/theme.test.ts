// @spec openspec/specs/repository/settings/spec.md
import { describe, expect, it } from "vite-plus/test"
import { shownLook, shownTheme } from "@/lib/theme"

describe("shownTheme", () => {
  it("follows the system for System, and keeps Light and Dark whatever the system shows", () => {
    expect(shownTheme("system", true)).toBe("dark")
    expect(shownTheme("system", false)).toBe("light")
    expect(shownTheme("light", true)).toBe("light")
    expect(shownTheme("dark", false)).toBe("dark")
  })
})

describe("shownLook", () => {
  it("shows the chosen look in the app, and the look of the app for Default", () => {
    expect(shownLook("classic", "app")).toBe("classic")
    expect(shownLook("ide", "app")).toBe("ide")
    expect(shownLook("auto", "app")).toBe("classic")
  })

  it("shows the IDE look in a view of the IDE whatever the setting", () => {
    expect(shownLook("auto", "ide")).toBe("ide")
    expect(shownLook("classic", "ide")).toBe("ide")
    expect(shownLook("ide", "ide")).toBe("ide")
  })
})
