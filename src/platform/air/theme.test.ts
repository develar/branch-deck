import { describe, expect, it } from "vite-plus/test"
import { AIR_VARIABLES_KEY, AirTheme, HOST_VARIABLE_PREFIX } from "@/platform/air/theme"
import { createFakeStyleDocument } from "@/test-support/fake-style-document"

describe("AirTheme", () => {
  it("writes standard style variables (except bundled fonts), Air extension variables, and switches html-kit sheets", () => {
    const { doc, props, dataset, styles } = createFakeStyleDocument()
    const win = {
      document: doc,
      matchMedia: (query: string) => ({ matches: false, media: query }) as MediaQueryList,
    } as unknown as Window
    const theme = new AirTheme(win)

    theme.apply({
      theme: "dark",
      styles: {
        variables: {
          "--color-background-primary": "#2b2d30",
          "--color-border-tertiary": "#33353b",
          "--font-sans": '"SF Pro", sans-serif',
          "--font-mono": '"Menlo", monospace',
        },
      },
      [AIR_VARIABLES_KEY]: {
        "--air-control-bg": "#1e1f22",
        "--air-selection-bg": "#2e436e",
      },
    })

    expect(dataset.airTheme).toBe("dark")
    expect(props.get(`${HOST_VARIABLE_PREFIX}color-background-primary`)).toBe("#2b2d30")
    expect(props.get("--color-background-primary")).toBe("#2b2d30")
    expect(props.get("--air-control-bg")).toBe("#1e1f22")
    expect(props.get("--air-selection-bg")).toBe("#2e436e")
    // Bundled font stacks stay owned by Branch Deck's @theme inline
    expect(props.get(`${HOST_VARIABLE_PREFIX}font-sans`)).toBe('"SF Pro", sans-serif')
    expect(props.has("--font-sans")).toBe(false)
    expect(props.has("--font-mono")).toBe(false)

    const darkKit = styles.find(style => style.attrs["data-air-kit"] === "dark")!
    const lightKit = styles.find(style => style.attrs["data-air-kit"] === "light")!
    expect(darkKit.media).toBe("all")
    expect(lightKit.media).toBe("not all")

    // Clearing styles removes both --air-host-* and direct variables
    theme.apply({
      styles: { variables: { "--color-background-primary": "" } },
      [AIR_VARIABLES_KEY]: { "--air-control-bg": "" },
    })
    expect(props.has(`${HOST_VARIABLE_PREFIX}color-background-primary`)).toBe(false)
    expect(props.has("--color-background-primary")).toBe(false)
    expect(props.has("--air-control-bg")).toBe(false)
    expect(props.has("--air-selection-bg")).toBe(false)
  })
})
