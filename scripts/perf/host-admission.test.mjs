import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { test } from "node:test"
import {
  RULES,
  TEST_TRACE,
  ceiling,
  exclusives,
  groupWaits,
  joinQueue,
  loadAndFailures,
  lowYieldsPlace,
  normalized,
  orderCheck,
  program,
  real,
  replay,
  report,
  trace,
  turnPlace,
  widths,
} from "./host-admission.mjs"

test("the normalized words of a command put commit ids and long numbers aside, not words or short numbers", () => {
  assert.equal(normalized("scripts/bench gate --base 593e5c6e5af097b2b4d69dd4ddca78ebb67111ee --out gate-out/kt"), "scripts/bench gate --base <rev> --out gate-out/kt")
  assert.equal(normalized("gate.sh 1a2b3c4 --arm=893f4a213 run-1795688269900"), "gate.sh <rev> --arm=<rev> run-<n>")
  assert.equal(normalized("cargo nextest run -p accio --cargo-profile test-fast"), "cargo nextest run -p accio --cargo-profile test-fast")
  assert.equal(normalized("deadbeefcafe 1234"), "deadbeefcafe 1234", "letters alone are no commit id, a short number stays")
})

test("the program of a command is its first word and subcommand, or the first command of a script of a shell", () => {
  assert.equal(program("scripts/bench gate --base 593e5c6e --out x"), "scripts/bench gate")
  assert.equal(program("cargo nextest run --workspace"), "cargo nextest")
  assert.equal(program("zsh -c T=$1; ./community/tools/bt.cmd //plugins/editor:$T --no-cache"), "./community/tools/bt.cmd")
  assert.equal(program("bash -lc 'pnpm e2e tests/a.spec.ts'"), "pnpm e2e")
  assert.equal(program("./gate.sh --base x"), "./gate.sh")
})

const entry = (name, group, more = {}) => ({ name, group, turnPasses: 0, shortPasses: 0, passedList: [], ...more })
const names = queue => queue.map(job => job.name).join(" ")
const FLAT = { order: "turns", budget: { mode: "flat", n: 8 } }

test("a run of the turns passes neither the head nor its own group, and goes ahead of the later rounds of others", () => {
  const queue = [entry("a0", "a"), entry("a1", "a"), entry("a2", "a")]
  assert.equal(joinQueue(queue, entry("b0", "b"), FLAT), 1)
  assert.equal(names(queue), "a0 b0 a1 a2")
  assert.deepEqual(
    queue.map(job => job.turnPasses),
    [0, 0, 1, 1],
    "it passes every run behind it",
  )
  joinQueue(queue, entry("b1", "b"), FLAT)
  assert.equal(names(queue), "a0 b0 a1 b1 a2", "its next run waits behind its first and a round of the others")
  const fifo = [entry("x", "x")]
  joinQueue(fifo, entry("y", "y"), FLAT)
  joinQueue(fifo, entry("z", "z"), FLAT)
  assert.equal(names(fifo), "x y z", "with one run per group the queue is first come first")
})

test("a flat budget stops the passes of a run at n, a budget by depth at n times its round", () => {
  const spent = [entry("a0", "a"), entry("a1", "a", { turnPasses: 8 }), entry("a2", "a", { turnPasses: 8 })]
  assert.equal(turnPlace(spent, "c", { mode: "flat", n: 8 }), 3, "behind the last spent run")
  assert.equal(turnPlace(spent, "c", { mode: "depth", n: 4 }), 3, "a2 of round 2 is spent at 8 of 4 x 2")
  assert.equal(turnPlace(spent, "c", { mode: "depth", n: 8 }), 2, "a2 of round 2 may be passed 16 times")
  assert.equal(turnPlace(spent, "c", { mode: "depth", n: 2 }), 3)
})

const YIELDS = { ...FLAT, lowYields: { budget: 8 } }
const low = (name, group, more = {}) => entry(name, group, { low: true, ...more })

