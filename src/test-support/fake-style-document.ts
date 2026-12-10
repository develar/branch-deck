export interface FakeStyleElement {
  dataset: Record<string, string>
  attrs: Record<string, string>
  media: string
  textContent: string
  setAttribute(name: string, value: string): void
}

/** Minimal `Document` double for unit tests that mount `<style data-air-kit="light|dark">` and write root variables */
export function createFakeStyleDocument() {
  const styles: FakeStyleElement[] = []
  const props = new Map<string, string>()
  const dataset: Record<string, string> = {}
  const doc = {
    documentElement: {
      dataset,
      style: {
        setProperty(name: string, value: string): void {
          props.set(name, value)
        },
        removeProperty(name: string): void {
          props.delete(name)
        },
      },
    },
    createElement(): FakeStyleElement {
      const element: FakeStyleElement = {
        dataset: {},
        attrs: {},
        media: "",
        textContent: "",
        setAttribute(name, value) {
          element.attrs[name] = value
        },
      }
      return element
    },
    head: {
      querySelector(selector: string): FakeStyleElement | null {
        const match = /style\[data-air-kit="(light|dark)"\]/.exec(selector)
        if (match === null) {
          return null
        }
        return styles.find(style => style.attrs["data-air-kit"] === match[1]) ?? null
      },
      append(element: FakeStyleElement): void {
        styles.push(element)
      },
    },
  } as unknown as Document
  return { doc, props, dataset, styles }
}
