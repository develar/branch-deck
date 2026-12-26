// The Pi extension of Branch Deck (openspec/specs/cli/pi-extension/spec.md), which `brd install` writes into
// `extensions/branch-deck/`. It does two things that a text can only ask of an agent.
//
// The calls of a session go into the worktree that it leased. Pi has one directory for a session, so an agent starts each
// command with `cd <lease> && `, and one that forgets it changes the shared checkout. The extension writes the `cd` and the
// relative paths into the message of the agent as it ends, before Pi runs its calls: so the permissions of the user, the
// transcript and the agent see the call that runs. A change in `tool_call` would come after the check of junie-pi.
//
// The `bash` of Pi waits for its command, so an agent that waits for a robot, a build or
// a log sleeps and asks again. The extension gives `bash` the parameter `background`: the call returns at once, and the
// end of the command wakes the session.
//
//   /background [status | off]   the commands that run in the background; off stops them
//
// It is a parameter of `bash` and no tool of its own: junie-pi checks the command of a `bash` call against the
// permissions of the user, and lets a tool it does not know pass unread.
import { closeSync, existsSync, mkdtempSync, openSync, readSync, fstatSync, writeSync } from "node:fs"
import { homedir, tmpdir } from "node:os"
import { join, sep } from "node:path"
import { type Lease, forbidden, hidingPipe, leasedBy, movedInto, parseSlots, quoted, usableLeases } from "./lease.ts"

const NAME = "branch-deck"
const LAST_LINES = 20
const LAST_BYTES = 16_384
const LONGEST_LINE = 300
const LONGEST_COMMAND = 200
/** `brd lease status` reads local files: a longer one hangs */
const STATUS_TIMEOUT = 5000

/** The last word of brd-host in a log: a run that goes on on its host, although the command that started it has ended */
const STILL_RUNNING = /^brd-host: still_running: .*?`brd-host wait (\S+) (\S+)`(?![^]*^brd-host: )/m

/** The part of the API of Pi that the extension uses. Pi is no dependency of this repository */
type Content = { type: string; text?: string }
type Result = { content: Content[]; details?: unknown }
type Saved = { running?: Command[]; leases?: Lease[]; told?: string }
type Entry = { type: string; customType?: string; data?: Saved }
type Context = {
  cwd: string
  hasUI: boolean
  sessionManager: { getEntries(): Entry[]; getSessionId(): string }
  ui: { setStatus(key: string, text: string | undefined): void; notify(text: string, type: "info"): void }
}
/** A part of a message: text, or a call with its arguments */
type Part = { type: string; id?: string; name?: string; arguments?: Record<string, unknown> }
type Message = { role: string; content: string | Part[] }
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
  on(event: "session_shutdown", handler: (event: { reason: string }, ctx: Context) => void): void
  on(event: "message_end", handler: (event: { message: Message }, ctx: Context) => Promise<{ message: Message } | undefined>): void
  on(
    event: "tool_call",
    handler: (event: { toolCallId: string; toolName: string; input: Record<string, unknown> }, ctx: Context) => { block: true; reason: string } | undefined,
  ): void
  on(
    event: "tool_result",
    handler: (event: { toolCallId: string; toolName: string; input: Record<string, unknown>; content: Content[] }, ctx: Context) => Promise<{ content: Content[] } | undefined>,
  ): void
  exec(command: string, args: string[], options: { cwd: string; timeout: number }): Promise<{ stdout: string }>
  getSettings(): { shellCommandPrefix?: string; shellPath?: string }
  getAllTools(): { name: string; sourceInfo: { source: string } }[]
  appendEntry(customType: string, data: Saved): void
  sendMessage(message: { customType: string; content: string; display: boolean }, options: { triggerTurn: boolean; deliverAs?: "steer" }): void
  registerCommand(name: string, command: { description: string; handler(args: string, ctx: Context): Promise<void> }): void
  registerTool(tool: Tool): void
}

/** A command that runs in the background, and the file that its output goes to */
export type Command = { command: string; log: string }

