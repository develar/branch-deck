// The copy of the contract of Air (openspec/specs/repository/ide-embedding/spec.md, "Contract: The copy of the contract
// is valid against its schema"): each line of docs/design/ide-embedding/protocol/corpus/*.ndjson against
// x-air-app.schema.json, each result and action the line schema takes as any value against the def of its method, the
// answer of each in-host call against the def of its step (the README of the copy), and each app file, the example and
// those the corpus writes, against air-app.schema.json. The check of idea-1 (`channel/tests/contract.rs` of air-apps)
// has the same rules.
// Ajv validates JSON Schema 2020-12, the draft of both schemas
import { Ajv2020 } from "ajv/dist/2020.js"
import type { ValidateFunction } from "ajv/dist/2020.js"
import { describe, expect, it } from "vite-plus/test"
import { parse } from "yaml"
import { acceptingTokens, schemaProblems } from "@/test-support/schema-problems"

const PROTOCOL = "/docs/design/ide-embedding/protocol"
const raw = (files: Record<string, string>) => Object.fromEntries(Object.entries(files).map(([path, text]) => [path.slice(PROTOCOL.length + 1), text]))
const FILES = raw(
  import.meta.glob<string>(
    ["/docs/design/ide-embedding/protocol/*.json", "/docs/design/ide-embedding/protocol/corpus/*.ndjson", "/docs/design/ide-embedding/protocol/examples/*.yaml"],
    { query: "?raw", import: "default", eager: true },
  ),
)

const lineSchema = JSON.parse(FILES["x-air-app.schema.json"]!) as { $id: string }
const appSchema = JSON.parse(FILES["air-app.schema.json"]!) as object
const ajv = new Ajv2020({ strict: false, allErrors: true })
const validLine = ajv.compile(acceptingTokens(lineSchema))
const validApp = ajv.compile(acceptingTokens(appSchema))

/** The def `name` of the line schema */
function def(name: string): ValidateFunction {
  const validate = ajv.getSchema(`${lineSchema.$id}#/$defs/${name}`)
  if (validate === undefined) {
    throw new Error(`x-air-app.schema.json has no def ${name}`)
  }
  return validate
}

/** The def of the result of each request, by its link and its method (the README of the copy, "A line") */
const RESULTS: Readonly<Record<string, Readonly<Record<string, string>>>> = {
  ide: { "x-air-ide/appsWake": "AppsWakeResult" },
  page: { initialize: "PageInitializeResult", "x-air-app/viewOpen": "ViewOpenResult" },
  app: { initialize: "AppInitializeResult", "x-air-app/subscribe": "AppSubscribeResult", "x-air-app/openView": "AppOpenViewResult" },
  frame: { "ui/initialize": "FrameInitializeResult", "x-air-app/subscribe": "FrameSubscribeResult" },
}

/** The def of the answer `appAnswer` of each in-host call, by the step of the call */
const IN_HOST_RESULTS: Readonly<Record<string, string>> = { appCall: "AppToolCallResult", appsList: "AppsListResult" }

interface Line {
  readonly id?: unknown
  readonly result?: unknown
  readonly link?: string
  readonly from?: string
  readonly message?: {
    readonly id?: unknown
    readonly method?: string
    readonly result?: unknown
    readonly params?: {
      readonly channel?: string
      readonly action?: { readonly type?: string; readonly key?: string; readonly value?: { readonly problem?: { readonly reason?: string } } }
    }
  }
  readonly step?: string
  readonly path?: string
  readonly text?: string
  readonly state?: { readonly link: string; readonly channel?: string; readonly state: unknown }
}

/**
 * The types of the state actions of the apps channel, the def `AppsAction`, and of the apps host channel, the def
 * `AppsHostAction`; each other action is an intent
 */
const STATE_ACTIONS = new Set([
  "x-air-ide/appEntrySet",
  "x-air-ide/appEntryRemoved",
  "x-air-ide/appConsentRequestsChanged",
  "x-air-ide/appsAttachmentSet",
  "x-air-ide/appsAttachmentRemoved",
])

/** The defs of a state action, of an intent and of a state of the channel `channel`; an apps host channel has its own */
function channelDefs(channel: string | undefined): { action: string; intent: string; state: string } {
  return channel?.startsWith("x-air-ide:/appsHost/") === true
    ? { action: "AppsHostAction", intent: "AppsHostIntent", state: "AppsHostState" }
    : { action: "AppsAction", intent: "AppsIntent", state: "AppsState" }
}

/** The reasons of a problem of an app file that a schema sees: the file does not parse, or its format is another */
const INVALID_FILE = new Set(["invalidFile", "unsupportedFormat"])

/**
 * The reason of the problem the first entry of the app `id` after the line `index` names, before the next write of its
 * file; null without one
 */
