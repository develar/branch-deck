// The worktree of a session (openspec/specs/cli/pi-extension/spec.md): what `index.ts` asks of a call, without Pi. A call of
// the agent is moved into its lease, and a command of git that breaks the other worktrees is found.
import { isAbsolute, join, resolve } from "node:path"

/** A worktree that this session leased */
export type Lease = { id: string; path: string }

type Slot = { path: string; lease?: { lease_id: string; holder?: string; leased_at?: number; holder_pid?: number; holder_alive?: boolean } }

/** The slots of `brd lease status`, or `undefined` when it did not answer */
export function parseSlots(stdout: string): Slot[] | undefined {
  try {
    const slots = JSON.parse(stdout)?.slots
    return Array.isArray(slots) ? slots : undefined
  } catch {
    return undefined
  }
}

/** The leases that this process may use: a lease whose holder is another running process is the one of another session */
export function usableLeases(slots: Slot[], pid: number): Lease[] {
  return slots.flatMap(({ path, lease }) => (lease && (!lease.holder_alive || lease.holder_pid === pid) ? [{ id: lease.lease_id, path }] : []))
}

/** The leases that a `brd lease get` of this process made: `command` ran since `startedAt` (ms) and printed `output`. Its
 * output names other leases too (its steps, a `brd workspace` before it), and the agent may keep it in a variable: so the
 * time and the holder tell, and the output only when the command does not spell its holder out */
export function leasedBy(slots: Slot[], pid: number, command: string, output: string, startedAt: number): Lease[] {
  const holders = [...command.matchAll(/--holder(?:=|\s+)(?:"([^"]*)"|'([^']*)'|([^\s"'`;|&()]+))/g)].map(it => it[1] ?? it[2] ?? it[3] ?? "")
  const isSpelled = holders.length > 0 && holders.every(it => !it.includes("$"))
  const made = slots.filter(({ path, lease }) => {
    // brd writes whole seconds
    if (!lease?.leased_at || lease.leased_at < Math.floor(startedAt / 1000)) {
      return false
    }
    return isSpelled ? holders.includes(lease.holder ?? "") : output.includes(lease.lease_id) || output.includes(path)
  })
  return usableLeases(made, pid)
}

const isGiven = (path: string) => isAbsolute(path) || path.startsWith("~")
export const quoted = (path: string) => (/^[\w./@%+:,-]+$/.test(path) ? path : `'${path.replaceAll("'", `'\\''`)}'`)

/** The arguments of a call as it runs in the worktree `path`, or `undefined` when the call names its own place */
export function movedInto(path: string, tool: string, input: Record<string, unknown>): Record<string, unknown> | undefined {
  if (tool === "bash" && typeof input.command === "string") {
    return /^\s*cd\s+["']?([/~$]|[A-Za-z]:)/.test(input.command) ? undefined : { ...input, command: `cd ${quoted(path)} && ${input.command.trimStart()}` }
  }
  if ((tool === "read" || tool === "edit" || tool === "write") && typeof input.path === "string") {
    return isGiven(input.path) ? undefined : { ...input, path: join(path, input.path) }
  }
  // The tools of accio search the tree of `cwd`, by default the directory of the session.
  if (tool.startsWith("accio_")) {
    const cwd = typeof input.cwd === "string" ? input.cwd : ""
    return isGiven(cwd) ? undefined : { ...input, cwd: join(path, cwd) }
  }
  return undefined
}

/** A simple command as its words without their quotes; `isPiped`: it reads the output of the one before it */
type Simple = { words: string[]; isPiped: boolean }

/** The simple commands of a shell line. A heredoc and a comment are no command */
export function simpleCommands(line: string): Simple[] {
  let current: Simple = { words: [], isPiped: false }
  const commands = [current]
  const heredocs: string[] = []
  let word: string | undefined
  let quote = ""
  const endWord = () => {
    if (word !== undefined) {
      current.words.push(word)
    }
    word = undefined
  }
  const endCommand = (isPiped: boolean) => {
    endWord()
    if (current.words.length === 0) {
      // `a | (b)` and a line that ends with `|`: the next command is the one that reads
      current.isPiped ||= isPiped
    } else {
      current = { words: [], isPiped }
      commands.push(current)
    }
  }
  for (let at = 0; at < line.length; at++) {
    const char = line.charAt(at)
    if (quote) {
      if (char === quote) {
        quote = ""
      } else if (char === "\\" && quote === '"') {
        word = `${word ?? ""}${line.charAt(++at)}`
      } else {
        word = `${word ?? ""}${char}`
      }
    } else if (char === "'" || char === '"') {
      quote = char
      word ??= ""
    } else if (char === "\\") {
      const next = line.charAt(++at)
      word = next === "\n" ? word : `${word ?? ""}${next}`
    } else if (char === "#" && word === undefined) {
      at = lineEnd(line, at) - 1
    } else if (line.startsWith("<<<", at)) {
      word = `${word ?? ""}<<<`
      at += 2
    } else if (line.startsWith("<<", at)) {
      const heredoc = /^<<-?\s*(["']?)(\w+)\1/.exec(line.slice(at))
      if (heredoc?.[2]) {
        heredocs.push(heredoc[2])
        at += heredoc[0].length - 1
      }
      endWord()
    } else if (char === "\n") {
      endCommand(false)
      for (const end of heredocs.splice(0)) {
        const rest = line.slice(at)
        const body = new RegExp(`\\n\\t*${end}(?=\\n|$)`).exec(rest)
        at += body ? body.index + body[0].length : rest.length
      }
    } else if (char === "&" && (/[<>]$/.test(word ?? "") || line.charAt(at + 1) === ">")) {
      // `2>&1` and `&>log` send an output elsewhere
      word = `${word ?? ""}&`
    } else if (char === "|") {
      const next = line.charAt(at + 1)
      at += next === "|" || next === "&" ? 1 : 0
      endCommand(next !== "|")
    } else if (";&()".includes(char)) {
      endCommand(false)
    } else if (/\s/.test(char)) {
      endWord()
    } else {
      word = `${word ?? ""}${char}`
    }
  }
  endWord()
  return commands.filter(it => it.words.length > 0)
}

function lineEnd(line: string, from: number): number {
  const end = line.indexOf("\n", from)
  return end < 0 ? line.length : end
}

const SHARED = "every worktree of this repository shares it"
const REWRITE =
  "To change your own commits: `brd fixup <commit> --fold`, `brd reword <commit>`, `brd drop <commit>`, `brd squash`, `brd move-hunk`. To take the commits of others: `brd lease follow`; when it refuses with `no_home_branch`: `brd lease get --holder <name> -b <branch> --at <ref>`, then `brd -C <new worktree> pick --from <this worktree>`."

/** Why git must not run `words`, the words after `git` and its options, in a leased worktree */
function banned(words: string[], mayRebase: boolean): string | undefined {
  const [command, action] = words
  if (command === "stash" && action !== "list" && action !== "show") {
    return `git stash is off here: ${SHARED}, so another session may take or drop it. Keep unfinished work as a commit, \`git commit -m '(branch) wip'\`, add the rest later with \`brd fixup <commit> --fold\` and name it with \`brd reword <commit>\`.`
  }
  if (!mayRebase && (command === "rebase" || command === "cherry-pick") && action !== "--abort" && action !== "--quit") {
    return `git ${command} is off here: brd can no longer tell which of your commits have landed. ${REWRITE} If none of them does it, ask the user.`
  }
  if (command === "worktree" && action === "add") {
    return "git worktree add is off here: work in the worktree you have. For a second one run `brd lease get --holder <another name>`."
  }
  return undefined
}

