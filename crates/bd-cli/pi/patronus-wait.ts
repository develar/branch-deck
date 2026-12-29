// The wait of a Pi session for a Patronus robot (openspec/specs/cli/robot-watch/spec.md). The tool `patronus_wait` returns once
// the robot was read, and the session wakes at what happens to it: a test the change broke while the robot still runs, a
// failure that passed on the retry, or the end. The sorting is in the command (`brd robot --wait`, or `patronus-watch`);
// this file holds its process, gives its message to the session and starts it again from what it told.
//
//   /patronus-wait [status | off]   the robots, the last reading, the failures kept silent and why; off leaves them
//
// The file stands alone: `brd install` writes it beside the extension of Branch Deck, and the IntelliJ monorepo has a copy
// in `.pi/extensions/`, which runs the `tools/patronus-watch.cmd` of its checkout. The second one that loads registers nothing.
import { spawn } from "node:child_process"
import { existsSync } from "node:fs"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"

const NAME = "patronus-wait"
const TOOL = "patronus_wait"
/** The call answers after this time even when Patronus did not: a slow answer is no error */
const FIRST_READ = 60_000
const ROBOT_ID = /[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}/i

/** The part of the API of Pi that the extension uses. Pi is no dependency of this repository */
type Result = { content: { type: "text"; text: string }[]; details?: undefined }
type Entry = { type: string; customType?: string; data?: { robots?: Robot[] } }
// accio:duplicates-off the file stands alone: the IntelliJ monorepo has a copy of it, without the one of brd-host
type Context = {
  hasUI: boolean
  sessionManager: { getEntries(): Entry[] }
  ui: { setStatus(key: string, text: string | undefined): void; notify(text: string, type: "info"): void }
}
export type Pi = {
  on(event: "session_start" | "session_shutdown", handler: (event: unknown, ctx: Context) => void): void
  getAllTools(): { name: string }[]
  appendEntry(customType: string, data: Entry["data"]): void
  sendMessage(message: { customType: string; content: string; display: boolean }, options: { triggerTurn: boolean; deliverAs: "steer" }): void
  registerCommand(name: string, command: { description: string; handler(args: string, ctx: Context): Promise<void> }): void
  registerTool(tool: {
    name: string
    label: string
    description: string
    promptGuidelines: string[]
    parameters: object
    execute(id: string, params: { target: string; note?: string | null }, signal: unknown, onUpdate: unknown, ctx: Context): Promise<Result>
  }): void
}
// accio:duplicates-on

/** A robot that the session waits for; `after` is the state of the last event, which the next wait goes on from */
type Robot = { id: string; note?: string; after?: string }
type Silent = { name: string; why: string }
type Reading = { at: number; robot: string; url: string; silent: Silent[] }
/** A line that the command prints on stderr with `--progress` */
type Progress = ({ progress: "read" } & Reading) | { progress: "note"; text: string } | { progress: "failed"; error: string } | { progress: "decided" }
type Output = {
  message?: string
  after?: string
  events?: { kind: string; status?: string }[]
  error?: { message: string }
}
type Wait = { robot: Robot; stop(): void; reading?: Reading; trouble?: string; notes: string[] }

/** A process of the command: `end` gets its stdout, or undefined when it could not start */
export type Run = (command: string[], onLine: (line: string) => void, end: (stdout: string | undefined) => void) => () => void

/** The command that waits for `robot`: the one of the checkout this file is in, else `brd` */
export function commandFor({ id, after }: Robot, checkout: string, platform: string): string[] {
  const from = [...(after ? ["--after", after] : []), "--progress"]
  const tool = join(checkout, "tools", "patronus-watch.cmd")
  if (!existsSync(tool)) {
    return ["brd", "robot", "--robot", id, "--wait", ...from]
  }
  return [...(platform === "win32" ? ["cmd.exe", "/d", "/c"] : ["bash"]), tool, id, ...from]
}

