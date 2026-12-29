import assert from "node:assert/strict"
import { existsSync, readFileSync, writeFileSync } from "node:fs"
import { dirname, join } from "node:path"
import test from "node:test"
import extension, { lastLines } from "../crates/bd-cli/pi/index.ts"
import { forbidden, hidingPipe, movedInto, simpleCommands } from "../crates/bd-cli/pi/lease.ts"

/** The timer of Node also in a test that moves the clock */
const realTimeout = setTimeout
const settled = () => new Promise(done => realTimeout(done, 5))

/** The part of the SDK of Pi that the extension uses: a command runs until `end` answers it */
function sdk(runs) {
  const createLocalBashOperations = () => ({
    exec: (command, cwd, { onData, signal }) =>
      new Promise((resolve, reject) => {
        if (signal.aborted) {
          return reject(new Error("aborted"))
        }
        const run = { command, cwd, onData: text => onData(Buffer.from(text)), end: exitCode => resolve({ exitCode }), fail: text => reject(new Error(text)) }
        signal.addEventListener("abort", () => {
          run.stopped = true
          reject(new Error("aborted"))
        })
        runs.push(run)
      }),
  })
  const createBashToolDefinition = (cwd, { commandPrefix, operations }) => ({
    name: "bash",
    description: "Execute a bash command",
    parameters: { type: "object", properties: { command: {}, timeout: {} }, required: ["command"] },
    promptGuidelines: ["of Pi"],
    async execute(_id, input, signal) {
      if (!operations) {
        if (input.command.startsWith("hang")) {
          throw new Error(`half\n\nCommand timed out after ${input.timeout} seconds`)
        }
        return { content: [{ type: "text", text: `waited for ${JSON.stringify(input)}` }] }
      }
      let output = ""
      const onData = data => (output += data)
      const text = commandPrefix ? `${commandPrefix}\n${input.command}` : input.command
      const { exitCode } = await operations.exec(text, cwd, { signal, onData, timeout: input.timeout }).catch(error => {
        const [, seconds] = /^timeout:(.*)/.exec(error.message) ?? []
        throw seconds ? new Error(`${output}\n\nCommand timed out after ${seconds} seconds`) : error
      })
      if (exitCode !== 0) {
        throw new Error(`Command exited with code ${exitCode}`)
      }
      return { content: [{ type: "text", text: output }] }
    },
  })
  return { createBashToolDefinition, createLocalBashOperations }
}

/** `pool` holds the slots that `brd lease status` answers; none: brd does not answer */
async function session({ hasUI = true, entries = [], source = "builtin", settings = {}, pool = { slots: [] }, agentRebase = "", id = "session" } = {}) {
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
    exec: async program => ({ stdout: program === "git" ? agentRebase : pool.slots ? JSON.stringify({ slots: pool.slots }) : "" }),
  }
  const ctx = { cwd: "/repo", hasUI, sessionManager: { getEntries: () => entries, getSessionId: () => id }, ui: { setStatus() {}, notify: text => said.push(text) } }
  extension(pi, async () => sdk(runs))
  await on.session_start({}, ctx)
  const run = (input, id = "toolu_1", signal) => bash.execute(id, input, signal, undefined, ctx)
  /** The calls of a message as Pi runs them: `[name, arguments]`, or the reason of a block */
  const calls = async (...parts) => {
    const message = { role: "assistant", content: parts.map(([name, args], n) => ({ type: "toolCall", id: `c${n}`, name, arguments: args })) }
    const { content } = (await on.message_end({ message }, ctx))?.message ?? message
    return content.map(it => on.tool_call({ toolCallId: it.id, toolName: it.name, input: it.arguments }, ctx)?.reason ?? it.arguments)
  }
  /** Runs a command of `bash` to its result; `during` changes the pool while it runs */
  const result = async (command, output = "", during = () => {}) => {
    const call = { toolCallId: "r", toolName: "bash", input: { command } }
    assert.equal(on.tool_call(call, ctx), undefined)
    during()
    return (await on.tool_result({ ...call, content: [{ type: "text", text: output }] }, ctx))?.content.at(-1).text
  }
  return { on, commands, messages, runs, said, entries, ctx, bash, run, calls, result }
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
  assert.deepEqual(options, { triggerTurn: true, deliverAs: "steer" }, "between the calls of a turn that goes on")
  assert.equal(readFileSync(/Its output: (\S+)/.exec(content)[1], "utf8"), "one\ntwo\n")
  assert.deepEqual(it.entries.at(-1).data, { running: [], leases: [], told: undefined })
})

