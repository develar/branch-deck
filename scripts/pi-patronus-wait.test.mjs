import assert from "node:assert/strict"
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import test from "node:test"
import extension, { commandFor } from "../crates/bd-cli/pi/patronus-wait.ts"

const ID = "5b618e83-4554-4683-9333-91e5594da5e9"
const NEWER = "a7c275f6-53f0-40a1-a0c1-98c9c87c2c99"
const READ = { progress: "read", at: 1_000_000_000, robot: "Add login", url: "https://patronus/robot/1", silent: [{ name: "FooTest", why: "fails in master (2)" }] }
const FAILED = { events: [{ kind: "test_failed" }], message: "Failed test: BarTest", after: "/state/2.json", next: "brd …" }

const settled = () => new Promise(done => setImmediate(done))

/** A session of Pi: `runs` are the processes of the command, which the test answers */
function session({ hasUI = true, entries = [], tools = [] } = {}) {
  const on = {}
  const commands = {}
  const messages = []
  const said = []
  const runs = []
  const pi = {
    on: (name, handler) => (on[name] = handler),
    getAllTools: () => tools,
    appendEntry: (customType, data) => entries.push({ type: "custom", customType, data }),
    sendMessage: (message, options) => messages.push({ ...message, options }),
    registerTool: tool => tools.push(tool),
    registerCommand: (name, command) => (commands[name] = command),
  }
  const ctx = { hasUI, sessionManager: { getEntries: () => entries }, ui: { setStatus() {}, notify: text => said.push(text) } }
  const run = (command, onLine, end) => {
    const process = {
      command,
      stopped: false,
      says: line => onLine(typeof line === "string" ? line : JSON.stringify(line)),
      ends: output => end(output && JSON.stringify(output)),
    }
    runs.push(process)
    return () => (process.stopped = true)
  }
  extension(pi, run, "/no-checkout")
  on.session_start({}, ctx)
  const wait = (target, note) => tools.find(it => it.name === "patronus_wait").execute("1", { target, note }, undefined, undefined, ctx)
  /** Waits for a robot that the first reading found */
  const waitFor = async (target, note) => {
    const call = wait(target, note)
    runs.at(-1).says(READ)
    return (await call).content[0].text
  }
  return { on, commands, messages, said, runs, entries, tools, ctx, wait, waitFor }
}

test("a failure wakes the session, and the wait goes on from what it told", async () => {
  const it = session()
  const answer = await it.waitFor(`https://patronus.labs.jb.gg/robot/${ID}`, "branch auth")
  assert.match(answer, /^This session waits for the robot "Add login"\..*end your turn\.$/)
  assert.deepEqual(it.runs[0].command, ["brd", "robot", "--robot", ID, "--wait", "--progress"])

  it.runs[0].ends(FAILED)
  assert.equal(it.messages.length, 1)
  assert.equal(it.messages[0].content, "Failed test: BarTest\nYour note: branch auth\nThis session goes on waiting for the robot.")
  assert.deepEqual(it.messages[0].options, { triggerTurn: true, deliverAs: "steer" }, "between the calls of a turn that goes on")
  assert.deepEqual(it.runs[1].command, ["brd", "robot", "--robot", ID, "--wait", "--after", "/state/2.json", "--progress"])

  it.runs[1].ends({ events: [{ kind: "ended", status: "success" }], message: "The robot succeeded" })
  assert.equal(it.messages[1].content, "The robot succeeded\nYour note: branch auth")
  assert.equal(it.runs.length, 2, "nothing is left to wait for")
})

test("a robot that cannot be read is an error of the call", async () => {
  const it = session()
  await assert.rejects(it.wait("feature"), /Not a Patronus robot: feature/)
  const call = it.wait(ID)
  it.runs[0].ends({ error: { code: "not_logged_in", message: "The Space token for Patronus expired: run ./safePush.cmd once to log in" } })
  await assert.rejects(call, /expired: run \.\/safePush\.cmd/)
  const missing = it.wait(ID)
  it.runs[1].ends(undefined)
  await assert.rejects(missing, /the command cannot start/)
  assert.deepEqual([it.messages.length, it.entries.at(-1).data.robots.length], [0, 0])
})

