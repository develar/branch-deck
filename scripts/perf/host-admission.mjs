// Replays the heavy runs of a host of brd-host under rules of the admission and of the order of the queue, so a change
// of `host_turn::admits` or `host_turn::turn_place` is judged by the runs it would have admitted, and reports what the
// history and the series of the turn of a host say of its heavy queue (docs/design/host-runs.md, "Heavy runs").
//
//   pnpm perf:host-admission trace <history.jsonl>... [--days N] > trace.json   an anonymized trace of the history of a host
//   pnpm perf:host-admission replay [trace.json] [--seeds N]   the waits of each rule (default: the trace of the tests),
//                                                         the mean of N replays of perturbed work
//   pnpm perf:host-admission replay-low [trace.json] [--seeds N]   the same for a low run that yields to other groups
//   pnpm perf:host-admission chain <history.jsonl>...     how many runs without a measure each link of the chain covers
//   pnpm perf:host-admission report <history.jsonl>... --series <turn-*.jsonl>... [--days 7] [--jobs-change <ISO time>]
//                                                         the numbers of the heavy queue of the last days, of the raw files
//
// The model: each heavy run arrives at its start with its CPU work and the rate of its command alone (its mean
// cores), and the running heavy runs and the runs that are not heavy share the cores by processor sharing. The rule
// "1.27" is the admission of brd-host 1.27: the head of the queue alone, a run without a measure takes the whole host
// and starts on a free turn only on a quiet host or after 15 min, a holder holds its measure for 10 min and then about
// its use of the last 5 min, a short run joins ahead, first come first, and a run waits at most 2 h. The rule "today"
// takes the need that each run had at its join (its measure, the assumed cores of a run without one), the turns of the
// groups with their budget of 8 (`host_turn::turn_place`), and no time limit of the wait. A run that never ran its
// command leaves the queue when it really left, unless a rule admits it before; then it runs the median work of its
// key. A run that superseded a waiting run of its group takes its place. The order inside a group by priority is not
// modelled; `replay-low` lets the low runs yield to the runs of other groups, low by the priority that the history
// keeps since the builds with that rule, else by an assumption (all or half of the runs of the largest group). The
// hours are a model: the rules are compared by their ranks.
import { createHash } from "node:crypto"
import { readFileSync } from "node:fs"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"

export const CORES = 20
const GRACE = 600
const LOAD_BOUND = 900
const SHORT_WALL = 120
const PASS_BUDGET = 4
const STEP = 30
const DAY_MS = 24 * 60 * 60 * 1000
const quiet = Math.max(1, CORES / 5)

const phase = (line, name) => (line.phases ?? []).filter(p => p.name === name).reduce((sum, p) => sum + p.ms, 0)
const hash = text => createHash("sha256").update(text).digest("hex").slice(0, 12)
const q = (sorted, p) => sorted[Math.floor(p * (sorted.length - 1))] ?? 0
const sortedOf = values => [...values].sort((a, b) => a - b)
const round1 = value => Math.round(value * 10) / 10

/** The words of a command line with commit ids and long numbers replaced */
export function normalized(command) {
  return command
    .split(/\s+/)
    .map(word => word.replace(/(^|[=:/@])(?=[0-9a-f]*[0-9])(?=[0-9a-f]*[a-f])[0-9a-f]{7,40}(?=$|[^0-9a-z])/gi, "$1<rev>").replace(/\d{5,}/g, "<n>"))
    .join(" ")
}