/** Options of git that take the next word */
const VALUED = new Set(["-c", "--git-dir", "--work-tree", "--namespace", "--exec-path", "--config-env"])
const WRAPPERS = new Set(["command", "exec", "nohup", "time", "env", "sudo", "!", "then", "do", "else", "if", "while", "until", "{"])

/** The place of the program in the words of a command: after its assignments and wrappers */
function programAt(words: string[]): number {
  const at = words.findIndex(it => !/^\w+=/.test(it) && !WRAPPERS.has(it))
  return at < 0 ? words.length : at
}

/** The program whose exit code the shell line `line` ends with while it hides the one of the command before the pipe. None
 * when the line asks for the other code itself, or follows a log: `tail -f <log> | grep -m1 <word>` */
export function hidingPipe(line: string): string | undefined {
  const commands = simpleCommands(line)
  const last = commands.at(-1)
  if (!last?.isPiped || /pipefail|pipestatus/i.test(line)) {
    return undefined
  }
  const first = commands.findLast(it => !it.isPiped)?.words ?? []
  return first[programAt(first)] === "tail" ? undefined : last.words[programAt(last.words)]
}

/** Why the bash command `line`, started in `cwd`, must not run: it is a command of git that breaks a leased worktree.
 * `mayRebase`: the repository lets agents rewrite their commits with git (`branchdeck.agentRebase`) */
export function forbidden(line: string, cwd: string, home: string, isLeased: (directory: string) => boolean, mayRebase = false): string | undefined {
  const values = new Map<string, string>([["HOME", home]])
  let directory: string | undefined = cwd
  const at = (path: string): string | undefined => {
    const known = path.replace(/^~(?=\/|$)/, home).replaceAll(/\$\{?(\w+)\}?/g, (whole, name: string) => values.get(name) ?? whole)
    return known.includes("$") || (!isAbsolute(known) && !directory) ? undefined : resolve(directory ?? "/", known)
  }
  for (const { words } of simpleCommands(line)) {
    const first = programAt(words)
    for (const word of words.slice(0, first)) {
      const [, name, value] = /^(\w+)=(.*)$/s.exec(word) ?? []
      if (name) {
        values.set(name, value ?? "")
      }
    }
    const program = words[first]
    if (program === "cd") {
      directory = at(words[first + 1] ?? home)
      continue
    }
    if (program !== "git" && !program?.endsWith("/git")) {
      continue
    }
    let place = directory
    let next = first + 1
    for (; words[next]?.startsWith("-"); next++) {
      if (words[next] === "-C") {
        place = at(words[++next] ?? "")
      } else if (VALUED.has(words[next] ?? "")) {
        next++
      }
    }
    const reason = place && isLeased(place) ? banned(words.slice(next), mayRebase) : undefined
    if (reason) {
      return reason
    }
  }
  return undefined
}
