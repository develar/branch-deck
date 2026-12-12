// A run of nextest that leaves what a hung test was doing: it passes the output of the run through as it is, and when a
// test is still running a period before nextest kills it (`slow-timeout` of `.config/nextest.toml`: the last SLOW line
// before its TIMEOUT), it samples the process of that test and every process below it (a git, a brd) into
// `target/nextest-samples/<test>/`: `sample` on macOS, the kernel stack and wait channel elsewhere where Linux lets
// them be read, and the process tree with their states and times. A test that hung once under load and passed every
// time after (docs/contributing/checks.md#a-test-that-hangs) is told by its samples, not by guesses.
// Run: `node scripts/nextest-watch.mjs [--out <dir>] -- cargo nextest run …`; `pnpm rust:affected` runs through it,
// here and on a host, which fetches the samples back.
import { execFile, execFileSync, spawn } from "node:child_process"
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs"
import { constants } from "node:os"
import path from "node:path"

/** Where the samples go by default, under the target directory, which git ignores and a host keeps between runs */
export const SAMPLES_DIR = "target/nextest-samples"

/** How long `sample` records each process, in seconds */
const SAMPLE_SECONDS = 3

/**
 * The seconds after which a running test is sampled: one period before nextest kills it, from `slow-timeout = { period
 * = "60s", terminate-after = 5 }` (240 s), so the test still runs; 240 s when the config names no termination
 */
export function sampleAfter(config) {
  const timeout = /^\s*slow-timeout\s*=\s*\{([^}]*)\}/m.exec(config)?.[1] ?? ""
  const period = Number(/period\s*=\s*"(\d+(?:\.\d+)?)s"/.exec(timeout)?.[1] ?? NaN)
  const after = Number(/terminate-after\s*=\s*(\d+)/.exec(timeout)?.[1] ?? NaN)
  return Number.isFinite(period) && Number.isFinite(after) && after > 1 ? period * (after - 1) : 240
}

/** The test of a SLOW line of nextest, `SLOW [> 240.000s] (───) bd-cli process_budget_test::a_get`, with its seconds; null for another line */
export function slowLine(line) {
  const match = /\bSLOW \[>\s*(\d+(?:\.\d+)?)s\]\s+(?:\([^)]*\)\s+)?(\S+)\s+(\S+)\s*$/.exec(line)
  return match === null ? null : { seconds: Number(match[1]), binary: match[2], test: match[3] }
}

/** The processes of `ps -Ao pid=,ppid=,args=`, each `{pid, ppid, args}` */
export function parseProcesses(text) {
  return text.split("\n").flatMap(line => {
    const match = /^\s*(\d+)\s+(\d+)\s+(.*)$/.exec(line)
    return match === null ? [] : [{ pid: Number(match[1]), ppid: Number(match[2]), args: match[3] }]
  })
}

/**
 * The process of `test` that nextest started (`<binary> --exact <test> --nocapture`) and every process below it, the test
 * first; empty when none runs
 */
export function testTree(processes, test) {
  const own = processes.find(it => {
    const words = it.args.split(/\s+/)
    const exact = words.indexOf("--exact")
    return exact >= 0 && words[exact + 1] === test
  })
  if (own === undefined) {
    return []
  }
  const tree = [own]
  for (let index = 0; index < tree.length; index++) {
    tree.push(...processes.filter(it => it.ppid === tree[index].pid))
  }
  return tree
}

/** A name of a directory for `test` of `binary`, `bd-cli__process_budget_test__a_get` */
export function sampleName(binary, test) {
  return `${binary}__${test}`.replaceAll("::", "__").replace(/[^\w.-]/g, "_")
}

/** The output of `program args`, or why it failed, never thrown: a sample is a help, never a failure of the run */
function output(program, args, timeout) {
  try {
    return execFileSync(program, args, { encoding: "utf8", timeout, stdio: ["ignore", "pipe", "pipe"], maxBuffer: 64 << 20 })
  } catch (error) {
    return `${program} ${args.join(" ")}: ${error.message}\n${error.stdout ?? ""}${error.stderr ?? ""}`
  }
}

/** `program args` to its end within `timeout`, never failing: the end of a `sample`, which writes its own file */
function finished(program, args, timeout) {
  return new Promise(resolve => {
    execFile(program, args, { timeout }, () => resolve())
  })
}