/** The program of a command line: its first word and subcommand, the first command of a script of `sh -c` */
export function program(command) {
  let words = command.split(/\s+/).filter(Boolean)
  const shell = words[0]?.replace(/^.*\//, "")
  if (["sh", "bash", "zsh"].includes(shell)) {
    const c = words.findIndex(word => /^-[a-z]*c$/.test(word))
    if (c >= 0) {
      words = words.slice(c + 1).map(word => word.replace(/^['"]/, ""))
    }
  }
  words = words.filter(word => !/^[A-Za-z_][A-Za-z0-9_]*=/.test(word) && !["env", "nice", "time", "exec", "nohup"].includes(word))
  const [first, second] = words
  return [first?.replace(/[;'"]+$/, ""), second && !second.startsWith("-") && !/[$'";|&]/.test(second) ? second : ""].join(" ").trim()
}

/** The group of a run in the heavy queue, as `host_turn::group_key` takes it: its `--group`, else its affinity, else the run */
export const groupKey = line => line.group || line.affinity || line.run

/** The lines of the last `days` days of `lines`, by their start; all of them without `days` */
export function lastDays(lines, days, at = line => line.started_ms) {
  if (!days || lines.length === 0) {
    return lines
  }
  const end = lines.reduce((most, line) => Math.max(most, at(line)), 0)
  return lines.filter(line => at(line) >= end - days * DAY_MS)
}

/** The anonymized trace of history lines: the heavy runs and the background of the runs that are not heavy */
export function trace(lines) {
  const start = Math.min(...lines.map(line => line.started_ms))
  const jobs = []
  const light = []
  for (const line of lines) {
    const command = phase(line, "command")
    const cores = line.cores
    const arrive = (line.started_ms - start) / 1000
    if (!line.heavy) {
      if (cores && command > 0) {
        const at = arrive + (line.phases ?? []).filter(p => p.name !== "command").reduce((sum, p) => sum + p.ms, 0) / 1000
        light.push([Math.round(at), Math.round(at + command / 1000), cores.mean])
      }
      continue
    }
    const ran = Boolean(cores && command > 0)
    const queue = line.queue ?? {}
    const job = {
      arrive: Math.round(arrive),
      ran,
      wait: Math.round((phase(line, "heavy") + phase(line, "exclusive")) / 1000),
      cpu: ran ? Math.round(cores.cpu_ms / 1000) : 0,
      rate: ran ? Math.max(cores.mean, 0.2) : 0,
      wall: ran ? Math.round(command / 1000) : 0,
      level: ran ? Math.max(cores.level ?? 0, cores.mean) : 0,
      exclusive: Boolean(line.exclusive),
      passed: line.exit === 0,
      // the measure of the run at its join, as the queue saw it; null without one
      seen: queue.need === "cores" ? queue.expected : queue.need === "unmeasured" || queue.need === "measured" || queue.need === "exclusive" ? null : undefined,
      keys: [hash(line.repo + line.command_key), hash(line.repo + normalized(line.command)), hash(line.repo + program(line.command))],
      group: hash(groupKey(line)),
    }
    // the cores that the host assumed of a run without a measure, the real place at its join, a short run of the queue
    if (queue.need === "assumed") {
      job.assumed = queue.expected
    }
    if (queue.place != null) {
      job.place = queue.place
    }
    if (queue.short_ms != null) {
      job.short = true
    }
    if (line.refused === "superseded") {
      job.superseded = true
    }
    // the priority it waited with, of a build that records it (none: normal, or a build before it)
    if (queue.priority != null) {
      job.priority = queue.priority
    }
    jobs.push(job)
  }
  jobs.sort((a, b) => a.arrive - b.arrive)
  return { cores: CORES, jobs, light }
}

/** The measures of each run by the runs of its keys that ended before it: `[exact, normalized, program]` */
function priors(jobs) {
  const ended = jobs
    .filter(job => job.ran)
    .map(job => ({ job, end: job.arrive + job.wait + job.wall }))
    .sort((a, b) => a.end - b.end)
  const p80 = values => (values.length ? sortedOf(values)[Math.floor(0.8 * (values.length - 1))] : null)
  for (const job of jobs) {
    const before = ended.filter(e => e.end < job.arrive)
    job.measures = [0, 1, 2].map(k =>
      p80(
        before
          .filter(e => e.job.keys[k] === job.keys[k])
          .slice(-5)
          .map(e => e.job.level),
      ),
    )
    const walls = before
      .filter(e => e.job.keys[0] === job.keys[0] && e.job.passed && e.job.wall >= 10)
      .slice(-5)
      .map(e => e.job.wall)
    job.shortWall = walls.length >= 3 ? p80(walls) : null
  }
  const median = new Map()
  for (const k of new Set(jobs.map(job => job.keys[0]))) {
    const ran = jobs.filter(job => job.ran && job.keys[0] === k).sort((a, b) => a.cpu - b.cpu)
    if (ran.length) {
      median.set(k, ran[Math.floor(ran.length / 2)])
    }
  }
  for (const job of jobs) {
    if (!job.ran) {
      const kin = median.get(job.keys[0])
      Object.assign(job, kin ? { cpu: kin.cpu, rate: kin.rate, wall: kin.wall } : { cpu: 360 * 6, rate: 6, wall: 360 })
    }
  }
}

/**
 * The rules of an admission and of the order: `recorded` the need of each run as it joined (else the measures of
 * `chain`: 1 the exact key, 3 with the normalized key and the program), `assumed` the cores of a run without a measure
 * (null: the whole host), `factor` the overcommit, `usage` whether a run past the cores needs room by the use of the
 * host too, `timeout` the longest wait in seconds (null: none), `order` "fifo" or "turns" (`host_turn::turn_place`), and
 * `budget` of the turns: `flat` a run is passed by at most `n` runs of the turns, `depth` by at most `n * max(round, 1)`
 * with `round` the runs of its group before it
 */
const TODAY = { recorded: true, chain: 3, assumed: 10, factor: 1, timeout: null, order: "turns" }
export const RULES = {
  1.27: { chain: 1, assumed: null, factor: 1, timeout: 7200, order: "fifo" },
  today: { ...TODAY, budget: { mode: "flat", n: 8 } },
  "depth 8": { ...TODAY, budget: { mode: "depth", n: 8 } },
  "depth 4": { ...TODAY, budget: { mode: "depth", n: 4 } },
  "depth 2": { ...TODAY, budget: { mode: "depth", n: 2 } },
  fifo: { ...TODAY, order: "fifo" },
}

/**
 * The rules of a low run that yields to other groups (`lowYieldsPlace`), each with all the runs of the largest group
 * low and with a random half of them: today, and the yields with a budget of 8, 16, 32 passes and none
 */
export const LOW_RULES = Object.fromEntries(
  [1, 0.5].flatMap(share => {
    const of = share < 1 ? ", half low (no order inside a group)" : ""
    return [
      [`today${of}`, { ...RULES.today, lowShare: share }],
      ...[8, 16, 32, Infinity].map(budget => [`low yields ${budget === Infinity ? "unbounded" : budget}${of}`, { ...RULES.today, lowShare: share, lowYields: { budget } }]),
    ]
  }),
)

/**
 * The place of a new run of the turns of `group` in `queue`, as `host_turn::turn_place` gives it under `budget`, with
 * `isHead` the entry that no run passes (the head of the queue)
 */
export function turnPlace(queue, group, budget, isHead = (_, position) => position === 0) {
  const own = queue.filter(entry => entry.group === group).length
  const before = new Map()
  const rounds = []
  let from = 0
  queue.forEach((entry, position) => {
    const round = before.get(entry.group) ?? 0
    rounds.push(round)
    before.set(entry.group, round + 1)
    const limit = budget.mode === "depth" ? budget.n * Math.max(round, 1) : budget.n
    if (isHead(entry, position) || entry.group === group || (entry.turnPasses ?? 0) >= limit) {
      from = position + 1
    }
  })
  const at = rounds.slice(from).findIndex(round => round > own)
  return at < 0 ? queue.length : from + at
}

/**
 * The place of a new run of the turns in `queue` when a run of the priority low yields to the runs of other groups, as
 * `host_turn::turn_place` gives it (`rule.lowYields`): the place of today (the floors, the rounds and `own` over every
 * entry), where a low run also does not pass a run that is not low; then a run that is not low steps back while the
 * entry directly before its place is a low run that may still be passed (fewer passes than `lowYields.budget`) and is
 * at or behind the last floor. So it never passes a run that is not low behind a low run in the middle of the queue.
 * Without low runs a run that is not low takes the place of today, and a low run goes to the end
 */
export function lowYieldsPlace(queue, job, rule) {
  const spent = entry => (entry.turnPasses ?? 0) >= (entry.low ? rule.lowYields.budget : rule.budget.n)
  const own = queue.filter(entry => entry.group === job.group).length
  const before = new Map()
  const rounds = []
  let from = 0
  queue.forEach((entry, position) => {
    const round = before.get(entry.group) ?? 0
    rounds.push(round)
    before.set(entry.group, round + 1)
    if (position === 0 || entry.group === job.group || spent(entry) || (job.low && !entry.low)) {
      from = position + 1
    }
  })
  const first = rounds.slice(from).findIndex(round => round > own)
  let at = first < 0 ? queue.length : from + first
  while (!job.low && at > from && queue[at - 1].low && !spent(queue[at - 1])) {
    at--
  }
  return at
}

/**
 * Puts `job` into `queue` by `rule`, as `host_turn::join_queue` does, and returns its place: a run that supersedes
 * `replaced` of its group takes its place and its passes; a short run passes the runs that are not short and were
 * passed less than 4 times, but an exclusive head in its drain (`headDrains`); a run of the turns joins at
 * [`turnPlace`] and passes every run behind it; else at the end. Each job keeps `turnPasses`, the runs of the turns
 * ahead of it that wait or took the turn, `passedList` the runs it went ahead of, and `shortPasses`
 */
export function joinQueue(queue, job, rule, { replaced, headDrains = false, passers = [] } = {}) {
  job.turnPasses = 0
  job.shortPasses = 0
  job.passedList = []
  let end = queue.length
  if (replaced) {
    end = queue.indexOf(replaced)
    queue.splice(end, 1)
    job.turnPasses = replaced.turnPasses
    job.shortPasses = replaced.shortPasses
    job.passedList = replaced.passedList
    for (const passer of passers) {
      passer.passedList = passer.passedList.map(passed => (passed === replaced ? job : passed))
    }
  }
  let at = end
  if (job.short) {
    while (at > 0 && !queue[at - 1].short && queue[at - 1].shortPasses < PASS_BUDGET && !(at === 1 && queue[0].exclusive && headDrains)) {
      at--
    }
    for (const entry of queue.slice(at, end)) {
      entry.shortPasses++
    }
  } else if (!replaced && rule.order === "turns") {
    at = rule.lowYields ? lowYieldsPlace(queue, job, rule) : turnPlace(queue, job.group, rule.budget)
    job.passedList = queue.slice(at)
    for (const entry of job.passedList) {
      entry.turnPasses++
    }
    if (job.passedList.length) {
      passers.push(job)
    }
  }
  queue.splice(at, 0, job)
  return at
}

/** `job` left the queue: without the turn its passes of others count no more */
function leaveQueue(queue, job, took) {
  queue.splice(queue.indexOf(job), 1)
  if (!took) {
    for (const entry of job.passedList ?? []) {
      entry.turnPasses--
    }
  }
}

/** The waiting run of the group of `job` that it supersedes: of the history a run refused `superseded` as it joined */
const replacedBy = (queue, job) => queue.find(entry => entry.superseded && entry.group === job.group && Math.abs(entry.arrive + entry.wait - job.arrive) <= 2)

/** The group with the most heavy runs of a trace */
export const largestGroup = jobs => {
  const counts = new Map()
  for (const job of jobs) {
    counts.set(job.group, (counts.get(job.group) ?? 0) + 1)
  }
  return [...counts].sort((a, b) => b[1] - a[1])[0]?.[0]
}

/** The waits of runs `{wait, ran}`: hours, p50 and p90 in minutes, the runs that never ran their command */
function waitsOf(results) {
  const waits = sortedOf(results.map(r => r.wait))
  const ran = sortedOf(results.filter(r => r.ran).map(r => r.wait))
  return {
    runs: results.length,
    waitHours: Math.round(waits.reduce((a, b) => a + b, 0) / 3600),
    p50Minutes: Math.round(q(waits, 0.5) / 60),
    p90Minutes: Math.round(q(waits, 0.9) / 60),
    ranP50Minutes: Math.round(q(ran, 0.5) / 60),
    ranP90Minutes: Math.round(q(ran, 0.9) / 60),
    neverRan: results.length - ran.length,
  }
}

/** A generator of numbers in [0, 1) of `seed` (mulberry32), so a perturbed replay is the same on every run */
function random(seed) {
  let a = seed >>> 0
  return () => {
    a = (a + 0x6d2b79f5) >>> 0
    let t = Math.imul(a ^ (a >>> 15), 1 | a)
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

/** How well modelled places match the recorded `queue.place`: the share of exact ones and the mean absolute difference */
function placesOf(pairs) {
  const known = pairs.filter(([, real]) => real != null)
  return {
    runs: known.length,
    exact: known.length ? Math.round((100 * known.filter(([model, real]) => model === real).length) / known.length) : 0,
    meanAbs: known.length ? round1(known.reduce((sum, [model, real]) => sum + Math.abs(model - real), 0) / known.length) : 0,
  }
}

/**
 * The waits of the runs of `data` under `rule`; with `seed` the work of each run is perturbed by up to ±`spread`
 * (its CPU and its wall alike), so the spread of the waits over seeds tells a difference of rules from the luck of the
 * packing of one replay
 */
export function replay(data, rule, { seed = 0, spread = 0.1 } = {}) {
  const next01 = seed ? random(seed) : null
  const jobs = data.jobs.map(job => {
    const scale = next01 ? 1 + spread * (2 * next01() - 1) : 1
    return { ...job, cpu: job.cpu * scale, wall: job.wall * scale }
  })
  priors(jobs)
  const largest = largestGroup(jobs)
  markLow(jobs, largest, rule.lowShare ?? 0, seed)
  const measured = job => {
    if (job.seen !== undefined && rule.chain === 1) {
      return job.seen
    }
    return job.measures.slice(0, rule.chain).find(m => m != null) ?? job.seen ?? null
  }
  const background = t => data.light.reduce((sum, [s, e, m]) => (s <= t && t < e ? sum + m : sum), 0)
  const timeout = rule.timeout ?? Infinity
  const queue = []
  const passers = []
  const running = new Map()
  const out = new Map()
  const window = []
  let t = jobs[0].arrive
  let next = 0
  const reserve = job => {
    if (job.exclusive) {
      return { whole: true, exclusive: true }
    }
    if (rule.recorded && job.assumed != null) {
      return { cores: job.assumed, assumed: true }
    }
    const m = rule.recorded && job.seen !== undefined ? job.seen : measured(job)
    if (m != null && m < CORES) {
      return { cores: m }
    }
    if (m == null && rule.assumed != null) {
      return { cores: rule.assumed, assumed: true }
    }
    return { whole: true }
  }
  const held = job => {
    const r = job.reserve
    if (r.whole && t - job.start < GRACE) {
      return CORES
    }
    if (r.assumed) {
      return Math.max(r.cores, job.most)
    }
    if (t - job.start < GRACE) {
      return Math.max(r.cores, job.live)
    }
    return Math.max(1.3 * job.rate * job.slow, job.live)
  }
  const admits = job => {
    const r = job.reserve
    const outside = background(t)
    const holders = [...running.values()]
    const waitedOut = t - job.arrive >= LOAD_BOUND
    if (r.exclusive) {
      return holders.length === 0 && outside <= quiet
    }
    if (holders.length === 0) {
      return waitedOut || outside <= quiet || (!r.whole && outside + r.cores <= CORES)
    }
    if (r.whole || holders.some(h => h.reserve.whole && t - h.start < GRACE)) {
      return false
    }
    const sum = holders.reduce((s, h) => s + held(h), 0) + outside + r.cores
    if (sum <= CORES) {
      return true
    }
    if (rule.factor <= 1 || r.assumed || holders.some(h => h.reserve.assumed)) {
      return false
    }
    const busy = Math.max(0, ...window.filter(([at]) => at > t - 300).map(([, b]) => b))
    return sum <= CORES * rule.factor && (!rule.usage || busy + r.cores <= CORES)
  }
  while (next < jobs.length || queue.length || running.size) {
    while (queue.length && admits(queue[0])) {
      const job = queue[0]
      leaveQueue(queue, job, true)
      Object.assign(job, { start: t, left: job.cpu, most: 0, live: 0, slow: 1 })
      running.set(job, job)
      Object.assign(out.get(job), { wait: t - job.arrive, ran: true })
    }
    const outside = background(t)
    const demand = [...running.values()].reduce((s, j) => s + j.rate, 0)
    const factor = demand + outside > CORES ? CORES / (demand + outside) : 1
    window.push([t, demand * factor + Math.min(outside, CORES)])
    if (window.length > 40) {
      window.shift()
    }
    for (const job of running.values()) {
      job.live = job.rate * factor
      job.most = Math.max(job.most, job.live)
      job.slow = factor
    }
    const ends = [...running.values()].map(j => j.left / (j.rate * factor))
    const dt = Math.max(1, Math.min(STEP, ...ends, next < jobs.length ? jobs[next].arrive - t : STEP))
    for (const job of running.values()) {
      job.left -= job.rate * factor * dt
    }
    t += dt
    for (const job of running.values()) {
      if (job.left <= 1e-6) {
        running.delete(job)
        out.get(job).stretch = (t - job.start) / Math.max(job.wall, 1)
      }
    }
    while (next < jobs.length && jobs[next].arrive <= t) {
      const job = jobs[next++]
      job.reserve = reserve(job)
      if (job.place === undefined) {
        // a trace of a build before the marks of the queue: short by the walls of its key
        job.short = job.shortWall != null && job.shortWall <= SHORT_WALL && !job.reserve.whole
      }
      const replaced = replacedBy(queue, job)
      if (replaced) {
        Object.assign(out.get(replaced), { wait: t - replaced.arrive, ran: false })
      }
      const at = joinQueue(queue, job, rule, { replaced, passers, headDrains: running.size === 0 })
      out.set(job, { job, place: at })
    }
    for (let i = queue.length - 1; i >= 0; i--) {
      const job = queue[i]
      const gone = !job.ran && t >= job.arrive + job.wait
      if (gone || t - job.arrive >= timeout) {
        leaveQueue(queue, job, false)
        Object.assign(out.get(job), { wait: t - job.arrive, ran: false })
      }
    }
  }
  const results = [...out.values()]
  const stretch = sortedOf(results.filter(r => r.stretch).map(r => r.stretch))
  const total = waitsOf(results)
  delete total.runs
  return {
    ...total,
    stretchP90: Math.round(q(stretch, 0.9) * 100) / 100,
    largest: waitsOf(results.filter(r => r.job.group === largest)),
    rest: waitsOf(results.filter(r => r.job.group !== largest)),
    low: lowWaitsOf(results.filter(r => r.job.low)),
    place: placesOf(results.map(r => [r.place, r.job.place])),
  }
}

/**
 * Marks the runs of the priority low: by the priority that the history keeps (`queue.priority`, from builds with the
 * yield of low runs), else by an assumption of the model, `share` of the runs of the group `largest` (all at 1, else a
 * random part by `seed`), the other runs normal
 */
function markLow(jobs, largest, share, seed) {
  const next01 = random(seed * 7919 + 17)
  for (const job of jobs) {
    const assumed = share > 0 && job.group === largest && (share >= 1 || next01() < share)
    job.low = job.priority ? job.priority === "low" : assumed
  }
}

/** The waits of the low runs: p50, p90 and the most of the ones that ran, in minutes, and the runs that waited past 2 h and 4 h */
function lowWaitsOf(results) {
  const ran = sortedOf(results.filter(r => r.ran).map(r => r.wait))
  return {
    runs: results.length,
    ranP50Minutes: Math.round(q(ran, 0.5) / 60),
    ranP90Minutes: Math.round(q(ran, 0.9) / 60),
    ranMaxMinutes: Math.round((ran.at(-1) ?? 0) / 60),
    over2h: results.filter(r => r.wait > 7200).length,
    over4h: results.filter(r => r.wait > 14400).length,
    neverRan: results.length - ran.length,
  }
}

/**
 * The places that `rule` gives the runs of a trace with the real queue: each run joins at its arrival the runs that
 * really waited then, in the order that the rule gave them, and leaves when it really left; a run that left with its
 * command took the turn. So only the order is modelled, and the places compare with the recorded `queue.place`
 */
export function orderCheck(data, rule) {
  const jobs = data.jobs.map(job => ({ ...job }))
  const queue = []
  const passers = []
  const pairs = []
  for (const job of jobs) {
    const replaced = replacedBy(queue, job)
    // the runs that left by now, taken apart from the queue that each leave changes
    const left = queue.filter(entry => entry !== replaced && entry.arrive + entry.wait <= job.arrive)
    for (const entry of left) {
      leaveQueue(queue, entry, entry.ran)
    }
    pairs.push([joinQueue(queue, job, rule, { replaced, passers }), job.place])
    if (job.wait === 0) {
      leaveQueue(queue, job, job.ran)
    }
  }
  return placesOf(pairs)
}

/** The real waits of the trace, as the rule of today was measured */
export function real(data) {
  const largest = largestGroup(data.jobs)
  const total = waitsOf(data.jobs)
  delete total.runs
  return {
    ...total,
    largest: waitsOf(data.jobs.filter(job => job.group === largest)),
    rest: waitsOf(data.jobs.filter(job => job.group !== largest)),
  }
}

function chain(lines) {
  const data = trace(lines)
  const jobs = data.jobs.map(job => ({ ...job }))
  priors(jobs)
  const unmeasured = jobs.filter(job => !job.exclusive && job.measures[0] == null && job.seen == null)
  const byNorm = unmeasured.filter(job => job.measures[1] != null).length
  const byProgram = unmeasured.filter(job => job.measures[1] == null && job.measures[2] != null).length
  console.log(`${jobs.length} heavy runs, ${unmeasured.length} without a measure of their key`)
  console.log(`  the normalized key gives ${byNorm} a measure (${Math.round((100 * byNorm) / unmeasured.length)} %)`)
  console.log(`  the program gives ${byProgram} more (${Math.round((100 * byProgram) / unmeasured.length)} %)`)
}

// The report of the raw files of a host: history lines (`host_history::HistoryLine`) and minutes of the series of the
// turn (`host_series::TurnMinute`). Each function is pure; `report` gathers them and `reportText` prints them.

const repoName = repo => (repo ?? "").replace(/\/+$/, "").replace(/^.*\//, "")
/** The class of a run: its repository and its `--measure-as`, else the program of its command */
export const classOf = line => `${repoName(line.repo)} ${line.measure_as ?? program(line.command ?? "")}`.trim()
const ranCommand = line => (line.phases ?? []).some(p => p.name === "command")
const interrupted = line => line.cancelled || line.exit === 130
/** The command ran and exited with a code other than 0 and that of a cancel (`HistoryLine::failed`) */
const failed = line => ranCommand(line) && !interrupted(line) && line.refused == null && line.exit !== 0
const succeeded = line => ranCommand(line) && line.refused == null && line.exit === 0
/** Why a run never ran its command: its refusal, else lost, cancelled or other */
const outcomeOf = line => line.refused ?? (line.lost ? "lost" : interrupted(line) ? "cancelled" : "other")
const heavyWaitMs = line => phase(line, "heavy") + phase(line, "exclusive")
const hours = ms => round1(ms / 3_600_000)
const median = values => q(sortedOf(values), 0.5)
const p80Of5 = values => (values.length ? q(sortedOf(values.slice(-5)), 0.8) : null)
const sum = values => values.reduce((a, b) => a + b, 0)

/**
 * 1. The ceiling of a holder count by profile: of the minutes whose cause is "cores", those in which the host had at
 * least the need of the waiting head free by its real use. `byBusy`: `cores − busy ≥ head.need` (`busy` the mean of
 * the samples of the minute), `byBusyMost` the same with `busy_most`; `byLive`: `cores − (outside ?? light) − Σ (live ??
 * counted) ≥ head.need` over the holders; `byCounted` the same with `counted`, what the admission saw (≈ 0 by the cause,
 * with `outside` of the minute's last sample). A minute's class is the class of its holder of the most `counted`
 */
export function ceiling(minutes, classOfRun) {
  const rows = new Map()
  const totals = { minutes: 0, byBusy: 0, byBusyMost: 0, byLive: 0, byCounted: 0, sampled: 0, slack: 0 }
  for (const minute of minutes) {
    if (minute.cause !== "cores" || !minute.head) {
      continue
    }
    const need = minute.head.need
    const holders = minute.holders ?? []
    const outside = minute.outside ?? minute.light ?? 0
    const counted = sum(holders.map(h => h.counted))
    const live = sum(holders.map(h => h.live ?? h.counted))
    const main = [...holders].sort((a, b) => b.counted - a.counted)[0]
    const name = main ? classOfRun(main) : "(no holder)"
    const row = rows.get(name) ?? { class: name, minutes: 0, byBusy: 0, byLive: 0 }
    rows.set(name, row)
    totals.minutes++
    row.minutes++
    totals.slack += counted - live
    if (minute.busy != null) {
      totals.sampled++
      if (minute.cores - minute.busy >= need) {
        totals.byBusy++
        row.byBusy++
      }
      if (minute.cores - (minute.busy_most ?? minute.busy) >= need) {
        totals.byBusyMost++
      }
    }
    if (minute.cores - outside - live >= need) {
      totals.byLive++
      row.byLive++
    }
    if (minute.cores - outside - counted >= need) {
      totals.byCounted++
    }
  }
  totals.slack = totals.minutes ? round1(totals.slack / totals.minutes) : 0
  return { ...totals, classes: [...rows.values()].sort((a, b) => b.minutes - a.minutes) }
}

/**
 * 2. Which commands honour the job variables: of the classes with the most turn time (the command wall of their heavy
 * runs), before and after `splitMs` (when `branchdeck.hostJobs` changed), the measure as the host takes it (the 80th
 * percentile of `max(level, mean)` of the last 5 runs of the period), the median of it over the period, the mean cores
 * and the median command wall of the passed runs
 */
export function widths(lines, splitMs, top = 12) {
  const byClass = new Map()
  for (const line of lines.filter(line => line.heavy && ranCommand(line) && line.cores)) {
    const list = byClass.get(classOf(line)) ?? []
    list.push(line)
    byClass.set(classOf(line), list)
  }
  const period = list => ({
    runs: list.length,
    measure: p80Of5(list.map(line => Math.max(line.cores.level ?? 0, line.cores.mean))),
    medianLevel: list.length ? median(list.map(line => Math.max(line.cores.level ?? 0, line.cores.mean))) : null,
    mean: list.length ? round1(median(list.map(line => line.cores.mean))) : null,
    wallMinutes: list.some(succeeded) ? round1(median(list.filter(succeeded).map(line => phase(line, "command"))) / 60_000) : null,
  })
  return [...byClass]
    .map(([name, list]) => {
      list.sort((a, b) => a.started_ms - b.started_ms)
      return {
        class: name,
        turnHours: hours(sum(list.map(line => phase(line, "command")))),
        before: period(list.filter(line => line.started_ms < splitMs)),
        after: period(list.filter(line => line.started_ms >= splitMs)),
      }
    })
    .sort((a, b) => b.turnHours - a.turnHours)
    .slice(0, top)
}

/**
 * 3. The waits of the heavy runs by group (`groupKey`), in absolute terms: per run the wait of its phases `heavy` and
 * `exclusive`; the runs that never ran their command by outcome (`outcomeOf`) and their wait; for the group of the most
 * heavy runs, for the rest, and for the groups of the most wait
 */
export function groupWaits(lines, top = 10) {
  const heavy = lines.filter(line => line.heavy)
  const stats = list => {
    const waits = sortedOf(list.map(heavyWaitMs))
    const never = list.filter(line => !ranCommand(line))
    const outcomes = {}
    for (const line of never) {
      outcomes[outcomeOf(line)] = (outcomes[outcomeOf(line)] ?? 0) + 1
    }
    return {
      runs: list.length,
      waitHours: hours(sum(waits)),
      p50Minutes: Math.round(q(waits, 0.5) / 60_000),
      p90Minutes: Math.round(q(waits, 0.9) / 60_000),
      neverRan: never.length,
      neverRanWaitHours: hours(sum(never.map(heavyWaitMs))),
      outcomes,
    }
  }
  const byGroup = new Map()
  for (const line of heavy) {
    const list = byGroup.get(groupKey(line)) ?? []
    list.push(line)
    byGroup.set(groupKey(line), list)
  }
  const groups = [...byGroup].map(([group, list]) => ({ group, repo: repoName(list[0].repo), ...stats(list) }))
  const largest = [...groups].sort((a, b) => b.runs - a.runs)[0]
  return {
    all: stats(heavy),
    largest,
    rest: stats(heavy.filter(line => groupKey(line) !== largest?.group)),
    top: groups.sort((a, b) => b.waitHours - a.waitHours).slice(0, top),
  }
}

/** The minutes of a series by cause (`TurnMinute.cause`; none: no run waits, or the one that can start fits) */
export function causes(minutes) {
  const counts = {}
  for (const minute of minutes) {
    const cause = minute.cause ?? (minute.queue > 0 ? "fits" : "holders only")
    counts[cause] = (counts[cause] ?? 0) + 1
  }
  return counts
}

/**
 * 4. The exclusive runs: the minutes of the causes `exclusive` (one holds), `drain` (the head drains), `pending` (the
 * head waits for the holders before its drain) and `quiet` (its drain ended, it waits for a quiet host); the runs, their
 * wait, its parts `pending_ms` and `drain_ms` of `queue`, and their command wall
 */
export function exclusives(minutes, lines) {
  const counts = causes(minutes)
  const runs = lines.filter(line => line.heavy && line.exclusive)
  return {
    minutes: { holds: counts.exclusive ?? 0, drains: counts.drain ?? 0, headWaitsForHolders: counts.pending ?? 0, waitsForQuiet: counts.quiet ?? 0 },
    runs: runs.length,
    ran: runs.filter(ranCommand).length,
    waitHours: hours(sum(runs.map(heavyWaitMs))),
    pendingHours: hours(sum(runs.map(line => line.queue?.pending_ms ?? 0))),
    drainHours: hours(sum(runs.map(line => line.queue?.drain_ms ?? 0))),
    commandHours: hours(sum(runs.map(line => phase(line, "command")))),
  }
}

/**
 * 5. The load outside the heavy runs in the minutes of the cause "cores": the mean of `outside` (as the admission
 * counts it), of `light` (the live cores of the runs that are not heavy) and of `busy − Σ live` (what the samples saw
 * beside the holders); and the turn time (the command wall of the heavy runs) of the failed runs by class, with the
 * median command wall of the failed against the passed
 */
export function loadAndFailures(minutes, lines, top = 10) {
  const cores = minutes.filter(minute => minute.cause === "cores")
  const mean = values => (values.length ? round1(sum(values) / values.length) : null)
  const heavy = lines.filter(line => line.heavy && ranCommand(line))
  const byClass = new Map()
  for (const line of heavy) {
    const list = byClass.get(classOf(line)) ?? []
    list.push(line)
    byClass.set(classOf(line), list)
  }
  const wall = list => (list.length ? round1(median(list.map(line => phase(line, "command"))) / 60_000) : null)
  return {
    load: {
      minutes: cores.length,
      outside: mean(cores.filter(m => m.outside != null).map(m => m.outside)),
      light: mean(cores.map(m => m.light ?? 0)),
      busyBesideHolders: mean(cores.filter(m => m.busy != null).map(m => Math.max(0, m.busy - sum((m.holders ?? []).map(h => h.live ?? 0))))),
      idle: mean(cores.filter(m => m.busy != null).map(m => m.cores - m.busy)),
    },
    turnHours: hours(sum(heavy.map(line => phase(line, "command")))),
    failedTurnHours: hours(sum(heavy.filter(failed).map(line => phase(line, "command")))),
    failures: [...byClass]
      .map(([name, list]) => ({
        class: name,
        ran: list.length,
        failed: list.filter(failed).length,
        failedTurnHours: hours(sum(list.filter(failed).map(line => phase(line, "command")))),
        failedWallMinutes: wall(list.filter(failed)),
        passedWallMinutes: wall(list.filter(succeeded)),
      }))
      .filter(row => row.failed > 0)
      .sort((a, b) => b.failedTurnHours - a.failedTurnHours)
      .slice(0, top),
  }
}

/** The report of the last `days` days of history lines and minutes of the series, with `splitMs` the change of the jobs */
export function report(lines, minutes, { days = 7, splitMs }) {
  const end = Math.max(...lines.map(line => line.ended_ms ?? line.started_ms), ...minutes.map(minute => minute.at_ms))
  const start = end - days * DAY_MS
  const window = lines.filter(line => (line.ended_ms ?? line.started_ms) >= start && line.started_ms <= end)
  const series = minutes.filter(minute => minute.at_ms >= start)
  const byRun = new Map(lines.map(line => [line.run, line]))
  const classOfRun = holder => {
    const line = byRun.get(holder.run)
    return line ? classOf(line) : `${holder.repo} ${holder.measure_as ?? program(holder.command ?? "")}`
  }
  const heavy = window.filter(line => line.heavy)
  return {
    from: new Date(start).toISOString(),
    to: new Date(end).toISOString(),
    days,
    perWeek: 7 / days,
    heavyRuns: heavy.length,
    waitHours: hours(sum(heavy.map(heavyWaitMs))),
    commandHours: hours(sum(heavy.map(line => phase(line, "command")))),
    seriesMinutes: series.length,
    causes: causes(series),
    ceiling: ceiling(series, classOfRun),
    widths: widths(window, splitMs),
    split: new Date(splitMs).toISOString(),
    groups: groupWaits(window),
    exclusive: exclusives(series, window),
    failures: loadAndFailures(series, window),
  }
}

/** Plain text columns of `rows`, `columns` as `[title, row => value]` */
function table(rows, columns) {
  const cells = [columns.map(([title]) => title), ...rows.map(row => columns.map(([, value]) => String(value(row) ?? "-")))]
  const widthsOf = columns.map((_, c) => Math.max(...cells.map(line => line[c].length)))
  return cells.map(line => line.map((cell, c) => (c === 0 ? cell.padEnd(widthsOf[c]) : cell.padStart(widthsOf[c]))).join("  ")).join("\n")
}

export function reportText(r) {
  const perWeek = minutes => round1(((minutes / 60) * 7) / r.days)
  const share = (part, whole) => (whole ? `${Math.round((100 * part) / whole)} %` : "-")
  const c = r.ceiling
  const out = []
  out.push(`${r.from} .. ${r.to} (${r.days} days): ${r.heavyRuns} heavy runs waited ${r.waitHours} h (phases heavy + exclusive), their commands ran ${r.commandHours} h`)
  out.push(`series: ${r.seriesMinutes} minutes, by cause: ${JSON.stringify(r.causes)}`)
  out.push("")
  out.push(`1. The ceiling of a profile: of ${c.minutes} minutes of the cause "cores" (${perWeek(c.minutes)} h/week), the head's need was free`)
  out.push(
    `   by busy (cores - busy >= head.need, busy = mean of the minute's samples, ${c.sampled} sampled): ${c.byBusy} min, ${share(c.byBusy, c.minutes)}, ${perWeek(c.byBusy)} h/week`,
  )
  out.push(`   by busy_most (cores - busy_most >= head.need): ${c.byBusyMost} min, ${share(c.byBusyMost, c.minutes)}, ${perWeek(c.byBusyMost)} h/week`)
  out.push(`   by live (cores - (outside ?? light) - sum(holder.live ?? holder.counted) >= head.need): ${c.byLive} min, ${share(c.byLive, c.minutes)}, ${perWeek(c.byLive)} h/week`)
  out.push(`   by counted (the same with holder.counted, what the admission saw): ${c.byCounted} min; mean sum(counted - live) ${c.slack} cores`)
  out.push("   by the class of the holder of the most counted (its history line: repo + measure_as, else the program):")
  out.push(
    table(c.classes.slice(0, 12), [
      ["   class", row => `   ${row.class}`],
      ["minutes", row => row.minutes],
      ["by busy", row => row.byBusy],
      ["h/week", row => perWeek(row.byBusy)],
      ["by live", row => row.byLive],
      ["h/week", row => perWeek(row.byLive)],
    ]),
  )
  out.push("")
  out.push(`2. The widths of the classes of the most turn time (command wall of heavy runs), before / after ${r.split} (hostJobs 6 -> 16):`)
  out.push("   measure = p80 of max(level, mean) of the last 5 runs of the period; level p50 and mean p50 over the period; wall = p50 of passed runs")
  out.push(
    table(r.widths, [
      ["   class", row => `   ${row.class}`],
      ["turn h", row => row.turnHours],
      ["runs", row => `${row.before.runs}/${row.after.runs}`],
      ["measure", row => `${row.before.measure ?? "-"}/${row.after.measure ?? "-"}`],
      ["level p50", row => `${row.before.medianLevel ?? "-"}/${row.after.medianLevel ?? "-"}`],
      ["mean p50", row => `${row.before.mean ?? "-"}/${row.after.mean ?? "-"}`],
      ["wall min", row => `${row.before.wallMinutes ?? "-"}/${row.after.wallMinutes ?? "-"}`],
    ]),
  )
  out.push("")
  const g = r.groups
  const groupRow = (name, s) => ({ name, ...s })
  out.push("3. The heavy waits by group (wait = phases heavy + exclusive per run; never ran = no command phase):")
  out.push(
    table(
      [
        groupRow("all", g.all),
        groupRow(`largest: ${g.largest?.group} (${g.largest?.repo})`, g.largest ?? {}),
        groupRow("the rest", g.rest),
        ...g.top.map(row => groupRow(`${row.group} (${row.repo})`, row)),
      ],
      [
        ["   group", row => `   ${row.name}`],
        ["runs", row => row.runs],
        ["wait h", row => row.waitHours],
        ["p50 min", row => row.p50Minutes],
        ["p90 min", row => row.p90Minutes],
        ["never ran", row => row.neverRan],
        ["its wait h", row => row.neverRanWaitHours],
        [
          "outcomes",
          row =>
            Object.entries(row.outcomes ?? {})
              .map(([k, v]) => `${k} ${v}`)
              .join(", "),
        ],
      ],
    ),
  )
  out.push("")
  const e = r.exclusive
  out.push(
    `4. Exclusive runs: minutes by cause: holds ${e.minutes.holds}, drains ${e.minutes.drains}, the head waits for the holders ${e.minutes.headWaitsForHolders}, waits for a quiet host ${e.minutes.waitsForQuiet}`,
  )
  out.push(`   ${e.runs} runs, ${e.ran} ran; waited ${e.waitHours} h (of it queue.pending_ms ${e.pendingHours} h, queue.drain_ms ${e.drainHours} h); commands ${e.commandHours} h`)
  out.push("")
  const f = r.failures
  out.push(
    `5. In the ${f.load.minutes} minutes of the cause "cores": outside (the admission's) ${f.load.outside}, light ${f.load.light}, busy - sum(live) ${f.load.busyBesideHolders}, idle (cores - busy) ${f.load.idle} cores on average`,
  )
  out.push(`   failed heavy runs took ${f.failedTurnHours} h of ${f.turnHours} h of turn time (command wall), by class:`)
  out.push(
    table(f.failures, [
      ["   class", row => `   ${row.class}`],
      ["ran", row => row.ran],
      ["failed", row => row.failed],
      ["failed h", row => row.failedTurnHours],
      ["failed wall p50 min", row => row.failedWallMinutes],
      ["passed wall p50 min", row => row.passedWallMinutes],
    ]),
  )
  return out.join("\n")
}

/** The replays of `rule` over seeds 1 to `seeds`, or the one unperturbed replay without seeds */
const seeded = (data, rule, seeds) => (seeds ? Array.from({ length: seeds }, (_, i) => replay(data, rule, { seed: i + 1 })) : [replay(data, rule)])

/** The mean of a value of the replays of a row, with the least and the most in brackets over several */
function value(row, pick) {
  const all = row.values.map(pick).filter(v => v != null)
  if (all.length === 0) {
    return "-"
  }
  const mean = Math.round(sum(all) / all.length)
  return all.length > 1 ? `${mean} (${Math.min(...all)}-${Math.max(...all)})` : String(mean)
}

/**
 * The text of the replay of each rule of `rules` against the real waits of `data`: with `seeds` each value is the mean of
 * the replays of seeds 1 to `seeds`, with the least and the most in brackets
 */
export function replayText(data, rules = RULES, { seeds = 0 } = {}) {
  const rows = [
    { name: "real", values: [real(data)] },
    ...Object.entries(rules).map(([name, rule]) => ({ name, values: seeded(data, rule, seeds), check: orderCheck(data, rule) })),
  ]
  const lines = [`${data.jobs.length} heavy runs; the largest group has ${rows[0].values[0].largest.runs}${seeds ? `; the mean of ${seeds} seeds of ±10 % work (least-most)` : ""}`]
  lines.push(
    table(rows, [
      ["rule", row => row.name],
      ["wait h", row => value(row, v => v.waitHours)],
      ["never", row => value(row, v => v.neverRan)],
      ["largest h", row => value(row, v => v.largest.waitHours)],
      ["ran p50", row => value(row, v => v.largest.ranP50Minutes)],
      ["ran p90", row => value(row, v => v.largest.ranP90Minutes)],
      ["never", row => value(row, v => v.largest.neverRan)],
      ["rest h", row => value(row, v => v.rest.waitHours)],
      ["ran p50", row => value(row, v => v.rest.ranP50Minutes)],
      ["ran p90", row => value(row, v => v.rest.ranP90Minutes)],
      ["never", row => value(row, v => v.rest.neverRan)],
      ["place (replay)", row => (row.values[0].place ? `${row.values[0].place.exact} %, ±${row.values[0].place.meanAbs}` : "")],
      ["place (real queue)", row => (row.check ? `${row.check.exact} %, ±${row.check.meanAbs}` : "")],
    ]),
  )
  lines.push(
    "waits of the runs that ran in minutes; place: the share equal to the recorded queue.place and the mean absolute difference, of the open-loop replay (first seed) and of the real queue in the order of the rule",
  )
  return lines.join("\n")
}

/**
 * The text of the replays of the rules of a low run that yields (`LOW_RULES`): the waits of all runs, of the groups
 * other than the largest, and of the low runs, with the mean of seeds 1 to `seeds` and the least and most in brackets
 */
export function lowYieldsText(data, rules = LOW_RULES, { seeds = 0 } = {}) {
  const rows = Object.entries(rules).map(([name, rule]) => ({ name, values: seeded(data, rule, seeds) }))
  const lines = [
    `${data.jobs.length} heavy runs; low by the recorded priority, else assumed: all the runs of the largest group (${rows[0].values[0].largest.runs}), or a random half of them by seed ("half low": the order inside a group is not modelled); every other run normal${seeds ? `; the mean of ${seeds} seeds of ±10 % work (least-most)` : ""}`,
  ]
  lines.push(
    table(rows, [
      ["rule", row => row.name],
      ["wait h", row => value(row, v => v.waitHours)],
      ["rest ran p50", row => value(row, v => v.rest.ranP50Minutes)],
      ["rest ran p90", row => value(row, v => v.rest.ranP90Minutes)],
      ["rest never", row => value(row, v => v.rest.neverRan)],
      ["low runs", row => value(row, v => v.low.runs)],
      ["low ran p50", row => value(row, v => v.low.ranP50Minutes)],
      ["low ran p90", row => value(row, v => v.low.ranP90Minutes)],
      ["low ran max", row => value(row, v => v.low.ranMaxMinutes)],
      ["low > 2 h", row => value(row, v => v.low.over2h)],
      ["low > 4 h", row => value(row, v => v.low.over4h)],
      ["low never", row => value(row, v => v.low.neverRan)],
    ]),
  )
  lines.push("rest: the runs of the groups other than the largest; waits in minutes of the runs that ran; > 2 h and > 4 h: low runs, ran or not, that waited longer")
  return lines.join("\n")
}

const here = dirname(fileURLToPath(import.meta.url))
export const TEST_TRACE = join(here, "../../tests/perf/host-admission/trace.json")
const readLines = files =>
  files.flatMap(file =>
    readFileSync(file, "utf8")
      .split("\n")
      .filter(Boolean)
      .map(line => JSON.parse(line)),
  )

/** The files and the options of a command line: `--series` takes the files after it, `--days` and `--jobs-change` a value */
function parseArgs(args) {
  const files = []
  const series = []
  const options = {}
  let into = files
  for (let i = 0; i < args.length; i++) {
    if (args[i] === "--series") {
      into = series
    } else if (args[i].startsWith("--")) {
      options[args[i].slice(2)] = args[++i]
    } else {
      into.push(args[i])
    }
  }
  return { files, series, options }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [command, ...rest] = process.argv.slice(2)
  const { files, series, options } = parseArgs(rest)
  if (command === "trace") {
    process.stdout.write(JSON.stringify(trace(lastDays(readLines(files), Number(options.days ?? 0)))) + "\n")
  } else if (command === "chain") {
    chain(readLines(files))
  } else if (command === "replay") {
    console.log(replayText(JSON.parse(readFileSync(files[0] ?? TEST_TRACE, "utf8")), RULES, { seeds: Number(options.seeds ?? 0) }))
  } else if (command === "replay-low") {
    console.log(lowYieldsText(JSON.parse(readFileSync(files[0] ?? TEST_TRACE, "utf8")), LOW_RULES, { seeds: Number(options.seeds ?? 0) }))
  } else if (command === "report") {
    const splitMs = Date.parse(options["jobs-change"] ?? "2026-12-02T06:30:00Z")
    console.log(reportText(report(readLines(files), readLines(series), { days: Number(options.days ?? 7), splitMs })))
  } else {
    console.error(
      "usage: host-admission trace <history.jsonl>... [--days N] | replay [trace.json] [--seeds N] | replay-low [trace.json] [--seeds N] | chain <history.jsonl>... | report <history.jsonl>... --series <turn-*.jsonl>... [--days 7] [--jobs-change ISO]",
    )
    process.exit(2)
  }
}