test("a normal run steps back over the low runs of other groups directly before its place, never past the head, a spent low run, what is before it or a normal run", () => {
  const queue = [entry("h", "h"), low("a0", "a"), low("a1", "a")]
  assert.equal(joinQueue(queue, entry("b0", "b"), YIELDS), 1)
  assert.equal(names(queue), "h b0 a0 a1")
  assert.deepEqual(
    queue.map(job => job.turnPasses),
    [0, 0, 1, 1],
    "each low run it went ahead of counts a pass",
  )
  assert.equal(lowYieldsPlace([low("a0", "a"), low("a1", "a")], entry("b", "b"), YIELDS), 1, "a low head stays the head")
  assert.equal(lowYieldsPlace([entry("h", "h"), low("a0", "a", { turnPasses: 8 }), low("a1", "a")], entry("b", "b"), YIELDS), 2, "behind the spent low run, ahead of the next")
  assert.equal(lowYieldsPlace([entry("h", "h"), entry("c0", "c"), low("a0", "a", { turnPasses: 8 }), low("a1", "a")], entry("b", "b"), YIELDS), 3)
  assert.equal(
    lowYieldsPlace([entry("h", "h"), low("a0", "a", { turnPasses: 8 }), low("a1", "a")], entry("b", "b"), { ...FLAT, lowYields: { budget: 16 } }),
    1,
    "a larger budget keeps it passable",
  )
  assert.equal(lowYieldsPlace([entry("h", "h"), low("b0", "b"), low("a0", "a")], entry("b1", "b"), YIELDS), 2, "never ahead of a low run of its own group")
  assert.equal(
    lowYieldsPlace([entry("h", "h"), low("s", "a", { short: true }), entry("b0", "b"), entry("c0", "c")], entry("d0", "d"), YIELDS),
    4,
    "never ahead of a run that is not low behind a low run in the middle: d0 goes to the end",
  )
})

test("a low run joins behind every run that is not low, and among the low runs by the turns of today", () => {
  assert.equal(lowYieldsPlace([entry("h", "h"), entry("c0", "c"), low("a0", "a")], low("a1", "a"), YIELDS), 3)
  assert.equal(lowYieldsPlace([entry("h", "h"), low("a0", "a"), low("a1", "a")], low("d0", "d"), YIELDS), 2, "ahead of the second round of another low group")
  assert.equal(lowYieldsPlace([low("a0", "a")], low("a1", "a"), YIELDS), 1)
})

test("without low runs a run that is not low takes its place of today, by hand and on the real queue", () => {
  let seed = 7
  const next = n => {
    seed = (seed * 1103515245 + 12345) % 2147483648
    return seed % n
  }
  for (let i = 0; i < 2000; i++) {
    const queue = Array.from({ length: next(9) }, (_, k) => entry(`q${k}`, "abcd"[next(4)], { turnPasses: next(12) }))
    const group = "abcde"[next(5)]
    assert.equal(lowYieldsPlace(queue, entry("n", group), YIELDS), turnPlace(queue, group, FLAT.budget), names(queue))
  }
  const data = JSON.parse(readFileSync(TEST_TRACE, "utf8"))
  assert.deepEqual(orderCheck(data, { ...RULES.today, lowYields: { budget: 8 } }), orderCheck(data, RULES.today))
})

test("the trace keeps the priority that a heavy run waited with, and none for a line without one", () => {
  const heavy = (run, queue) => ({ run, repo: "/r", affinity: "c", command: "x", command_key: "k", heavy: true, started_ms: 1000, exit: 0, phases: [], queue })
  const { jobs } = trace([heavy("1", { place: 0, need: "cores", expected: 6, priority: "low" }), heavy("2", { place: 1, need: "cores", expected: 6 })])
  assert.deepEqual(
    jobs.map(job => job.priority),
    ["low", undefined],
  )
})