test("a slow first reading does not hold the call", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] })
  const it = session()
  const call = it.wait(ID)
  t.mock.timers.tick(60_000)
  assert.match((await call).content[0].text, /did not answer for yet/)
})

test("a wait that breaks later wakes the session once", async () => {
  const it = session()
  await it.waitFor(ID)
  it.runs[0].says("thread panicked")
  it.runs[0].ends(undefined)
  assert.match(it.messages[0].content, /broke: the command cannot start\. Nothing wakes you/)
  await it.waitFor(ID)
  it.runs[1].says("zsh: killed")
  it.runs[1].ends("")
  assert.match(it.messages[1].content, /broke: zsh: killed\./)
  assert.equal(it.messages.length, 2)
})

test("a session opened again goes on from the last event, and tells a lost message again", async () => {
  const first = session()
  await first.waitFor(ID, "auth")
  first.runs[0].ends(FAILED)
  first.on.session_shutdown()
  assert.ok(first.runs[1].stopped)
  first.runs[1].ends("")
  await settled()
  assert.equal(first.messages.length, 1, "a wait that the session left tells nothing")
  const second = session({ entries: first.entries })
  assert.deepEqual(second.runs[0].command.slice(-3), ["--after", "/state/2.json", "--progress"])

  // Pi ended before the message was stored: the entry before it starts the wait that tells it again
  const lost = session({ entries: first.entries.slice(0, 1) })
  assert.ok(!lost.runs[0].command.includes("--after"))
  lost.runs[0].ends(FAILED)
  assert.equal(lost.messages[0].content, "Failed test: BarTest\nYour note: auth\nThis session goes on waiting for the robot.")
})

test("a cancelled robot ends silently when the session waits for a newer one", async () => {
  const it = session()
  const canceled = { events: [{ kind: "ended", status: "canceled" }], message: "The robot was cancelled" }
  await it.waitFor(ID)
  await it.waitFor(NEWER)
  it.runs[0].ends(canceled)
  assert.equal(it.messages.length, 0)
  it.runs[1].ends(canceled)
  assert.equal(it.messages.length, 1, "nothing replaced this one")
})

test("the command shows what stays silent, and off leaves every robot", async () => {
  const it = session()
  await it.waitFor(ID)
  assert.match((await it.wait(ID)).content[0].text, /already/)
  assert.equal(it.runs.length, 1, "a robot has one wait")
  it.runs[0].says({ progress: "failed", error: "Patronus did not answer in time" })
  await it.commands["patronus-wait"].handler("", it.ctx)
  assert.match(it.said[0], /^Add login: read at .*\n {2}asks again: Patronus did not answer in time\n {2}silent: FooTest: fails in master \(2\)$/)
  await it.commands["patronus-wait"].handler("off", it.ctx)
  assert.ok(it.runs[0].stopped)
  assert.equal(it.said[1], "waits for no robot")
  assert.deepEqual(it.entries.at(-1).data.robots, [])
})

test("what the wait lacks is in the answer of the call", async () => {
  const it = session()
  const call = it.wait(ID)
  it.runs[0].says({ progress: "note", text: "The teamcity CLI is not signed in" })
  it.runs[0].says(READ)
  assert.match((await call).content[0].text, /\nThe teamcity CLI is not signed in$/)
})

test("a second copy, and a session without a person, register nothing", () => {
  const first = session()
  assert.equal(first.tools.length, 1)
  assert.equal(session({ tools: first.tools }).tools.length, 1)
  assert.equal(session({ hasUI: false }).tools.length, 0)
})

test("a checkout with its own tool runs that one", t => {
  const checkout = mkdtempSync(join(tmpdir(), "patronus-wait-"))
  t.after(() => rmSync(checkout, { recursive: true }))
  mkdirSync(join(checkout, "tools"))
  const tool = join(checkout, "tools", "patronus-watch.cmd")
  writeFileSync(tool, "")
  assert.deepEqual(commandFor({ id: ID, after: "/s.json" }, checkout, "darwin"), ["bash", tool, ID, "--after", "/s.json", "--progress"])
  assert.deepEqual(commandFor({ id: ID }, checkout, "win32"), ["cmd.exe", "/d", "/c", tool, ID, "--progress"])
})
