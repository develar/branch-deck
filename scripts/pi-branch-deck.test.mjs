import assert from "node:assert/strict"
import { existsSync, readFileSync } from "node:fs"
import test from "node:test"
import extension, { lastLines } from "../crates/bd-cli/pi/index.ts"
import { forbidden, movedInto, simpleCommands } from "../crates/bd-cli/pi/lease.ts"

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

/** `pool` holds the slots that `brd lease status` answers; none: brd does not answer */
async function session({ hasUI = true, entries = [], source = "builtin", settings = {}, pool = { slots: [] }, agentRebase = "" } = {}) {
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
  const ctx = { cwd: "/repo", hasUI, sessionManager: { getEntries: () => entries }, ui: { setStatus() {}, notify: text => said.push(text) } }
  extension(pi, async () => sdk(runs))
  await on.session_start({}, ctx)
  const run = (input, id = "toolu_1") => bash.execute(id, input, undefined, undefined, ctx)
  /** The calls of a message as Pi runs them: `[name, arguments]`, or the reason of a block */
  const calls = async (...parts) => {
    const message = { role: "assistant", content: parts.map(([name, args], n) => ({ type: "toolCall", id: `c${n}`, name, arguments: args })) }
    const { content } = (await on.message_end({ message }, ctx))?.message ?? message
    return content.map(it => on.tool_call({ toolCallId: it.id, toolName: it.name, input: it.arguments }, ctx)?.reason ?? it.arguments)
  }
  const result = async (command, output = "") =>
    (await on.tool_result({ toolName: "bash", input: { command }, content: [{ type: "text", text: output }] }, ctx))?.content.at(-1).text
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
  assert.deepEqual(options, { triggerTurn: true, deliverAs: "followUp" })
  assert.equal(readFileSync(/Its output: (\S+)/.exec(content)[1], "utf8"), "one\ntwo\n")
  assert.deepEqual(it.entries.at(-1).data, { running: [], leases: [], told: undefined })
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

const slot = (id, path, lease = {}) => ({ path, state: "ready", lease: { lease_id: id, holder_pid: process.pid, holder_alive: true, ...lease } })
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
  const pool = { slots: [slot("a1", "/pool/1/repo"), slot("b2", "/pool/2/repo", { holder_pid: 1 })] }
  const it = await session({ pool })
  assert.equal(await it.result("brd lease status", "a1 /pool/1/repo"), undefined)
  assert.equal(await it.result(GET, '{"path":"/pool/2/repo","lease_id":"b2"}'), undefined)
  assert.deepEqual(await it.calls(["bash", { command: "ls" }]), [{ command: "ls" }])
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
  assert.deepEqual(simpleCommands(`A=1 git 'stash' "p\\"op" # git rebase\ncat <<'EOF' | sh\ngit stash\nEOF\n(cd x; git log)`), [
    ["A=1", "git", "stash", 'p"op'],
    ["cat"],
    ["sh"],
    ["cd", "x"],
    ["git", "log"],
  ])
  assert.deepEqual(simpleCommands("a \\\n b <<<x"), [["a", "b", "<<<x"]])
})

test("git commands that break the other worktrees are blocked in a lease, with the command to use", () => {
  const reason = (line, cwd = "/pool/1/repo") => forbidden(line, cwd, "/home/me", place => place.startsWith("/pool/"))
  for (const [line, use] of [
    ["git stash", /`git commit -m '\(branch\) wip'`/],
    ["git add -A && git stash push -m x", /stash/],
    ["git -c a.b=c --no-pager rebase -i HEAD~3", /`brd fixup <commit> --fold`.*`brd lease follow`/],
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