test("an exit code of a pipe is named as such, at the start and at the end", async () => {
  const it = await session()
  const answer = await it.run({ command: "pnpm e2e 2>&1 | tail -40", background: true })
  assert.match(answer.content[0].text, /exit code will be the one of `tail`\. Leave the pipe out/)
  it.runs[0].end(0)
  await settled()
  assert.match(it.messages[0].content, /ended with exit 0 after 0 s\. That is the exit code of `tail`, the last command of the pipe/)

  for (const [line, program] of [
    ["a && b 2>&1 | grep -v x | head -3", "head"],
    ["(a; b) |& tee log", "tee"],
    ["a |\n  LC_ALL=C sort", "sort"],
    ["a | tail; b", undefined],
    ["a || b", undefined],
    ["a &>log", undefined],
    ["rg 'a | b' src", undefined],
    ["set -o pipefail; a | tail", undefined],
    ["a | tail; exit ${PIPESTATUS[0]}", undefined],
    ["tail -f log | grep -m1 done", undefined],
  ]) {
    assert.equal(hidingPipe(line), program, line)
  }
})

test("the end of a command whose run of brd-host goes on says so", async () => {
  const it = await session()
  const line = "brd-host: still_running: the run 17-2 goes on on studio after a wait of 9m00s: `brd-host wait studio 17-2` waits again"
  await it.run({ command: "brd-host run studio --max 9m -- pnpm e2e", background: true })
  it.runs[0].onData(`${line}\n`)
  it.runs[0].end(124)
  await settled()
  assert.match(it.messages[0].content, /exit 124 after 0 s\. The run 17-2 still goes on on studio: this is not its end\. Call `brd_host_wake`/)

  await it.run({ command: "brd-host wait studio 17-2", background: true }, "toolu_2")
  it.runs[1].onData(`${line}\nbrd-host: the run 17-2 ended\n`)
  it.runs[1].end(0)
  await settled()
  assert.doesNotMatch(it.messages[1].content, /still goes on/)
})

