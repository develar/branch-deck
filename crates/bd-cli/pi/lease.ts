// The worktree of a session (openspec/specs/cli/pi-extension/spec.md): what `index.ts` asks of a call, without Pi. A call of
// the agent is moved into its lease, and a command of git that breaks the other worktrees is found.
import { isAbsolute, join, resolve } from "node:path"

/** A worktree that this session leased */
export type Lease = { id: string; path: string }

type Slot = { path: string; lease?: { lease_id: string; holder_pid?: number; holder_alive?: boolean } }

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

const isGiven = (path: string) => isAbsolute(path) || path.startsWith("~")
const quoted = (path: string) => (/^[\w./@%+:,-]+$/.test(path) ? path : `'${path.replaceAll("'", `'\\''`)}'`)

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

/** The simple commands of a shell line, each as its words without their quotes. A heredoc and a comment are no command */
export function simpleCommands(line: string): string[][] {
  const commands: string[][] = [[]]
  const heredocs: string[] = []
  let word: string | undefined
  let quote = ""
  const endWord = () => {
    const last = commands.at(-1)
    if (word !== undefined && last) {
      last.push(word)
    }
    word = undefined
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
      endWord()
      commands.push([])
      for (const end of heredocs.splice(0)) {
        const rest = line.slice(at)
        const body = new RegExp(`\\n\\t*${end}(?=\\n|$)`).exec(rest)
        at += body ? body.index + body[0].length : rest.length
      }
    } else if (";|&()".includes(char)) {
      endWord()
      commands.push([])
    } else if (/\s/.test(char)) {
      endWord()
    } else {
      word = `${word ?? ""}${char}`
    }
  }
  endWord()
  return commands.filter(it => it.length > 0)
}

function lineEnd(line: string, from: number): number {
  const end = line.indexOf("\n", from)
  return end < 0 ? line.length : end
}

const SHARED = "every worktree of this repository shares it"
const REWRITE =
  "To change your own commits: `brd fixup <commit> --fold`, `brd reword <commit>`, `brd drop <commit>`, `brd squash`, `brd move-hunk`. To take the commits of others: `brd lease follow`."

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

/** Why the bash command `line`, started in `cwd`, must not run: it is a command of git that breaks a leased worktree.
 * `mayRebase`: the repository lets agents rewrite their commits with git (`branchdeck.agentRebase`) */
export function forbidden(line: string, cwd: string, home: string, isLeased: (directory: string) => boolean, mayRebase = false): string | undefined {
  const values = new Map<string, string>([["HOME", home]])
  let directory: string | undefined = cwd
  const at = (path: string): string | undefined => {
    const known = path.replace(/^~(?=\/|$)/, home).replaceAll(/\$\{?(\w+)\}?/g, (whole, name: string) => values.get(name) ?? whole)
    return known.includes("$") || (!isAbsolute(known) && !directory) ? undefined : resolve(directory ?? "/", known)
  }
  for (const words of simpleCommands(line)) {
    let first = 0
    for (; first < words.length; first++) {
      const word = words[first] ?? ""
      const assigned = /^(\w+)=(.*)$/s.exec(word)
      if (assigned?.[1]) {
        values.set(assigned[1], assigned[2] ?? "")
      } else if (!WRAPPERS.has(word)) {
        break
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
