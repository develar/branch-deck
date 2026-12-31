import assert from "node:assert/strict"
import test from "node:test"
import extension, { leftRunning, parseReport } from "../crates/bd-host/pi/index.ts"

const LINE =
  "brd-host: still_running: the run 17-2 goes on on studio after a wait of 1m00s, and it runs; nothing was cancelled: `brd-host wait studio 17-2` waits again, best once with `--max 4h`"

const settled = () => new Promise(done => setImmediate(done))

/** A session of Pi: its waits stay open until `end` answers them, and `known` is what `brd-host runs` says */
function session({ hasUI = true, entries = [], known = { stdout: '{"runs":[{"run":"17-2"}]}', stderr: "" } } = {}) {
  const on = {}
  const tools = {}
  const commands = {}
  const messages = []
  const waits = []
  const pi = {
    on: (name, handler) => (on[name] = handler),
    appendEntry: (customType, data) => entries.push({ type: "custom", customType, data }),
    sendMessage: (message, options) => messages.push({ ...message, options }),
    registerTool: tool => (tools[tool.name] = tool),
    registerCommand: (name, command) => (commands[name] = command),
    exec: async (command, args, { signal }) => (args[0] === "runs" ? known : new Promise(end => waits.push({ args: [command, ...args], signal, end }))),
  }
  const said = []
  const ctx = { hasUI, sessionManager: { getEntries: () => entries }, ui: { setStatus() {}, notify: text => said.push(text) } }
  extension(pi)
  on.session_start({}, ctx)
  const bash = (text, toolName = "bash") => on.tool_result({ toolName, content: [{ type: "text", text }] }, ctx)
  return { on, tools, commands, messages, waits, entries, said, ctx, bash }
}

const answer = (report, stderr = "") => ({ stdout: `${JSON.stringify(report)}\n`, stderr, code: report.exit })
const refusal = code => ({ exit: 124, command_exit: null, refusal: { code, message: "" } })

test("the end of a run that goes on wakes the session once", async () => {
  const it = session()
  const patch = await it.bash(`output\n${LINE}`)
  assert.match(patch.content.at(-1).text, /17-2 on studio.*end the turn/)
  assert.equal((await it.bash(LINE)).content.length, 2)
  assert.equal(it.waits.length, 1, "a run has one wait")
  assert.deepEqual(it.waits[0].args.slice(-4), ["studio", "17-2", "--max", "4h"])

  it.waits[0].end(answer({ exit: 1, command_exit: 1, refusal: null }, "brd-host: the output of the run: /log\nred\n"))
  await settled()
  assert.equal(it.messages.length, 1)
  assert.match(it.messages[0].content, /^The run 17-2 on studio: It ended with exit 1\.\n\nbrd-host: the output of the run: \/log\nred$/)
  assert.deepEqual(it.messages[0].options, { triggerTurn: true, deliverAs: "steer" }, "between the calls of a turn that goes on")

  assert.equal(await it.bash(LINE), undefined, "the quoted line of an ended run starts nothing")
  assert.equal(it.waits.length, 1)
})

test("a wait whose run goes on asks again, and another refusal is an end", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] })
  const it = session()
  await it.bash(LINE)
  for (const [n, code] of ["still_running", "unreachable"].entries()) {
    it.waits[n].end(answer(refusal(code)))
    await settled()
    assert.equal(it.messages.length, 0)
    t.mock.timers.tick(10_000)
    await settled()
    assert.equal(it.waits.length, n + 2, code)
  }
  it.waits[2].end(answer(refusal("unknown_run")))
  await settled()
  assert.match(it.messages[0].content, /refusal unknown_run/)
})

test("a wait without a report says so instead of asking for ever", async () => {
  const it = session()
  await it.bash(LINE)
  it.waits[0].end({ stdout: "", stderr: "sh: brd-host: command not found", code: 127 })
  await settled()
  assert.match(it.messages[0].content, /no report[^]*not found/)
})

test("a session opened again goes on waiting", async () => {
  const first = session()
  await first.bash(LINE)
  first.on.session_shutdown()
  assert.ok(first.waits[0].signal.aborted)
  first.waits[0].end({ stdout: "", stderr: "", code: 143 })
  await settled()
  assert.equal(first.messages.length, 0, "a wait that the session left tells nothing")

  const second = session({ entries: first.entries })
  assert.equal(second.waits.length, 1)
  second.waits[0].end(answer({ exit: 0, command_exit: 0, refusal: null }))
  await settled()
  assert.equal(second.messages.length, 1)
  assert.equal(session({ entries: first.entries }).waits.length, 0)
})

test("a session without a person changes nothing", async () => {
  const it = session({ hasUI: false })
  assert.equal(await it.bash(LINE), undefined)
  assert.deepEqual([it.waits.length, Object.keys(it.tools).length], [0, 0])
})

test("a run of a brd-host of another machine is not waited for here", async () => {
  for (const known of [
    { stdout: '{"runs":[{"run":"3-1"}]}', stderr: "" },
    { stdout: "", stderr: "brd-host: no_host: no host file for studio" },
  ]) {
    const it = session({ known })
    assert.match((await it.bash(LINE)).content.at(-1).text, /No wait for the run 17-2 on studio: .*another machine/)
    assert.deepEqual([it.waits.length, it.entries.length], [0, 0])
  }
  const it = session({ known: { stdout: "", stderr: "brd-host: unreachable: studio" } })
  await it.bash(LINE)
  assert.equal(it.waits.length, 1, "a host that does not answer may have the run")
})

test("the tool waits for a run whose line the call hid, and off leaves every wait", async () => {
  const it = session()
  assert.equal(await it.bash(LINE, "read"), undefined, "only a command starts a run")
  await it.tools.brd_host_wake.execute("1", { host: "app30", run: "18-3" }, undefined, undefined, it.ctx)
  assert.equal(it.waits.length, 1)
  await it.commands["host-wake"].handler("", it.ctx)
  await it.commands["host-wake"].handler("off", it.ctx)
  assert.ok(it.waits[0].signal.aborted)
  assert.deepEqual(it.said, ["waits for 18-3 on app30", "waits for no run"])
})

test("the line and the report are read by their contract", () => {
  assert.deepEqual(leftRunning("brd-host: unreachable: `brd-host wait studio 1-2`\nsee still_running"), [])
  assert.deepEqual(leftRunning("brd-host: still_running: another brd-host process of this checkout finishes the run 1-2 of app30: `brd-host wait app30 1-2` waits again"), [
    { host: "app30", run: "1-2" },
  ])
  assert.equal(parseReport("not json"), undefined)
  assert.equal(parseReport("null"), undefined)
})