test("the stop file of a command stops only that one, and its end tells nothing", async () => {
  const it = await session()
  const answer = await it.run({ command: "make a", background: true })
  await it.run({ command: "make b", background: true }, "toolu_2")
  const stop = /only this command: `touch (\S+)`/.exec(answer.content[0].text)[1]
  assert.equal(await it.result("ls"), undefined)
  writeFileSync(stop, "")
  assert.match(await it.result(`touch ${stop}`), /Stopped, and its end will not wake you: `make a`\.$/)
  await settled()
  assert.equal(it.messages.length, 0)
  assert.deepEqual(
    it.entries.at(-1).data.running.map(({ command }) => command),
    ["make b"],
  )
  assert.equal(await it.result("ls"), undefined, "told once")
  it.on.session_shutdown({ reason: "quit" }, it.ctx)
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

/** A call whose timeout of 120 s has passed, with the text of its error, and its log */
async function outlived(t, it, command = "make", { id = "toolu_1", signal } = {}) {
  t.mock.timers.enable({ apis: ["setTimeout"] })
  const failed = it.run({ command, timeout: 120 }, id, signal).catch(error => (it.error = error.message))
  it.runs.at(-1).onData("one\n")
  t.mock.timers.tick(119_999)
  await settled()
  assert.equal(it.error, undefined, "the call waits until its timeout")
  t.mock.timers.tick(1)
  await failed
  return /Its output so far: (\S+)/.exec(it.error)[1]
}

test("a command goes on in the background after a long timeout, and its end wakes the session once", async t => {
  const it = await session({ settings: { shellCommandPrefix: "source ~/.rc" } })
  const log = await outlived(t, it)
  assert.match(
    it.error,
    /^one\n\n\nCommand timed out after 120 seconds\. Only the call ended: [^\n]*must not be started again[^\n]*`touch \S+\.log\.stop`\)$/,
    "junie-pi keeps one line",
  )
  assert.equal(it.runs[0].command, "source ~/.rc\nmake")
  assert.equal(it.runs[0].stopped, undefined)
  await it.commands.background.handler("", it.ctx)
  assert.deepEqual(it.said, ["in the background: `make`"])

  it.runs[0].onData("two\n")
  it.runs[0].end(3)
  await settled()
  assert.equal(it.messages.length, 1)
  assert.match(it.messages[0].content, /^The background command `make` ended with exit 3 after \d+ s\. Its output: \S+toolu_1\.log\n\none\ntwo$/)
  assert.deepEqual(it.messages[0].options, { triggerTurn: true, deliverAs: "steer" })
  assert.equal(readFileSync(log, "utf8"), "one\ntwo\n")
  assert.deepEqual(it.entries.at(-1).data.running, [])
  t.mock.timers.tick(3_600_000)
  await settled()
  assert.equal(it.messages.length, 1)
})

test("a command that ends before its long timeout is a call as any other, and leaves no log", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] })
  const it = await session()
  const kept = await it.run({ command: "make a", background: true }, "toolu_0")
  const directory = dirname(/Its output so far: (\S+)/.exec(kept.content[0].text)[1])
  const call = it.run({ command: "make", timeout: 120 })
  assert.ok(existsSync(join(directory, "toolu_1.log")))
  it.runs[1].onData("one")
  it.runs[1].end(0)
  assert.deepEqual(await call, { content: [{ type: "text", text: "one" }] })
  t.mock.timers.tick(120_000)
  await settled()
  assert.equal(it.messages.length, 0)
  assert.equal(existsSync(join(directory, "toolu_1.log")), false)

  const failed = it.run({ command: "make", timeout: 120 })
  it.runs[2].end(2)
  await assert.rejects(failed, { message: "Command exited with code 2" })
  it.on.session_shutdown({ reason: "quit" }, it.ctx)
})

test("a short timeout stops the command and names background, and one of a lease get stops it always", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] })
  const it = await session()
  await assert.rejects(it.run({ command: "hang", timeout: 119 }), {
    message: "half\n\nCommand timed out after 119 seconds. The command was stopped. If it needs more time, start it with `background: true`: its end wakes this session.",
  })
  await assert.rejects(it.run({ command: "hang; brd lease get --holder me", timeout: 600 }), { message: "half\n\nCommand timed out after 600 seconds" })
  assert.equal(it.runs.length, 0, "Pi runs both")
})

test("a stop by the user ends a command before its long timeout, and not after it", async t => {
  const it = await session()
  const before = new AbortController()
  t.mock.timers.enable({ apis: ["setTimeout"] })
  const call = it.run({ command: "make a", timeout: 120 }, "toolu_0", before.signal)
  before.abort()
  await assert.rejects(call, { message: "aborted" })
  assert.equal(it.runs[0].stopped, true)
  await assert.rejects(it.run({ command: "make a", timeout: 120 }, "toolu_0", before.signal), { message: "aborted" })
  assert.equal(it.runs.length, 1)
  t.mock.timers.reset()

  const after = new AbortController()
  await outlived(t, it, "make b", { signal: after.signal })
  after.abort()
  await settled()
  assert.equal(it.runs.at(-1).stopped, undefined)
  assert.equal(it.messages.length, 0)
  it.on.session_shutdown({ reason: "quit" }, it.ctx)
})

