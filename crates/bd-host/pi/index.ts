// The Pi extension of brd-host (openspec/specs/cli/host/spec.md, "The Pi extension wakes the session"), which `brd-host skill install`
// writes as `extensions/brd-host-wake/index.ts`: the bash tool of Pi has no command in the background, so the extension
// holds the `brd-host wait` of a run that goes on, and gives its end to the session as a message that wakes it.
//
//   /host-wake [status | off]   off leaves every wait of the session; the runs go on
const NAME = "brd-host-wake"
const MAX = "4h"
const FIRST_PAUSE = 10_000
const LONGEST_PAUSE = 600_000
const ASKED_WITHIN = 15_000
const KEPT_ENDS = 50
const LONGEST_LINE = 300

/** The refusals after which the run may go on: the wait asks again. Any other one is an end that the agent must see */
const GOES_ON = new Set(["still_running", "interrupted", "unreachable", "link", "timed_out", "ssh_failed"])

/** The code of the refusal, then the command it names: the first call of a run and a bounded `wait` both end with it */
const STILL_RUNNING = /^brd-host: still_running: .*?`brd-host wait (\S+) (\S+)`/gm

/** The part of the API of Pi that the extension uses. Pi is no dependency of this repository */
type Content = { type: string; text?: string }
type Entry = { type: string; customType?: string; data?: { runs?: Run[]; ended?: string[] } }
type Context = {
  hasUI: boolean
  sessionManager: { getEntries(): Entry[] }
  ui: { setStatus(key: string, text: string | undefined): void; notify(text: string, type: "info"): void }
}
type Result = { content: Content[]; details?: undefined }
type Pi = {
  on(event: "session_start" | "session_shutdown", handler: (event: unknown, ctx: Context) => void): void
  on(event: "tool_result", handler: (event: { toolName: string; content: Content[] }, ctx: Context) => Promise<Result | undefined>): void
  exec(command: string, args: string[], options: { signal?: AbortSignal; timeout?: number }): Promise<{ stdout: string; stderr: string }>
  appendEntry(customType: string, data: Entry["data"]): void
  sendMessage(message: { customType: string; content: string; display: boolean }, options: { triggerTurn: boolean; deliverAs: "steer" }): void
  registerCommand(name: string, command: { description: string; handler(args: string, ctx: Context): Promise<void> }): void
  registerTool(tool: {
    name: string
    label: string
    description: string
    parameters: object
    execute(id: string, params: Run, signal: unknown, onUpdate: unknown, ctx: Context): Promise<Result>
  }): void
}

export type Run = { host: string; run: string }
type Report = { exit: number; command_exit: number | null; refusal: { code: string; message: string } | null }

/** The runs that the output of a command leaves behind */
export function leftRunning(output: string): Run[] {
  return [...output.matchAll(STILL_RUNNING)].map(([, host, run]) => ({ host, run }))
}

/** The `RunReport` of `--report-fd`, one line of JSON */
export function parseReport(stdout: string): Report | undefined {
  try {
    const report = JSON.parse(stdout.trim())
    return typeof report?.exit === "number" ? report : undefined
  } catch {
    return undefined
  }
}

function endText({ host, run }: Run, report: Report | undefined, said: string): string {
  const how = !report ? "The wait gave no report, so its end is unknown" : report.refusal ? `It ended with the refusal ${report.refusal.code}` : `It ended with exit ${report.exit}`
  const lines = said.trimEnd().split("\n")
  return [`The run ${run} on ${host}: ${how}.`, "", ...lines.map(line => (line.length > LONGEST_LINE ? `${line.slice(0, LONGEST_LINE)}…` : line))].join("\n")
}

