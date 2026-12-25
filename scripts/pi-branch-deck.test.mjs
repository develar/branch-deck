import assert from "node:assert/strict"
import { existsSync, readFileSync } from "node:fs"
import test from "node:test"
import extension, { lastLines } from "../crates/bd-cli/pi/index.ts"

const settled = () => new Promise(done => setTimeout(done, 5))

/** The part of the SDK of Pi that the extension uses: a command runs until `end` answers it */
function sdk(runs) {
  const createLocalBashOperations = () => ({
    exec: (command, cwd, { onData, signal }) =>
      new Promise((resolve, reject) => {
        signal.addEventListener("abort", () => reject(new Error("aborted")))
        runs.push({ command, cwd, onData: text => onData(Buffer.from(text)), end: exitCode => resolve({ exitCode }), fail: text => reject(new Error(text)) })
      }),
  })
  const createBashToolDefinition = (cwd, { commandPrefix, operations }) => ({
    name: "bash",
    description: "Execute a bash command",
    parameters: { type: "object", properties: { command: {}, timeout: {} }, required: ["command"] },
    promptGuidelines: ["of Pi"],
    async execute(_id, input) {
      if (!operations) {
        return { content: [{ type: "text", text: `waited for ${JSON.stringify(input)}` }] }
      }
      const { exitCode } = await operations.exec(commandPrefix ? `${commandPrefix}\n${input.command}` : input.command, cwd, {})
      if (exitCode !== 0) {
        throw new Error(`Command exited with code ${exitCode}`)
      }
      return { content: [] }
    },
  })
  return { createBashToolDefinition, createLocalBashOperations }
}

async function session({ hasUI = true, entries = [], source = "builtin", settings = {} } = {}) {
  const on = {}
  const commands = {}
  const messages = []
  const runs = []
  const said = []
  let bash
  const pi = {
    on: (name, handler) => (on[name] = handler),
    getSettings: () => settings,
    getAllTools: () => [{ name: "bash", sourceInfo: { source } }],
    appendEntry: (customType, data) => entries.push({ type: "custom", customType, data }),
    sendMessage: (message, options) => messages.push({ ...message, options }),
    registerTool: tool => (bash = tool),
    registerCommand: (name, command) => (commands[name] = command),
  }
  const ctx = { cwd: "/repo", hasUI, sessionManager: { getEntries: () => entries }, ui: { setStatus() {}, notify: text => said.push(text) } }
  extension(pi, async () => sdk(runs))
  await on.session_start({}, ctx)
  const run = (input, id = "toolu_1") => bash.execute(id, input, undefined, undefined, ctx)
  return { on, commands, messages, runs, said, entries, ctx, bash, run }
}

test("a command in the background answers at once, and its end wakes the session once", async () => {
  const it = await session({ settings: { shellCommandPrefix: "source ~/.rc" } })
  const answer = await it.run({ command: "make test", background: true })
  assert.match(answer.content[0].text, /runs in the background.*do other work, or end your turn/)
  assert.deepEqual([it.runs[0].command, it.runs[0].cwd], ["source ~/.rc\nmake test", "/repo"])
  it.runs[0].onData("one\ntwo\n")
  await settled()
  assert.equal(it.messages.length, 0)

  it.runs[0].end(3)
  await settled()
  assert.equal(it.messages.length, 1)
  const [{ content, options }] = it.messages
  assert.match(content, /^The background command `make test` ended with exit 3 after 0 s\. Its output: \S+toolu_1\.log\n\none\ntwo$/)
  assert.deepEqual(options, { triggerTurn: true, deliverAs: "followUp" })
  assert.equal(readFileSync(/Its output: (\S+)/.exec(content)[1], "utf8"), "one\ntwo\n")
  assert.deepEqual(it.entries.at(-1).data, { running: [] })
})

test("a command without background runs as the bash of Pi runs it", async () => {
  const it = await session()
  assert.deepEqual(Object.keys(it.bash.parameters.properties), ["command", "timeout", "background"])
  assert.deepEqual(it.bash.parameters.required, ["command"])
  assert.equal(it.bash.promptGuidelines.length, 2)
  for (const background of [undefined, null, false]) {
    const answer = await it.run({ command: "ls", timeout: 5, background })
    assert.equal(answer.content[0].text, 'waited for {"command":"ls","timeout":5}')
  }
  assert.equal(it.runs.length, 0)
})

test("a command that cannot run says why", async () => {
  const it = await session()
  await it.run({ command: "ls", background: true })
  it.runs[0].fail("no shell")
  await settled()
  assert.match(it.messages[0].content, /did not run to its end \(Error: no shell\)/)
})

test("a session opened again names the commands it stopped and starts none", async () => {
  const first = await session()
  await first.run({ command: "make\n  test", background: true })
  first.on.session_shutdown()
  await settled()
  assert.equal(first.messages.length, 0, "a command that the session stopped tells nothing")

  const second = await session({ entries: first.entries })
  assert.equal(second.runs.length, 0)
  assert.equal(second.messages.length, 1)
  assert.match(second.messages[0].content, /they were stopped[^]*- `make ; test`, its output until then: \S+\.log$/)
  assert.deepEqual(second.messages[0].options, { triggerTurn: false })
  assert.equal((await session({ entries: first.entries })).messages.length, 0, "told once")
})

test("/background lists the commands, and off stops them", async () => {
  const it = await session()
  await it.run({ command: "make", background: true })
  await it.commands.background.handler("", it.ctx)
  await it.commands.background.handler("off", it.ctx)
  await settled()
  assert.deepEqual(it.said, ["in the background: `make`", "nothing runs in the background"])
  assert.equal(it.messages.length, 0)
})

test("a session without a person and a bash of another extension stay as they are", async () => {
  assert.equal((await session({ hasUI: false })).bash, undefined)
  assert.equal((await session({ source: "sandbox" })).bash, undefined)
})

test("the last lines of a large log are read from its end", async () => {
  const it = await session()
  const answer = await it.run({ command: "make", background: true })
  const log = /Its output so far: (\S+)/.exec(answer.content[0].text)[1]
  assert.ok(existsSync(log))
  it.runs[0].onData(`${"x".repeat(400)}\n`.repeat(100))
  it.runs[0].onData(Array.from({ length: 30 }, (_, n) => `line ${n}`).join("\n"))
  const lines = lastLines(log).split("\n")
  assert.deepEqual([lines.length, lines[0], lines.at(-1)], [20, "line 10", "line 29"])
  it.on.session_shutdown()
})