test("a command stops an hour after its timeout, and the session is told", async t => {
  const it = await session()
  await outlived(t, it)
  t.mock.timers.tick(3_599_999)
  await settled()
  assert.equal(it.runs[0].stopped, undefined)
  t.mock.timers.tick(1)
  await settled()
  assert.equal(it.runs[0].stopped, true)
  assert.equal(it.messages.length, 1)
  assert.match(it.messages[0].content, /^The background command `make` did not run to its end \(stopped, as it still ran 60 min after its timeout\)/)
})

test("a command that outlived its timeout stops by its stop file, and a reload keeps it", async t => {
  const first = await session()
  const log = await outlived(t, first)
  writeFileSync(`${log}.stop`, "")
  assert.match(await first.result(`touch ${log}.stop`), /Stopped, and its end will not wake you: `make`\.$/)
  await settled()
  assert.deepEqual([first.runs[0].stopped, first.messages.length], [true, 0])

  t.mock.timers.reset()
  first.error = undefined
  await outlived(t, first, "make test", { id: "toolu_2" })
  first.on.session_shutdown({ reason: "reload" }, first.ctx)
  const second = await session({ entries: first.entries })
  first.runs[1].end(0)
  await settled()
  assert.deepEqual([first.messages.length, second.messages.length], [0, 1])
  assert.match(second.messages[0].content, /^The background command `make test` ended with exit 0/)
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
  first.on.session_shutdown({ reason: "quit" }, first.ctx)
  await settled()
  assert.equal(first.messages.length, 0, "a command that the session stopped tells nothing")

  const second = await session({ entries: first.entries })
  assert.equal(second.runs.length, 0)
  assert.equal(second.messages.length, 1)
  assert.match(second.messages[0].content, /they were stopped[^]*- `make ; test`, its output until then: \S+\.log$/)
  assert.deepEqual(second.messages[0].options, { triggerTurn: false })
  assert.equal((await session({ entries: first.entries })).messages.length, 0, "told once")
})

test("a reload keeps the background commands, and the next load tells their ends once", async () => {
  const first = await session()
  await first.run({ command: "make", background: true })
  await first.run({ command: "make test", background: true }, "toolu_2")
  first.on.session_shutdown({ reason: "reload" }, first.ctx)
  first.runs[0].end(0)
  await settled()

  const other = await session({ id: "other" })
  assert.equal(other.messages.length, 0, "another session of the process takes nothing")
  const second = await session({ entries: first.entries })
  assert.equal(second.messages.length, 1)
  assert.match(second.messages[0].content, /^The background command `make` ended with exit 0/)
  assert.deepEqual(second.messages[0].options, { triggerTurn: true, deliverAs: "steer" })
  await second.commands.background.handler("", second.ctx)
  assert.deepEqual(second.said, ["in the background: `make test`"])

  first.runs[1].end(3)
  await settled()
  assert.equal(second.messages.length, 2)
  assert.match(second.messages[1].content, /^The background command `make test` ended with exit 3/)
  assert.equal(first.messages.length, 0, "Pi refuses the old load")
  assert.deepEqual(second.entries.at(-1).data.running, [])
})

test("a command kept over a reload stops with /background off and with the session", async () => {
  const first = await session()
  await first.run({ command: "make", background: true })
  first.on.session_shutdown({ reason: "reload" }, first.ctx)
  const second = await session({ entries: first.entries })
  await second.run({ command: "make test", background: true }, "toolu_2")
  await second.commands.background.handler("off", second.ctx)
  assert.deepEqual([first.runs[0].stopped, second.runs[0].stopped], [true, true])

  await second.run({ command: "make doc", background: true }, "toolu_3")
  second.on.session_shutdown({ reason: "reload" }, second.ctx)
  const third = await session({ entries: first.entries })
  third.on.session_shutdown({ reason: "quit" }, third.ctx)
  await settled()
  assert.equal(second.runs[1].stopped, true)
  assert.deepEqual(
    [first, second, third].map(it => it.messages.length),
    [0, 0, 0],
  )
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
  it.on.session_shutdown({ reason: "quit" }, it.ctx)
})