test("a run that supersedes one of its group takes its place and its passes; a short run passes runs that are not short", () => {
  const old = entry("a1", "a", { turnPasses: 3 })
  const passer = entry("b0", "b", { passedList: [old] })
  const queue = [entry("a0", "a"), passer, old, entry("c0", "c")]
  const next = entry("a1'", "a")
  assert.equal(joinQueue(queue, next, FLAT, { replaced: old, passers: [passer] }), 2)
  assert.equal(names(queue), "a0 b0 a1' c0")
  assert.equal(next.turnPasses, 3)
  assert.deepEqual(passer.passedList, [next], "the passes made of it name the new run")
  const short = entry("s", "s", { short: true })
  assert.equal(joinQueue(queue, short, FLAT), 0, "past every run passed less than 4 times")
  assert.deepEqual(
    queue.map(job => job.shortPasses),
    [0, 1, 1, 1, 1],
  )
  assert.equal(
    joinQueue([entry("e", "e", { exclusive: true }), entry("f", "f")], entry("t", "t", { short: true }), FLAT, { headDrains: true }),
    1,
    "never past an exclusive head in its drain",
  )
})

test("the order of today places the runs of the real queue as recorded better than first come first, and the replay of today stays near the real waits", () => {
  const data = JSON.parse(readFileSync(TEST_TRACE, "utf8"))
  const today = orderCheck(data, RULES.today)
  const fifo = orderCheck(data, RULES.fifo)
  assert.ok(today.exact >= fifo.exact + 10, `today ${today.exact} % exact against ${fifo.exact} %`)
  assert.ok(today.meanAbs < fifo.meanAbs, `today ±${today.meanAbs} against ±${fifo.meanAbs}`)
  const measured = real(data)
  const replayed = replay(data, RULES.today)
  // open-loop arrivals and processor sharing: the model of today waits about a third longer than the host did
  assert.ok(Math.abs(replayed.waitHours - measured.waitHours) <= 0.5 * measured.waitHours, `today ${replayed.waitHours} h against ${measured.waitHours} h`)
  assert.equal(replayed.largest.runs + replayed.rest.runs, data.jobs.length)
})

// a synthetic host of 20 cores: an accio group of two gates and a branch-deck run, one minute of each cause
const T0 = Date.parse("2026-12-01T00:00:00Z")
const MIN = 60_000
const DAY = 24 * 60 * MIN
const line = (run, more) => ({
  run,
  repo: "/Users/x/projects/accio",
  affinity: `checkout-${run}`,
  command: "scripts/bench gate --base 1a2b3c4d",
  command_key: "k",
  heavy: true,
  started_ms: T0,
  ended_ms: T0 + 30 * MIN,
  exit: 0,
  phases: [
    { name: "heavy", ms: 10 * MIN },
    { name: "command", ms: 20 * MIN },
  ],
  cores: { mean: 6, peak: 12, level: 10, cpu_ms: 7_200_000, wall_ms: 20 * MIN },
  ...more,
})
const LINES = [
  line("g1", { group: "accio-80", measure_as: "accio-typing-gate" }),
  line("g2", {
    group: "accio-80",
    measure_as: "accio-typing-gate",
    started_ms: T0 + 2 * DAY,
    ended_ms: T0 + 2 * DAY + 30 * MIN,
    exit: 1,
    cores: { mean: 12, peak: 16, level: 15, cpu_ms: 1, wall_ms: 1 },
  }),
  line("g3", { group: "accio-80", measure_as: "accio-typing-gate", exit: 255, refused: "superseded", phases: [{ name: "heavy", ms: 40 * MIN }], cores: undefined }),
  line("b1", { repo: "/Users/x/projects/branch-deck", command: "cargo nextest run --workspace", phases: [{ name: "heavy", ms: 50 * MIN }], exit: 130, cores: undefined }),
  line("x1", {
    exclusive: true,
    phases: [{ name: "heavy", ms: 5 * MIN }],
    queue: { place: 0, pending_ms: 6 * MIN, drain_ms: MIN },
    cores: undefined,
    exit: 255,
    refused: "withdrawn",
  }),
]
const holder = (run, counted, live) => ({ run, repo: "accio", command: "scripts/bench gate", counted, live, since_ms: T0 })
const MINUTES = [
  // free by use and by live: 20 − 9 = 11 ≥ 8; 20 − 2 − 7 = 11 ≥ 8; counted 14 leaves 4
  { at_ms: T0 + MIN, cores: 20, busy: 9, busy_most: 15, light: 1, outside: 2, holders: [holder("g1", 14, 7)], queue: 2, head: { need: 8 }, cause: "cores" },
  // free by neither: 20 − 18 = 2
  { at_ms: T0 + 2 * MIN, cores: 20, busy: 18, busy_most: 19, light: 0, outside: 3, holders: [holder("g1", 14, 13)], queue: 2, head: { need: 8 }, cause: "cores" },
  { at_ms: T0 + 3 * MIN, cores: 20, busy: 4, holders: [], queue: 1, head: { need: 20, exclusive: true }, cause: "pending" },
  { at_ms: T0 + 4 * MIN, cores: 20, busy: 4, holders: [], queue: 1, cause: "drain" },
  { at_ms: T0 + 5 * MIN, cores: 20, busy: 2, holders: [], queue: 0 },
]

