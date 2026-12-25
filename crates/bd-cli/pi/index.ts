// The Pi extension of Branch Deck (openspec/specs/cli/pi-extension/spec.md), which `brd install` writes as
// `extensions/branch-deck/index.ts`. The `bash` of Pi waits for its command, so an agent that waits for a robot, a build or
// a log sleeps and asks again. The extension gives `bash` the parameter `background`: the call returns at once, and the
// end of the command wakes the session.
//
//   /background [status | off]   the commands that run in the background; off stops them
//
// It is a parameter of `bash` and no tool of its own: junie-pi checks the command of a `bash` call against the
// permissions of the user, and lets a tool it does not know pass unread.
import { closeSync, mkdtempSync, openSync, readSync, fstatSync, writeSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"

const NAME = "branch-deck"
const LAST_LINES = 20
const LAST_BYTES = 16_384
const LONGEST_LINE = 300
const LONGEST_COMMAND = 200

/** The part of the API of Pi that the extension uses. Pi is no dependency of this repository */
type Content = { type: string; text?: string }
type Result = { content: Content[]; details?: unknown }
type Saved = { running?: Command[] }
type Entry = { type: string; customType?: string; data?: Saved }
type Context = {
  cwd: string
  hasUI: boolean
  sessionManager: { getEntries(): Entry[] }
  ui: { setStatus(key: string, text: string | undefined): void; notify(text: string, type: "info"): void }
}
type Input = { command: string; timeout?: number | null; background?: boolean | null }
type Execute = (id: string, input: Input, signal: AbortSignal | undefined, onUpdate: unknown, ctx: Context) => Promise<Result>
type Tool = {
  name: string
  description: string
  parameters: { properties: Record<string, object> }
  promptGuidelines?: readonly string[]
  execute: Execute
}
type ExecOptions = { onData(data: Uint8Array): void; signal?: AbortSignal; timeout?: number; env?: object }
type Operations = { exec(command: string, cwd: string, options: ExecOptions): Promise<{ exitCode: number | null }> }
type BashOptions = { commandPrefix?: string; shellPath?: string; operations?: Operations }
/** What the extension takes from `@earendil-works/pi-coding-agent`, which Pi resolves for its extensions */
export type Sdk = {
  createBashToolDefinition(cwd: string, options: BashOptions): Tool
  createLocalBashOperations(options: { shellPath?: string }): Operations
}
type Pi = {
  on(event: "session_start", handler: (event: unknown, ctx: Context) => Promise<void>): void
  on(event: "session_shutdown", handler: () => void): void
  getSettings(): { shellCommandPrefix?: string; shellPath?: string }
  getAllTools(): { name: string; sourceInfo: { source: string } }[]
  appendEntry(customType: string, data: Saved): void
  sendMessage(message: { customType: string; content: string; display: boolean }, options: { triggerTurn: boolean; deliverAs?: "followUp" }): void
  registerCommand(name: string, command: { description: string; handler(args: string, ctx: Context): Promise<void> }): void
  registerTool(tool: Tool): void
}

/** A command that runs in the background, and the file that its output goes to */
export type Command = { command: string; log: string }

const BACKGROUND = {
  type: "boolean",
  description:
    "true: start the command and return at once; its end wakes this session with the exit code and the last lines of its output. The timeout does not apply. Use it to wait for something and for what takes minutes",
}

const GUIDELINE =
  "Never wait with `sleep` or ask again in a loop. Start `bash` with `background: true` on a command that ends when the thing is done (a build, a test run, `brd robot <branch> --wait`, `tail -f <log> | grep -m1 <word>`), then do other work or end your turn: its end wakes you."

const shortened = (text: string, longest: number) => (text.length > longest ? `${text.slice(0, longest)}…` : text)
const named = (command: string) => `\`${shortened(command.trim().replaceAll(/\s*\n\s*/g, " ; "), LONGEST_COMMAND)}\``

/** The last lines of a log, read from its end: a log may be large */
export function lastLines(log: string): string {
  const file = openSync(log, "r")
  try {
    const { size } = fstatSync(file)
    const buffer = Buffer.alloc(Math.min(size, LAST_BYTES))
    const read = readSync(file, buffer, 0, buffer.length, size - buffer.length)
    const lines = buffer.toString("utf8", 0, read).trimEnd().split("\n")
    return lines
      .slice(-LAST_LINES)
      .map(line => shortened(line, LONGEST_LINE))
      .join("\n")
  } finally {
    closeSync(file)
  }
}

function duration(ms: number): string {
  const seconds = Math.round(ms / 1000)
  return seconds < 120 ? `${seconds} s` : `${Math.round(seconds / 60)} min`
}

export default function (pi: Pi, load: () => Promise<Sdk> = () => import("@earendil-works/pi-coding-agent" as string)) {
  let running = new Map<Command, AbortController>()
  let logs: string | undefined

  const save = () => pi.appendEntry(NAME, { running: [...running.keys()] })
  const show = (ctx: Context) => ctx.ui.setStatus(NAME, running.size > 0 ? `background: ${running.size}` : undefined)

  function stop() {
    const stopped = [...running.values()]
    // Before the abort: the end of a stopped command tells nothing.
    running = new Map()
    for (const command of stopped) {
      command.abort()
    }
  }

  function start(input: Input, id: string, sdk: Sdk, options: BashOptions, ctx: Context): Result {
    logs ??= mkdtempSync(join(tmpdir(), "branch-deck-background-"))
    const command: Command = { command: input.command, log: join(logs, `${id.replaceAll(/[^\w-]/g, "")}.log`) }
    const log = openSync(command.log, "w")
    const abort = new AbortController()
    const local = sdk.createLocalBashOperations({ shellPath: options.shellPath })
    let exitCode: number | null = null
    const operations: Operations = {
      async exec(text, cwd, { env }) {
        const ended = await local.exec(text, cwd, { env, signal: abort.signal, onData: data => void writeSync(log, data) })
        exitCode = ended.exitCode
        return ended
      },
    }
    const startedAt = Date.now()
    running.set(command, abort)
    save()
    show(ctx)
    // The tool of Pi adds the prefix and the environment of the session. It throws after a failed command.
    const run = sdk.createBashToolDefinition(ctx.cwd, { ...options, operations }).execute(id, { command: input.command }, abort.signal, undefined, ctx)
    void run
      .then(
        () => undefined,
        error => (exitCode === null ? String(error) : undefined),
      )
      .then(failure => {
        closeSync(log)
        if (!running.has(command)) {
          return
        }
        const how = failure ? `did not run to its end (${shortened(failure, LONGEST_LINE)})` : `ended with exit ${exitCode}`
        const content = `The background command ${named(command.command)} ${how} after ${duration(Date.now() - startedAt)}. Its output: ${command.log}\n\n${lastLines(command.log)}`
        pi.sendMessage({ customType: NAME, content, display: true }, { triggerTurn: true, deliverAs: "followUp" })
        // After the message: told twice is better than never.
        running.delete(command)
        save()
        show(ctx)
      })
    const text = `The command runs in the background, and its end wakes this session. Do not wait for it: do other work, or end your turn. Its output so far: ${command.log}`
    return { content: [{ type: "text", text }], details: undefined }
  }

  pi.on("session_start", async (_event, ctx) => {
    // A session without a person (`-p`, a subagent) is over at the end of its turn: nothing could wake it.
    if (!ctx.hasUI) {
      return
    }
    stop()
    const interrupted = ctx.sessionManager
      .getEntries()
      .filter(it => it.type === "custom" && it.customType === NAME)
      .pop()?.data?.running
    if (interrupted && interrupted.length > 0) {
      const lines = interrupted.map(it => `- ${named(it.command)}, its output until then: ${it.log}`)
      const content = `The session was closed while these background commands ran, so they were stopped. Start one again only if you still need it:\n${lines.join("\n")}`
      pi.sendMessage({ customType: NAME, content, display: true }, { triggerTurn: false })
      save()
    }
    show(ctx)
    // A `bash` of another extension (the sandbox of junie-pi) runs commands its own way: it stays.
    if (pi.getAllTools().find(it => it.name === "bash")?.sourceInfo.source !== "builtin") {
      return
    }
    const sdk = await load()
    const { shellCommandPrefix: commandPrefix, shellPath } = pi.getSettings()
    const options = { commandPrefix, shellPath }
    const bash = sdk.createBashToolDefinition(ctx.cwd, options)
    pi.registerTool({
      ...bash,
      parameters: { ...bash.parameters, properties: { ...bash.parameters.properties, background: BACKGROUND } },
      promptGuidelines: [...(bash.promptGuidelines ?? []), GUIDELINE],
      execute: async (id, input, signal, onUpdate, toolCtx) => {
        const { background, ...rest } = input
        return background ? start(input, id, sdk, options, toolCtx) : bash.execute(id, rest, signal, onUpdate, toolCtx)
      },
    })
  })
  pi.on("session_shutdown", stop)

  pi.registerCommand("background", {
    description: "The commands that run in the background and wake this session: status | off",
    handler: async (args, ctx) => {
      if (args.trim() === "off") {
        stop()
        save()
        show(ctx)
      }
      const lines = [...running.keys()].map(it => named(it.command))
      ctx.ui.notify(lines.length > 0 ? `in the background: ${lines.join(", ")}` : "nothing runs in the background", "info")
    },
  })
}