const slot = (id, path, lease = {}) => ({
  path,
  state: "ready",
  lease: { lease_id: id, holder: "me", leased_at: Math.floor(Date.now() / 1000), holder_pid: process.pid, holder_alive: true, ...lease },
})
const GET = "brd lease get --holder me"

/** A session that leased `/pool/1/repo`, and its pool */
async function leased() {
  const pool = { slots: [slot("a1", "/pool/1/repo")] }
  const it = await session({ pool })
  const told = await it.result(GET, '{"path":"/pool/1/repo","lease_id":"a1"}')
  return { ...it, pool, told }
}

test("after a lease get the calls go into the worktree, and the agent is told", async () => {
  const it = await leased()
  assert.match(it.told, /each `bash` command starts in \/pool\/1\/repo.*`cd \/repo && \.\.\.` for the shared checkout/)
  assert.deepEqual(
    await it.calls(
      ["bash", { command: "ls", timeout: 5 }],
      ["read", { path: "a/b.txt" }],
      ["edit", { path: "/repo/x", edits: [] }],
      ["write", { path: "~/n", content: "" }],
      ["bash", { command: "cd /repo && ls" }],
      ["accio_symbol", { names: ["A"] }],
    ),
    [
      { command: "cd /pool/1/repo && ls", timeout: 5 },
      { path: "/pool/1/repo/a/b.txt" },
      { path: "/repo/x", edits: [] },
      { path: "~/n", content: "" },
      { command: "cd /repo && ls" },
      { names: ["A"], cwd: "/pool/1/repo" },
    ],
  )
  assert.equal(await it.result("ls", "x"), undefined, "told once")
})

test("a lease of a subagent or of another session moves no call", async () => {
  const pool = { slots: [slot("a1", "/pool/1/repo", { holder: "sub" }), slot("b2", "/pool/2/repo", { holder_pid: 1 })] }
  const it = await session({ pool })
  assert.equal(await it.result("brd lease status", "a1 /pool/1/repo"), undefined)
  assert.equal(await it.result(GET, '{"path":"/pool/2/repo","lease_id":"b2"}'), undefined)
  assert.deepEqual(await it.calls(["bash", { command: "ls" }]), [{ command: "ls" }])
})

test("only a lease that the command made is one of the session, whatever its output names", async () => {
  const before = Math.floor(Date.now() / 1000) - 60
  const old = [slot("a1", "/pool/1/repo", { leased_at: before }), slot("b2", "/pool/2/repo", { leased_at: before, holder_alive: false, holder_pid: 1 })]
  const moved = async it => (await it.calls(["bash", { command: "ls" }]))[0].command
  const names = "a1 /pool/1/repo b2 /pool/2/repo"

  const it = await session({ pool: { slots: [...old] } })
  assert.equal(await it.result("brd workspace; brd lease get --help", names), undefined)
  assert.equal(await moved(it), "ls")

  for (const [command, output, lease] of [
    // the agent keeps the answer for itself
    ["P=$(brd lease get --holder x 2>/dev/null | jq -r .path)", "", { holder: "x" }],
    // the steps of the get name the worktrees that it looked at
    ['brd lease get --holder="x" --at origin/main', `${names} /pool/3/repo`, { holder: "x" }],
    ["brd lease get --holder $NAME", `${names} /pool/3/repo`, { holder: "y" }],
  ]) {
    const pool = { slots: [...old] }
    const it = await session({ pool })
    // a subagent leases at the same time
    const during = () => pool.slots.push(slot("c3", "/pool/3/repo", lease), slot("d4", "/pool/4/repo", { holder: "z" }))
    assert.match((await it.result(command, output, during)) ?? "", /starts in \/pool\/3\/repo/, command)
    assert.equal(await moved(it), "cd /pool/3/repo && ls")
  }
})