/** The background commands of a session. `/reload` keeps the process and loads this file again, so they outlive one load */
type Jobs = {
  running: Map<Command, AbortController>
  /** Tells the session the end of a command; none between two loads */
  tell?: (command: Command, content: string) => void
  /** The ends that came between two loads */
  untold: [Command, string][]
}

/** The jobs that a reload hands to the next load, by the id of the session: only the process outlives a load */
const handedOver = ((globalThis as Record<symbol, unknown>)[Symbol.for("branch-deck.background-jobs")] ??= new Map()) as Map<string, Jobs>

const BACKGROUND = {
  type: "boolean",
  description:
    "true: start the command and return at once; its end wakes this session with the exit code and the last lines of its output. The timeout does not apply. The log keeps all of its output: no `| tail` or `| grep`, which hide its exit code. Use it to wait for something and for what takes minutes",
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
  let jobs: Jobs = { running: new Map(), untold: [] }
  let logs: string | undefined
  let leases: Lease[] = []
  let mayRebase = false
  /** The directory where the agent knows that its calls start: a `cd` it was not told of looks to it like its own mistake */
  let told: string | undefined
  /** The calls meant for the directory that the agent was told of, which is no more the one of the session */
  let strayed = new Set<string>()
  /** When each `brd lease get` of the agent started, by the id of its call */
  const gets = new Map<string, number>()

  const save = () => pi.appendEntry(NAME, { running: [...jobs.running.keys()], leases, told })
  /** Where the calls go: with two worktrees only the agent knows which one it means */
  const directory = () => (leases.length === 1 ? leases[0]?.path : undefined)
  const show = (ctx: Context) => ctx.ui.setStatus(NAME, jobs.running.size > 0 ? `background: ${jobs.running.size}` : undefined)

  function stop() {
    const stopped = [...jobs.running.values()]
    // Before the abort: the end of a stopped command tells nothing.
    jobs.running.clear()
    for (const command of stopped) {
      command.abort()
    }
  }

  /** Stops the commands whose `<log>.stop` the agent made: it has no process id, and a `pkill` ends its other commands too */
  function stopAsked(): string | undefined {
    const asked = [...jobs.running].filter(([{ log }]) => existsSync(`${log}.stop`))
    if (asked.length === 0) {
      return undefined
    }
    for (const [command, abort] of asked) {
      jobs.running.delete(command)
      abort.abort()
    }
    save()
    return `[${NAME}] Stopped, and its end will not wake you: ${asked.map(([{ command }]) => named(command)).join(", ")}.`
  }

  function start(input: Input, id: string, sdk: Sdk, options: BashOptions, ctx: Context): Result {
    logs ??= mkdtempSync(join(tmpdir(), "branch-deck-background-"))
    const command: Command = { command: input.command, log: join(logs, `${id.replaceAll(/[^\w-]/g, "")}.log`) }
    const log = openSync(command.log, "w")
    const pipe = hidingPipe(input.command)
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
    const owner = jobs
    owner.running.set(command, abort)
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
        if (!owner.running.has(command)) {
          return
        }
        const how = failure ? `did not run to its end (${shortened(failure, LONGEST_LINE)})` : `ended with exit ${exitCode}`
        const last = lastLines(command.log)
        const [, host, run] = STILL_RUNNING.exec(last) ?? []
        const notes = [
          pipe && !failure && ` That is the exit code of \`${pipe}\`, the last command of the pipe: read in the output how the command before it ended.`,
          run && ` The run ${run} still goes on on ${host}: this is not its end. Call \`brd_host_wake\` with this host and run, and its end wakes you.`,
        ].filter(Boolean)
        const content = `The background command ${named(command.command)} ${how} after ${duration(Date.now() - startedAt)}.${notes.join("")} Its output: ${command.log}\n\n${last}`
        // Not `pi` and `ctx` of this load: after a reload Pi refuses them.
        if (owner.tell) {
          owner.tell(command, content)
        } else {
          owner.untold.push([command, content])
        }
      })
    const hint = pipe
      ? ` Its exit code will be the one of \`${pipe}\`. Leave the pipe out next time: the log keeps all of the output, and the end shows its last ${LAST_LINES} lines.`
      : ""
    const text = `The command runs in the background, and its end wakes this session. Do not wait for it: do other work, or end your turn. Its output so far: ${command.log}\nTo stop only this command: \`touch ${quoted(`${command.log}.stop`)}\`.${hint}`
    return { content: [{ type: "text", text }], details: undefined }
  }

  /** Makes this load the one that tells the ends of the commands, first those that came before it */
  function takeOver(ctx: Context) {
    const tell = (command: Command, content: string) => {
      // Between the calls of the agent, not after its turn: a turn may go on for an hour.
      pi.sendMessage({ customType: NAME, content, display: true }, { triggerTurn: true, deliverAs: "steer" })
      // After the message: told twice is better than never.
      jobs.running.delete(command)
      save()
      show(ctx)
    }
    jobs.tell = tell
    for (const [command, content] of jobs.untold.splice(0)) {
      tell(command, content)
    }
  }

  /** The slots of the pool, or `undefined` when brd did not answer */
  async function pool(ctx: Context) {
    const args = ["lease", "status"]
    try {
      // An app that starts Pi may give it a `PATH` without the directory that `brd install` writes to.
      const { stdout } = await (process.platform === "win32"
        ? pi.exec("brd", args, { cwd: ctx.cwd, timeout: STATUS_TIMEOUT })
        : pi.exec("sh", ["-c", 'PATH="$PATH:$HOME/.local/bin" exec brd "$@"', "sh", ...args], { cwd: ctx.cwd, timeout: STATUS_TIMEOUT }))
      return parseSlots(stdout)
    } catch {
      return undefined
    }
  }

  /** Whether the repository lets agents rebase in a lease: one whose work leaves as a series has no commits of a lease to land */
  async function readMayRebase(ctx: Context): Promise<boolean> {
    try {
      const { stdout } = await pi.exec("git", ["config", "--type=bool", "--get", "branchdeck.agentRebase"], { cwd: ctx.cwd, timeout: STATUS_TIMEOUT })
      return stdout.trim() === "true"
    } catch {
      return false
    }
  }

  /** Drops the leases that are given back or taken over. Without an answer of brd they stay: a command that was meant for
   * the worktree must not run in the shared checkout */
  async function refresh(ctx: Context) {
    const slots = leases.length > 0 ? await pool(ctx) : undefined
    const found = slots && usableLeases(slots, process.pid)
    const kept = found && leases.filter(it => found.some(({ id }) => id === it.id))
    leases = kept ?? leases
  }

  /** What the agent must know when the directory of its calls is another one than it was told; it is told now */
  function news(ctx: Context): string | undefined {
    const path = directory()
    if (path === told) {
      return undefined
    }
    told = path
    save()
    if (path) {
      return `[${NAME}] From now on each \`bash\` command starts in ${path}, and a relative path of read, edit and write is a file there, and the accio tools search there: the \`cd\`, the path and the \`cwd\` are added to your calls, so you will see them there. You need not write them. Any other place needs its full path: \`cd ${ctx.cwd} && ...\` for the shared checkout.`
    }
    const why = leases.length > 1 ? "You have more than one worktree now" : "The worktree is not yours any more"
    return `[${NAME}] ${why}: \`bash\` commands, relative paths and the accio tools start in ${ctx.cwd} again. Write \`cd <path> && ...\`, full paths and a \`cwd\` to work elsewhere.`
  }

  pi.on("message_end", async ({ message }, ctx) => {
    const { role, content } = message
    const place = told
    if (role !== "assistant" || typeof content === "string" || !place) {
      return undefined
    }
    const moved = new Map(content.flatMap(it => (it.type === "toolCall" ? [[it, movedInto(place, it.name ?? "", it.arguments ?? {})] as const] : [])))
    if (moved.size === 0) {
      return undefined
    }
    await refresh(ctx)
    if (directory() !== place) {
      strayed = new Set([...moved].flatMap(([{ id }, there]) => (there && id ? [id] : [])))
      return undefined
    }
    return { message: { ...message, content: content.map(it => ({ ...it, ...(moved.get(it) && { arguments: moved.get(it) }) })) } }
  })

  pi.on("tool_call", ({ toolCallId, toolName, input }, ctx) => {
    if (strayed.delete(toolCallId)) {
      return { block: true, reason: `This call did not run, as it was meant for ${told ?? "the worktree you gave back"}. ${news(ctx) ?? ""}`.trim() }
    }
    if (toolName !== "bash" || typeof input.command !== "string") {
      return undefined
    }
    // A worktree of the pool that this session did not lease itself counts too: a session may start in it.
    const isLeased = (place: string) => leases.some(({ path }) => place === path || place.startsWith(path + sep)) || /[\\/]\.branch-deck[\\/]pool[\\/]/.test(place)
    const reason = forbidden(input.command, ctx.cwd, homedir(), isLeased, mayRebase)
    if (reason) {
      return { block: true, reason: `${reason} Nothing of this command ran.` }
    }
    if (/\blease\s+get\b/.test(input.command)) {
      gets.set(toolCallId, Date.now())
    }
    return undefined
  })

  pi.on("tool_result", async ({ toolCallId, toolName, input, content }, ctx) => {
    if (toolName !== "bash" || typeof input.command !== "string") {
      return undefined
    }
    if (/\blease\b/.test(input.command)) {
      await refresh(ctx)
    }
    const startedAt = gets.get(toolCallId)
    gets.delete(toolCallId)
    if (startedAt !== undefined) {
      const output = content.map(it => it.text ?? "").join("\n")
      // The pool also has the leases of the subagents, which run in this process.
      const got = leasedBy((await pool(ctx)) ?? [], process.pid, input.command, output, startedAt)
      leases = [...leases, ...got.filter(it => !leases.some(({ id }) => id === it.id))]
    }
    const stopped = stopAsked()
    if (stopped) {
      show(ctx)
    }
    const text = [stopped, news(ctx)].filter(Boolean).join("\n")
    return text ? { content: [...content, { type: "text", text }] } : undefined
  })

  pi.on("session_start", async (_event, ctx) => {
    const saved = ctx.sessionManager
      .getEntries()
      .filter(it => it.type === "custom" && it.customType === NAME)
      .pop()?.data
    leases = saved?.leases ?? []
    told = saved?.told
    mayRebase = await readMayRebase(ctx)
    await refresh(ctx)
    const place = news(ctx)
    if (place) {
      pi.sendMessage({ customType: NAME, content: place, display: true }, { triggerTurn: false })
    }
    // A session without a person (`-p`, a subagent) is over at the end of its turn: nothing could wake it.
    if (!ctx.hasUI) {
      return
    }
    const id = ctx.sessionManager.getSessionId()
    const kept = handedOver.get(id)
    handedOver.delete(id)
    stop()
    jobs = kept ?? jobs
    takeOver(ctx)
    const interrupted = kept ? [] : saved?.running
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
  pi.on("session_shutdown", ({ reason }, ctx) => {
    if (reason !== "reload") {
      stop()
    } else if (jobs.running.size > 0) {
      jobs.tell = undefined
      handedOver.set(ctx.sessionManager.getSessionId(), jobs)
    }
  })

  pi.registerCommand("background", {
    description: "The commands that run in the background and wake this session: status | off",
    handler: async (args, ctx) => {
      if (args.trim() === "off") {
        stop()
        save()
        show(ctx)
      }
      const lines = [...jobs.running.keys()].map(it => named(it.command))
      ctx.ui.notify(lines.length > 0 ? `in the background: ${lines.join(", ")}` : "nothing runs in the background", "info")
    },
  })
}