test("the ceiling counts the minutes of the cause cores whose head would fit by the real use, by the class of the holder", () => {
  const result = ceiling(MINUTES, h => `accio ${h.run}`)
  assert.equal(result.minutes, 2)
  assert.equal(result.byBusy, 1)
  assert.equal(result.byBusyMost, 0)
  assert.equal(result.byLive, 1)
  assert.equal(result.byCounted, 0)
  assert.equal(result.slack, 4, "the mean of counted − live: (7 + 1) / 2")
  assert.deepEqual(result.classes, [{ class: "accio g1", minutes: 2, byBusy: 1, byLive: 1 }])
})

test("the report splits the measures at the change of the jobs, the waits by group and outcome, the exclusive minutes and the failures", () => {
  const [gate] = widths(LINES, T0 + DAY)
  assert.equal(gate.class, "accio accio-typing-gate")
  assert.deepEqual([gate.before.runs, gate.before.measure, gate.after.runs, gate.after.measure], [1, 10, 1, 15])
  assert.equal(gate.turnHours, 0.7)

  const groups = groupWaits(LINES)
  assert.equal(groups.largest.group, "accio-80")
  assert.deepEqual([groups.largest.runs, groups.largest.neverRan, groups.largest.outcomes], [3, 1, { superseded: 1 }])
  assert.equal(groups.largest.p50Minutes, 10)
  assert.equal(groups.largest.p90Minutes, 10, "of 10, 10, 40 the index floor(0.9 × 2) is the second")
  assert.deepEqual(groups.rest.outcomes, { cancelled: 1, withdrawn: 1 })

  const exclusive = exclusives(MINUTES, LINES)
  assert.deepEqual(exclusive.minutes, { holds: 0, drains: 1, headWaitsForHolders: 1, waitsForQuiet: 0 })
  assert.deepEqual([exclusive.runs, exclusive.ran, exclusive.pendingHours], [1, 0, 0.1])

  const failures = loadAndFailures(MINUTES, LINES)
  assert.deepEqual(failures.load, { minutes: 2, outside: 2.5, light: 0.5, busyBesideHolders: 3.5, idle: 6.5 })
  assert.deepEqual(failures.failures, [{ class: "accio accio-typing-gate", ran: 2, failed: 1, failedTurnHours: 0.3, failedWallMinutes: 20, passedWallMinutes: 20 }])

  const all = report(LINES, MINUTES, { days: 7, splitMs: T0 + DAY })
  assert.equal(all.heavyRuns, 5)
  assert.deepEqual(all.causes, { cores: 2, pending: 1, drain: 1, "holders only": 1 })
})