test("with two worktrees the calls stay as they are, until one is given back", async () => {
  const it = await leased()
  it.pool.slots.push(slot("b2", "/pool/2/repo"))
  assert.match(await it.result(GET, "b2"), /more than one worktree.*start in \/repo again/)
  assert.deepEqual(await it.calls(["bash", { command: "ls" }]), [{ command: "ls" }])
  it.pool.slots.shift()
  assert.match(await it.result("cd /pool/1/repo && brd lease return"), /starts in \/pool\/2\/repo/)
  assert.deepEqual(await it.calls(["bash", { command: "ls" }]), [{ command: "cd /pool/2/repo && ls" }])
})

test("after the return of the lease the calls start in the shared checkout again", async () => {
  const it = await leased()
  it.pool.slots = [{ path: "/pool/1/repo", state: "free" }]
  assert.match(await it.result("brd lease pick --return"), /not yours any more.*start in \/repo again/)
  assert.deepEqual(await it.calls(["bash", { command: "ls" }]), [{ command: "ls" }])
})

test("a call for a worktree that another process took back does not run", async () => {
  const it = await leased()
  it.pool.slots = [slot("c3", "/pool/1/repo", { holder_pid: 1 })]
  const [blocked, read] = await it.calls(["bash", { command: "rm -rf build" }], ["read", { path: "/repo/a" }])
  assert.match(blocked, /^This call did not run, as it was meant for \/pool\/1\/repo.*start in \/repo again/)
  assert.deepEqual(read, { path: "/repo/a" })
  assert.deepEqual(await it.calls(["bash", { command: "ls" }]), [{ command: "ls" }])
})

test("without an answer of brd the calls stay in the worktree", async () => {
  const it = await leased()
  it.pool.slots = undefined
  assert.deepEqual(await it.calls(["bash", { command: "ls" }]), [{ command: "cd /pool/1/repo && ls" }])
})

test("a session opened again goes on in its worktree, or is told that it lost it", async () => {
  const first = await leased()
  // the process of the session is another one now
  const mine = { slots: [slot("a1", "/pool/1/repo", { holder_pid: 1, holder_alive: false })] }
  const second = await session({ entries: [...first.entries], pool: mine })
  assert.equal(second.messages.length, 0)
  assert.deepEqual(await second.calls(["bash", { command: "ls" }]), [{ command: "cd /pool/1/repo && ls" }])

  const third = await session({ entries: [...first.entries], pool: { slots: [] } })
  assert.match(third.messages[0].content, /not yours any more/)
  assert.deepEqual(await third.calls(["bash", { command: "ls" }]), [{ command: "ls" }])
})

test("a call is moved with its path quoted, and one that names its place is not", () => {
  const command = (text, path = "/p") => movedInto(path, "bash", { command: text })?.command
  assert.equal(command("ls", "/my dir/it's"), "cd '/my dir/it'\\''s' && ls")
  assert.equal(command("cd src && ls"), "cd /p && cd src && ls")
  assert.equal(command("\n# a comment\nls"), "cd /p && # a comment\nls")
  for (const text of ["cd /a && ls", ' cd "/a b"; ls', "cd ~/x", "cd $W && ls", 'cd "C:/x"']) {
    assert.equal(command(text), undefined, text)
  }
  assert.equal(movedInto("/p", "another_tool", { path: "a" }), undefined)
})

