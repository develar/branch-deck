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

/**
 * What failed in the last failed attempt: "4 tests failed: a, b, c and 1 more", else its builds "1 build failed: Code
 * Rules"; the counts alone when Patronus named none; null when it counted none
 */
export function formatAttemptFailures(check: FailingCheck): string | null {
  const { tests, testCount, builds, buildCount } = check.failures
  const [names, count, noun] = testCount > 0 ? [tests, testCount, "test"] : [builds, buildCount, "build"]
  if (count === 0) {
    return null
  }
  const what = `${count} ${noun}${count === 1 ? "" : "s"} failed`
  if (names.length === 0) {
    return what
  }
  const { shown, more } = cutList(names, NAMED, count)
  return `${what}: ${more > 0 ? `${shown.join(", ")} and ${more} more` : joinNames(shown)}`
}

/** A line of the robot card: "Air Tests failed 2 of 3 attempts · 4 tests failed: a, b, c and 1 more" */
export function formatFailingCheck(check: FailingCheck): string {
  const failures = formatAttemptFailures(check)
  const head = `${check.name} ${formatFailedAttempts(check)}`
  return failures === null ? head : `${head} · ${failures}`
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