function problemOfEntry(lines: readonly Line[], index: number, id: string): string | null {
  const path = lines[index]?.path
  for (const line of lines.slice(index + 1)) {
    if (line.step !== undefined && line.path === path) {
      return null
    }
    const action = line.message?.params?.action
    if (line.link === "ide" && line.message?.method === "action" && action?.type === "x-air-ide/appEntrySet" && action.key === id) {
      return action.value?.problem?.reason ?? null
    }
  }
  return null
}

/** The problems of the corpus file `name`, one line each */
function corpusProblems(name: string, text: string): string[] {
  const found: string[] = []
  if (!text.endsWith("\n")) {
    found.push(`${name}: no newline at its end`)
  }
  const texts = text.split("\n").filter(line => line !== "")
  const lines = texts.map((line, index) => {
    try {
      return JSON.parse(line) as Line
    } catch {
      found.push(`${name}:${index + 1} is no JSON`)
      return {}
    }
  })
  const requests = new Map<string, string>()
  const inHost = new Map<string, string>()
  lines.forEach((line, index) => {
    const where = `${name}:${index + 1}`
    if (JSON.stringify(line) !== texts[index]) {
      found.push(`${where} is not compact JSON`)
    }
    found.push(...schemaProblems(validLine, line).map(problem => `${where} ${problem}`))
    const id = JSON.stringify(line.id)
    if (line.step !== undefined && IN_HOST_RESULTS[line.step] !== undefined) {
      inHost.set(id, line.step)
    }
    const call = line.step === "appAnswer" && line.result !== undefined ? inHost.get(id) : undefined
    if (call !== undefined) {
      const answer = IN_HOST_RESULTS[call]!
      found.push(...schemaProblems(def(answer), line.result).map(problem => `${where} the answer of ${call} (${answer}): ${problem}`))
    }
    const message = line.message
    if (message !== undefined && line.link !== undefined) {
      if (message.method !== undefined && message.id !== undefined) {
        requests.set(`${line.link}:${JSON.stringify(message.id)}`, message.method)
      }
      const method = message.result === undefined ? undefined : requests.get(`${line.link}:${JSON.stringify(message.id)}`)
      const result = method === undefined ? undefined : RESULTS[line.link]?.[method]
      if (result !== undefined) {
        found.push(...schemaProblems(def(result), message.result).map(problem => `${where} the result of ${method} (${result}): ${problem}`))
      }
      const action = message.params?.action
      if (line.link === "ide" && message.method === "action" && action !== undefined) {
        const defs = channelDefs(message.params?.channel)
        const shape = STATE_ACTIONS.has(action.type ?? "") ? defs.action : defs.intent
        found.push(...schemaProblems(def(shape), action).map(problem => `${where} the action (${shape}): ${problem}`))
      }
      const snapshot = (message.result as { snapshot?: { resource?: string; state?: unknown } } | undefined)?.snapshot
      if (line.link === "ide" && typeof snapshot?.state === "object" && snapshot.state !== null) {
        const state = channelDefs(snapshot.resource).state
        found.push(...schemaProblems(def(state), snapshot.state).map(problem => `${where} the snapshot (${state}): ${problem}`))
      }
    }
    if (line.state?.link === "ide") {
      const state = channelDefs(line.state.channel).state
      found.push(...schemaProblems(def(state), line.state.state).map(problem => `${where} the state (${state}): ${problem}`))
    }
    if (line.step === "file" && line.path?.endsWith(".yaml") === true && line.text !== undefined) {
      const id = line.path.slice(line.path.lastIndexOf("/") + 1, -".yaml".length)
      const expectedInvalid = INVALID_FILE.has(problemOfEntry(lines, index, id) ?? "")
      let file: unknown
      try {
        file = parse(line.text) as unknown
      } catch {
        if (!expectedInvalid) {
          found.push(`${where} the app file ${id}.yaml does not parse`)
        }
        return
      }
      const fileProblems = schemaProblems(validApp, file)
      if (expectedInvalid && fileProblems.length === 0) {
        found.push(`${where} the app file ${id}.yaml is valid, while its entry names a problem of the file`)
      } else if (!expectedInvalid) {
        found.push(...fileProblems.map(problem => `${where} the app file ${id}.yaml: ${problem}`))
      }
    }
  })
  return found
}

describe("The copy of the contract", () => {
  it("each line of the corpus is valid, each result and action by the def of its method, and each app file the corpus writes", () => {
    const corpus = Object.entries(FILES).filter(([path]) => path.startsWith("corpus/"))
    expect(corpus.map(([path]) => path)).toContain("corpus/branch-deck-app.ndjson")
    expect(corpus.flatMap(([path, text]) => corpusProblems(path, text))).toEqual([])
  })

  it("the example app file is valid against air-app.schema.json", () => {
    const example = parse(FILES["examples/branch-deck.yaml"]!) as unknown
    expect(schemaProblems(validApp, example)).toEqual([])
    // the schema has teeth: a file of another major is refused
    expect(validApp({ ...(example as object), format: 2 })).toBe(false)
  })
})