test("a tool of accio searches the worktree, unless its cwd is a full path", () => {
  const cwd = given => movedInto("/p", "accio_locate", { query: "a", ...given })?.cwd
  assert.equal(cwd({}), "/p")
  assert.equal(cwd({ cwd: "" }), "/p")
  assert.equal(cwd({ cwd: "." }), "/p")
  assert.equal(cwd({ cwd: "crates/a" }), "/p/crates/a")
  assert.equal(cwd({ cwd: "/repo" }), undefined)
  assert.equal(cwd({ cwd: "~/repo" }), undefined)
})

test("the commands of a shell line are read without their quotes and heredocs", () => {
  const words = line => simpleCommands(line).map(it => it.words)
  assert.deepEqual(words(`A=1 git 'stash' "p\\"op" # git rebase\ncat <<'EOF' | sh\ngit stash\nEOF\n(cd x; git log)`), [
    ["A=1", "git", "stash", 'p"op'],
    ["cat"],
    ["sh"],
    ["cd", "x"],
    ["git", "log"],
  ])
  assert.deepEqual(words("a \\\n b <<<x 2>&1"), [["a", "b", "<<<x", "2>&1"]])
})

test("git commands that break the other worktrees are blocked in a lease, with the command to use", () => {
  const reason = (line, cwd = "/pool/1/repo") => forbidden(line, cwd, "/home/me", place => place.startsWith("/pool/"))
  for (const [line, use] of [
    ["git stash", /`git commit -m '\(branch\) wip'`/],
    ["git add -A && git stash push -m x", /stash/],
    ["git -c a.b=c --no-pager rebase -i HEAD~3", /`brd fixup <commit> --fold`.*`brd lease follow`.*`no_home_branch`.*pick --from/],
    ["git fetch; git cherry-pick abc", /cherry-pick is off/],
    ["git worktree add ../x", /`brd lease get --holder <another name>`/],
    ["if true; then git stash pop; fi", /stash/],
    ["GIT_EDITOR=true git rebase --continue", /rebase/],
  ]) {
    assert.match(reason(line) ?? "", use, line)
  }
  for (const line of ["cd /pool/1/repo && git stash", "git -C /pool/2/repo stash", "W=/pool/1/repo; cd $W/src && git stash", 'cd "/pool/1/repo"\ngit stash']) {
    assert.match(reason(line, "/repo") ?? "", /stash/, line)
  }
  for (const line of [
    'rg "git stash" docs',
    "echo git stash",
    "git stash list",
    "git stash show -p",
    "git rebase --abort",
    "git log --grep stash",
    "git commit -m 'fix: git stash; git rebase'",
    "git commit -F - <<'E'\ngit stash\nE",
    "git worktree list",
    "cd /repo && git stash",
    "cd $UNKNOWN && git stash",
    "git -C /repo rebase main",
    "brd lease follow",
  ]) {
    assert.equal(reason(line), undefined, line)
  }
  assert.equal(reason("git stash", "/repo"), undefined)
  assert.match(reason("cd ~/x && git stash", "/repo") ?? "ok", /ok/)
})

test("branchdeck.agentRebase lets the agents of a repository rebase in a lease, and stash stays blocked", async () => {
  const blocked = async (agentRebase, command) => {
    const it = await session({ agentRebase })
    it.ctx.cwd = "/home/me/.branch-deck/pool/repo-1/2/repo"
    return /is off here/.test((await it.calls(["bash", { command }]))[0])
  }
  for (const command of ["git rebase origin/main", "git cherry-pick abc"]) {
    assert.equal(await blocked("true\n", command), false, command)
    assert.equal(await blocked("false\n", command), true, command)
    assert.equal(await blocked("", command), true, command)
  }
  assert.equal(await blocked("true\n", "git stash"), true)
  assert.equal(await blocked("true\n", "git worktree add ../x"), true)
})

test("a session that started in a worktree of the pool has the same blocks", async () => {
  const it = await session()
  it.ctx.cwd = "/home/me/.branch-deck/pool/repo-1/2/repo"
  assert.match((await it.calls(["bash", { command: "git stash" }]))[0], /git stash is off here/)
})
