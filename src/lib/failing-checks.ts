import type { FailingCheck } from "@/lib/bindings"
import { capitalize, cutList, joinNames } from "@/lib/text"

/** The failed tests or builds named in a sentence; the rest is counted */
const NAMED = 3

/** What the Status cell says of the failing checks of a running robot: "Air Tests failing", "2 checks failing" */
export function formatFailingChecksShort(checks: readonly FailingCheck[]): string {
  const [first] = checks
  return checks.length === 1 && first !== undefined ? `${first.name} failing` : `${checks.length} checks failing`
}

/** "failed 2 of 3 attempts", "failed 1 attempt" without a limit */
export function formatFailedAttempts(check: FailingCheck): string {
  const attempts = check.attemptLimit === null ? `${check.failedAttempts}` : `${check.failedAttempts} of ${check.attemptLimit}`
  const last = check.attemptLimit ?? check.failedAttempts
  return `failed ${attempts} ${last === 1 ? "attempt" : "attempts"}`
}

/** "2 attempts left", "retrying" without a limit, "no attempts left" */
export function formatAttemptsLeft(check: FailingCheck): string {
  if (!check.retrying) {
    return "no attempts left"
  }
  if (check.attemptLimit === null) {
    return "retrying"
  }
  const left = Math.max(0, check.attemptLimit - check.failedAttempts)
  return left === 0 ? "no attempts left" : `${left} ${left === 1 ? "attempt" : "attempts"} left`
}

/** The class and method of a test, with its parameters, without the package */
export function shortTestName(name: string): string {
  const opening = name.indexOf("(")
  const callable = opening === -1 ? name : name.slice(0, opening)
  const parameters = opening === -1 ? "" : name.slice(opening)
  const parts = callable.split(".")
  return parts.length > 2 ? `${parts.slice(-2).join(".")}${parameters}` : name
}

/**
 * What failed in the last failed attempt: "4 tests failed: a, b, c and 1 more", else its builds "1 build failed: Code
 * Rules"; the counts alone when Patronus named none; null when it counted none
 */
export function formatAttemptFailures(check: FailingCheck, shortNames = false): string | null {
  const { tests, testCount, builds, buildCount } = check.failures
  const [names, count, noun] = testCount > 0 ? [tests, testCount, "test"] : [builds, buildCount, "build"]
  if (count === 0) {
    return null
  }
  const what = `${count} ${noun}${count === 1 ? "" : "s"} failed`
  if (names.length === 0) {
    return what
  }
  const shownNames = shortNames ? names.map(shortTestName) : names
  const { shown, more } = cutList(shownNames, NAMED, count)
  return `${what}: ${more > 0 ? `${shown.join(", ")} and ${more} more` : joinNames(shown)}`
}

/** A check of a row tooltip: "Air Tests failed 2 of 3 attempts · 4 tests failed: a, b and 2 more" */
export function formatFailingCheck(check: FailingCheck): string {
  const failures = formatAttemptFailures(check)
  const head = `${check.name} ${formatFailedAttempts(check)}`
  return failures === null ? head : `${head} · ${failures}`
}

/** The attempts and failures of one check in a robot card */
export function formatFailingCheckCard(check: FailingCheck): { attempts: string; attemptsLeft: string; failures: string | null } {
  return {
    attempts: formatFailedAttempts(check),
    attemptsLeft: formatAttemptsLeft(check),
    failures: formatAttemptFailures(check, true),
  }
}

/**
 * The toast of a check that turned failing: "Air Tests of auth failed 2 of 3 attempts" / "4 tests failed: a, b and c ·
 * Patronus retries it" (once no attempt is left: "· the Safe Push will fail")
 */
export function formatFailingCheckToast(check: FailingCheck, subject: string, pushMode: string): { title: string; description: string } {
  const failures = formatAttemptFailures(check)
  const consequence = check.retrying ? "Patronus retries it" : `the ${pushMode} will fail`
  return {
    title: `${check.name} of ${subject} ${formatFailedAttempts(check)}`,
    description: capitalize(failures === null ? consequence : `${failures} · ${consequence}`),
  }
}