const runProcess: Run = ([program = "", ...args], onLine, end) => {
  const child = spawn(program, args, { stdio: ["ignore", "pipe", "pipe"], windowsHide: true })
  let stdout = ""
  let rest = ""
  child.stdout.setEncoding("utf8").on("data", (text: string) => (stdout += text))
  child.stderr.setEncoding("utf8").on("data", (text: string) => {
    const lines = (rest + text).split("\n")
    rest = lines.pop() ?? ""
    lines.forEach(onLine)
  })
  child.on("error", () => end(undefined))
  child.on("close", () => end(stdout))
  return () => child.kill()
}

function parsed<T>(text: string): T | undefined {
  try {
    return JSON.parse(text) as T
  } catch {
    return undefined
  }
}

const text = (said: string): Result => ({ content: [{ type: "text", text: said }], details: undefined })

export default function (pi: Pi, run: Run = runProcess, checkout: string = join(dirname(fileURLToPath(import.meta.url)), "..", "..")) {
  // In the order they began: a later one replaces an earlier one that was cancelled.
  let waits: Wait[] = []

  const save = () => pi.appendEntry(NAME, { robots: waits.map(it => it.robot) })
  const show = (ctx: Context) => ctx.ui.setStatus(NAME, waits.length > 0 ? `robots: ${waits.length}` : undefined)
  const tell = (content: string) => pi.sendMessage({ customType: NAME, content, display: true }, { triggerTurn: true, deliverAs: "steer" })

  /** Runs the command for `wait` once. `first` hears that the robot was read, or that the wait ended before with an error */
  function start(wait: Wait, ctx: Context, first?: (error?: string) => void) {
    let heard = first
    let last = ""
    const hear = (error?: string) => {
      heard?.(error)
      heard = undefined
    }
    wait.stop = run(
      commandFor(wait.robot, checkout, process.platform),
      line => {
        const progress = parsed<Progress>(line)
        if (progress?.progress === "read") {
          wait.reading = progress
          wait.trouble = undefined
          hear()
        } else if (progress?.progress === "failed") {
          wait.trouble = progress.error
        } else if (progress?.progress === "note") {
          wait.notes = [progress.text]
        } else if (!progress) {
          last = line.trim() || last
        }
      },
      stdout => {
        if (!waits.includes(wait)) {
          return
        }
        const output = stdout === undefined ? undefined : parsed<Output>(stdout)
        if (output?.message) {
          ended(wait, output, ctx)
          hear()
          return
        }
        const why = output?.error?.message ?? (stdout === undefined ? "the command cannot start" : last || "the command gave no answer")
        waits = waits.filter(it => it !== wait)
        if (heard) {
          hear(why)
        } else {
          tell(`The wait for the robot ${wait.robot.id} broke: ${why}. Nothing wakes you for it now: fix that, then call ${TOOL} again.`)
        }
        save()
        show(ctx)
      },
    )
  }

  function ended(wait: Wait, output: Output, ctx: Context) {
    const canceled = output.events?.some(it => it.kind === "ended" && it.status === "canceled")
    const replaced = canceled && waits.indexOf(wait) < waits.length - 1
    if (!replaced) {
      const lines = [output.message, wait.robot.note && `Your note: ${wait.robot.note}`, output.after && "This session goes on waiting for the robot."]
      tell(lines.filter(Boolean).join("\n"))
    }
    // After the message: told twice is better than never.
    if (output.after) {
      wait.robot = { ...wait.robot, after: output.after }
      start(wait, ctx)
    } else {
      waits = waits.filter(it => it !== wait)
    }
    save()
    show(ctx)
  }

  function stopAll() {
    const stopped = waits
    // Before the end of the processes, which then tell nothing.
    waits = []
    stopped.forEach(it => it.stop())
  }

  function add(robot: Robot): Wait {
    const wait: Wait = { robot, stop() {}, notes: [] }
    waits = [...waits, wait]
    return wait
  }

  function status(): string {
    const lines = waits.flatMap(({ robot, reading, trouble, notes }) => [
      `${reading?.robot ?? robot.id}: ${reading ? `read at ${new Date(reading.at * 1000).toLocaleTimeString()}, ${reading.url}` : "not read yet"}`,
      ...(trouble ? [`  asks again: ${trouble}`] : []),
      ...notes.map(it => `  ${it}`),
      ...(reading?.silent ?? []).map(it => `  silent: ${it.name}: ${it.why}`),
    ])
    return lines.length > 0 ? lines.join("\n") : "waits for no robot"
  }

  async function wait(target: string, note: string | null | undefined, ctx: Context): Promise<Result> {
    const id = ROBOT_ID.exec(target)?.[0].toLowerCase()
    if (!id) {
      throw new Error(`Not a Patronus robot: ${target}. Name it by its id or by the URL of its page`)
    }
    const known = waits.find(it => it.robot.id === id)
    if (known) {
      known.robot = { ...known.robot, note: note ?? known.robot.note }
      save()
      return text(`This session waits for the robot already. Do other work, or end your turn.`)
    }
    const added = add({ id, note: note ?? undefined })
    const error = await new Promise<string | undefined>(done => {
      const timer = setTimeout(() => done(undefined), FIRST_READ)
      start(added, ctx, said => {
        clearTimeout(timer)
        done(said)
      })
    })
    if (error !== undefined) {
      throw new Error(`Cannot wait for the robot ${id}: ${error}`)
    }
    save()
    show(ctx)
    const name = added.reading ? `"${added.reading.robot}"` : `${id}, which Patronus did not answer for yet`
    return text(
      [
        `This session waits for the robot ${name}. It wakes you at the first failure that is yours, while the robot runs, and at the end. Do not ask Patronus or TeamCity in a loop: do other work, or end your turn.`,
        ...added.notes,
      ].join("\n"),
    )
  }

  pi.on("session_start", (_event, ctx: Context) => {
    // A session without a person (`-p`, a subagent) is over at the end of its turn: nothing could wake it. The tool of
    // another copy of this file does the same.
    if (!ctx.hasUI || pi.getAllTools().some(it => it.name === TOOL)) {
      return
    }
    const saved = ctx.sessionManager
      .getEntries()
      .filter(it => it.type === "custom" && it.customType === NAME)
      .pop()?.data
    for (const robot of saved?.robots ?? []) {
      start(add(robot), ctx)
    }
    show(ctx)
    pi.registerTool({
      name: TOOL,
      label: "Patronus wait",
      description:
        "Waits in the background for a Patronus robot (Safe Push, Dry Run) and wakes this session: at the first test or build that your change broke while the robot still runs, not for a flaky one or one that others broke, when such a failure passed on the retry, and at the end. Returns once the robot was read.",
      promptGuidelines: [
        `After a Safe Push has started, call ${TOOL} once with its robot and end your turn. When it wakes you with a failure, start the fix at once, while the robot runs. When the fix is ready, propose to the user to cancel the robot and to start a new one.`,
      ],
      parameters: {
        type: "object",
        properties: {
          target: { type: "string", description: "The id of the robot, or the URL of its page" },
          note: { type: ["string", "null"], description: "What you want to remember when it wakes you, such as the branch" },
        },
        required: ["target"],
        additionalProperties: false,
      },
      execute: (_id, { target, note }, _signal, _onUpdate, toolCtx) => wait(target, note, toolCtx),
    })
    pi.registerCommand(NAME, {
      description: "The Patronus robots that wake this session: status | off",
      handler: async (args: string, commandCtx: Context) => {
        if (args.trim() === "off") {
          stopAll()
          save()
          show(commandCtx)
        }
        commandCtx.ui.notify(status(), "info")
      },
    })
  })
  pi.on("session_shutdown", stopAll)
}