export default function (pi: Pi) {
  let runs: Run[] = []
  let ended: string[] = []
  let waits = new Map<string, AbortController>()
  let troubles = new Map<string, string>()

  const save = () => pi.appendEntry(NAME, { runs, ended })
  const show = (ctx: Context) => ctx.ui.setStatus(NAME, runs.length > 0 ? `brd-host: ${runs.map(it => it.run).join(", ")}` : undefined)
  const sleep = (ms: number, signal: AbortSignal) =>
    new Promise<void>(done => {
      const timer = setTimeout(done, ms)
      signal.addEventListener("abort", () => (clearTimeout(timer), done()), { once: true })
    })

  async function hold(run: Run, signal: AbortSignal, ctx: Context) {
    let pause = FIRST_PAUSE
    for (;;) {
      // The report comes on the stdout, what the wait says for a person on the stderr. It finds the checkout of the run itself.
      const script = 'exec brd-host wait "$@" --report-fd 3 3>&1 >&2'
      let report: Report | undefined
      let said: string
      try {
        const result = await pi.exec("sh", ["-c", script, "sh", run.host, run.run, "--max", MAX], { signal })
        report = parseReport(result.stdout)
        said = result.stderr
      } catch (error) {
        said = String(error)
      }
      if (signal.aborted) {
        return
      }
      const code = report?.refusal?.code
      if (!code || !GOES_ON.has(code)) {
        // Between the calls of the agent, not after its turn: a turn may go on for an hour.
        pi.sendMessage({ customType: NAME, content: endText(run, report, said), display: true }, { triggerTurn: true, deliverAs: "steer" })
        // After the message: told twice is better than never.
        waits.delete(run.run)
        troubles.delete(run.run)
        runs = runs.filter(it => it.run !== run.run)
        ended = [...ended, run.run].slice(-KEPT_ENDS)
        save()
        show(ctx)
        return
      }
      if (code === "still_running") {
        pause = FIRST_PAUSE
        troubles.delete(run.run)
      } else {
        troubles.set(run.run, code)
      }
      // Also after `still_running`: another process of the checkout may hold the wait, and its refusal comes at once.
      await sleep(pause, signal)
      if (signal.aborted) {
        return
      }
      if (code !== "still_running") {
        pause = Math.min(pause * 2, LONGEST_PAUSE)
      }
    }
  }

  function start(run: Run, ctx: Context) {
    const wait = new AbortController()
    waits.set(run.run, wait)
    void hold(run, wait.signal, ctx)
  }

  /** Whether the session waits for the run from now on. One whose end it already told stays told */
  function watch(run: Run, ctx: Context): boolean {
    if (ended.includes(run.run)) {
      return false
    }
    if (!waits.has(run.run)) {
      runs = [...runs, run]
      save()
      start(run, ctx)
      show(ctx)
    }
    return true
  }

  /** Whether the host that this machine knows by the alias has no such run: the command ran `brd-host` on another machine,
   * whose alias is another host. A host that does not say so has it */
  async function isElsewhere({ host, run }: Run): Promise<boolean> {
    try {
      const { stdout, stderr } = await pi.exec("brd-host", ["runs", host, "--json"], { timeout: ASKED_WITHIN })
      return /^brd-host: no_host:/m.test(stderr) || !JSON.parse(stdout).runs.some((it: { run: string }) => it.run === run)
    } catch {
      return false
    }
  }

  function stop() {
    for (const wait of waits.values()) {
      wait.abort()
    }
    waits = new Map()
    troubles = new Map()
  }

  pi.on("session_start", (_event, ctx: Context) => {
    // A session without a person (`-p`, a subagent) is over at the end of its turn: nothing could wake it.
    if (!ctx.hasUI) {
      return
    }
    stop()
    const entries = ctx.sessionManager.getEntries()
    const saved = entries.filter(it => it.type === "custom" && it.customType === NAME).pop()?.data
    runs = saved?.runs ?? []
    ended = saved?.ended ?? []
    for (const run of runs) {
      start(run, ctx)
    }
    show(ctx)
    pi.registerTool({
      name: "brd_host_wake",
      label: "brd-host wake",
      description:
        "Waits in the background for a run of brd-host that goes on (exit 124, still_running) and wakes this session with its exit, the path of its log and its last lines. Returns at once. Needed only when the output of the bash call did not show the still_running line; otherwise the wait has begun by itself.",
      parameters: {
        type: "object",
        properties: {
          host: { type: "string", description: "The alias of the host, such as `studio`" },
          run: { type: "string", description: "The id of the run, such as `1798204437850-21778`" },
        },
        required: ["host", "run"],
        additionalProperties: false,
      },
      async execute(_id: string, run: Run, _signal: unknown, _onUpdate: unknown, toolCtx: Context) {
        ended = ended.filter(it => it !== run.run)
        watch({ host: run.host, run: run.run }, toolCtx)
        return { content: [{ type: "text", text: note([run]) }], details: undefined }
      },
    })
  })
  pi.on("session_shutdown", stop)

  pi.on("tool_result", async (event, ctx: Context) => {
    if (!ctx.hasUI || event.toolName !== "bash") {
      return undefined
    }
    const text = event.content.map(it => (it.type === "text" ? it.text : "")).join("\n")
    const waited: Run[] = []
    const elsewhere: Run[] = []
    for (const run of leftRunning(text).filter(it => !ended.includes(it.run))) {
      if (!waits.has(run.run) && (await isElsewhere(run))) {
        elsewhere.push(run)
      } else if (watch(run, ctx)) {
        waited.push(run)
      }
    }
    const notes = [waited.length > 0 && note(waited), elsewhere.length > 0 && elsewhereNote(elsewhere)].filter(it => it !== false)
    return notes.length > 0 ? { content: [...event.content, ...notes.map(it => ({ type: "text" as const, text: it }))] } : undefined
  })

  pi.registerCommand("host-wake", {
    description: "The runs of brd-host whose end wakes this session: status | off",
    handler: async (args: string, ctx: Context) => {
      if (args.trim() === "off") {
        stop()
        runs = []
        save()
        show(ctx)
      }
      const lines = runs.map(it => `${it.run} on ${it.host}${troubles.has(it.run) ? ` (${troubles.get(it.run)}, asks again)` : ""}`)
      ctx.ui.notify(lines.length > 0 ? `waits for ${lines.join(", ")}` : "waits for no run", "info")
    },
  })
}

function note(runs: Run[]): string {
  return `[${NAME}] This session waits in the background for the run ${runs.map(it => `${it.run} on ${it.host}`).join(", ")}, and its end wakes the session. Do not call \`brd-host wait\` for it: do other work, or end the turn.`
}

function elsewhereNote(runs: Run[]): string {
  const names = runs.map(it => `${it.run} on ${it.host}`).join(", ")
  return `[${NAME}] No wait for the run ${names}: the host of that name here has no such run, so the command ran brd-host on another machine. Its end wakes nobody: run \`brd-host wait\` there, as a command in the background.`
}
