import { describe, expect, it } from "vite-plus/test"
import { applyHtmlKit } from "@/lib/html-kit"
import { createFakeStyleDocument } from "@/test-support/fake-style-document"

describe("applyHtmlKit", () => {
  it("mounts both light and dark html-kit sheets once inside @layer air-kit and switches media without reparsing", () => {
    const { doc, styles } = createFakeStyleDocument()
    applyHtmlKit(doc, false)
    expect(styles).toHaveLength(2)

    const light = styles.find(style => style.attrs["data-air-kit"] === "light")!
    const dark = styles.find(style => style.attrs["data-air-kit"] === "dark")!
    expect(light.media).toBe("all")
    expect(dark.media).toBe("not all")
    expect(light.textContent).toContain("@layer properties, theme, base, air-kit, components, utilities;")
    expect(light.textContent).toContain("@layer air-kit {")
    expect(light.textContent).toContain(":where(.ide-header){")
    expect(light.textContent).toContain(":where(.ide-bar){")
    expect(light.textContent).toContain(":where(.ide-chip){")
    // the scroll bars of the kit only in the IDE look: the classic look keeps those of the system
    expect(light.textContent).toContain(':where([data-look="ide"], [data-look="ide"] *)::-webkit-scrollbar{')
    expect(light.textContent).not.toContain(":where(*)::-webkit-scrollbar")

    applyHtmlKit(doc, true)
    expect(styles).toHaveLength(2)
    expect(light.media).toBe("not all")
    expect(dark.media).toBe("all")
  })

  it("ignores missing documents cleanly", () => {
    expect(() => applyHtmlKit(null, false)).not.toThrow()
    expect(() => applyHtmlKit(undefined, true)).not.toThrow()
  })
})