/**
 * Samples the processes of `test` into `dir`: the tree and their states at once, then every process together, as each
 * `sample` records for seconds and the test dies at its timeout; answers how many processes it samples, with the end of
 * their samples
 */
function sampleTest(dir, binary, test, seconds) {
  const tree = testTree(parseProcesses(output("ps", ["-Ao", "pid=,ppid=,args="], 10_000)), test)
  if (tree.length === 0) {
    return { count: 0, done: Promise.resolve() }
  }
  const target = path.join(dir, sampleName(binary, test))
  mkdirSync(target, { recursive: true })
  const pids = tree.map(it => String(it.pid))
  const states = output("ps", ["-o", "pid,ppid,stat,etime,time,wchan,args", "-p", pids.join(",")], 10_000)
  writeFileSync(path.join(target, "processes.txt"), `${test} of ${binary}, still running after ${seconds} s\n\n${states}`)
  const samples = tree.map(it => {
    const file = path.join(target, `${it.pid}.txt`)
    if (process.platform === "darwin") {
      return finished("/usr/bin/sample", [String(it.pid), String(SAMPLE_SECONDS), "-mayDie", "-file", file], (SAMPLE_SECONDS + 30) * 1000)
    }
    if (process.platform === "linux") {
      const read = name => {
        try {
          return readFileSync(`/proc/${it.pid}/${name}`, "utf8")
        } catch (error) {
          return `${error.message}\n`
        }
      }
      writeFileSync(file, `${it.args}\n\nwchan: ${read("wchan")}\n\nstack:\n${read("stack")}\nstatus:\n${read("status")}`)
    }
    return Promise.resolve()
  })
  return { count: tree.length, done: Promise.all(samples) }
}

/** The options before `--` and the command after it */
function parseArgs(args) {
  const split = args.indexOf("--")
  if (split < 0 || split === args.length - 1) {
    throw new Error("usage: node scripts/nextest-watch.mjs [--out <dir>] -- cargo nextest run …")
  }
  const options = args.slice(0, split)
  const out = options[0] === "--out" ? options[1] : undefined
  return { out: out ?? SAMPLES_DIR, command: args.slice(split + 1) }
}

/** Runs the command of `args`, its output passed through, sampling each test that runs past `sampleAfter`; answers its exit */
function main(args) {
  const { out, command } = parseArgs(args)
  const config = existsSync(".config/nextest.toml") ? readFileSync(".config/nextest.toml", "utf8") : ""
  const after = sampleAfter(config)
  // the directory a host fetches back, there before the end of the run whether or not a test hung
  mkdirSync(out, { recursive: true })
  const child = spawn(command[0], command.slice(1), { stdio: ["inherit", "pipe", "pipe"] })
  const sampled = new Set()
  /** The samples still recording, which the end of the run waits for */
  const pending = []
  const watch = (stream, sink) => {
    let rest = ""
    stream.on("data", chunk => {
      sink.write(chunk)
      const lines = (rest + chunk.toString("utf8")).split("\n")
      rest = lines.pop() ?? ""
      for (const line of lines) {
        const slow = slowLine(line)
        if (slow === null || slow.seconds < after || sampled.has(slow.test)) {
          continue
        }
        sampled.add(slow.test)
        const { count, done } = sampleTest(out, slow.binary, slow.test, slow.seconds)
        const where = path.join(out, sampleName(slow.binary, slow.test))
        process.stderr.write(
          count === 0
            ? `nextest-watch: ${slow.test} runs past ${slow.seconds} s, but no process of it was found to sample\n`
            : `nextest-watch: ${slow.test} runs past ${slow.seconds} s: samples its ${count} process(es) into ${where}\n`,
        )
        pending.push(done)
      }
    })
  }
  watch(child.stdout, process.stdout)
  watch(child.stderr, process.stderr)
  for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) {
    process.on(signal, () => child.kill(signal))
  }
  return new Promise(resolve => {
    child.on("error", error => {
      process.stderr.write(`nextest-watch: cannot run ${command[0]}: ${error.message}\n`)
      resolve(127)
    })
    child.on("close", (code, signal) => {
      const exit = code ?? 128 + (signal === null ? 0 : (constants.signals[signal] ?? 0))
      void Promise.all(pending).then(() => resolve(exit))
    })
  })
}

if (import.meta.url === `file://${process.argv[1]}`) {
  process.exitCode = await main(process.argv.slice(2))
}
