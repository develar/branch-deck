import { describe, expect, it } from "vite-plus/test"
import type { FailingCheck } from "@/lib/bindings"
import { formatAttemptsLeft, formatFailingCheck, formatFailingCheckCard, formatFailingChecksShort, formatFailingCheckToast, shortTestName } from "@/lib/failing-checks"

function check(patch: Partial<FailingCheck> & { tests?: string[]; testCount?: number; builds?: string[]; buildCount?: number } = {}): FailingCheck {
  const { tests = [], testCount = tests.length, builds = [], buildCount = builds.length, ...rest } = patch
  return {
    name: "Air Tests",
    failedAttempts: 2,
    attemptLimit: 3,
    retrying: true,
    buildUrl: "https://ci.example/build/2",
    failures: { tests, testCount, builds, buildCount },
    ...rest,
  }
}

describe("failing checks", () => {
  it("names one failing check in the Status cell and counts more", () => {
    expect(formatFailingChecksShort([check()])).toBe("Air Tests failing")
    expect(formatFailingChecksShort([check(), check({ name: "UI Tests" })])).toBe("2 checks failing")
  })

  it("splits the attempts left from the failures of the last failed attempt", () => {
    const tests = ["a.T.one", "a.T.two", "a.T.three", "a.T.four", "a.T.five"]
    expect(formatFailingCheck(check({ tests, testCount: 12, builds: ["Code Rules"] }))).toBe(
      "Air Tests failed 2 of 3 attempts · 12 tests failed: a.T.one, a.T.two, a.T.three and 9 more",
    )
    expect(formatFailingCheckCard(check({ tests, testCount: 12, builds: ["Code Rules"] }))).toEqual({
      attempts: "failed 2 of 3 attempts",
      attemptsLeft: "1 attempt left",
      failures: "12 tests failed: T.one, T.two, T.three and 9 more",
    })
    expect(formatFailingCheckCard(check({ tests: tests.slice(0, 4) })).failures).toBe("4 tests failed: T.one, T.two, T.three and T.four")
    expect(formatFailingCheckCard(check({ builds: ["Compile"], attemptLimit: null, failedAttempts: 1 }))).toEqual({
      attempts: "failed 1 attempt",
      attemptsLeft: "retrying",
      failures: "1 build failed: Compile",
    })
    expect(formatFailingCheckCard(check({ testCount: 4 })).failures).toBe("4 tests failed")
    expect(formatFailingCheckCard(check()).failures).toBeNull()
  })

  it("keeps parameters in short test names and distinguishes retries from exhausted attempts", () => {
    expect(shortTestName("com.example.Test.testOne(java.lang.String)")).toBe("Test.testOne(java.lang.String)")
    expect(formatAttemptsLeft(check())).toBe("1 attempt left")
    expect(formatAttemptsLeft(check({ attemptLimit: null }))).toBe("retrying")
    expect(formatAttemptsLeft(check({ failedAttempts: 3, retrying: false }))).toBe("no attempts left")
  })

  it("tells in the toast that Patronus retries it, or that the robot will fail once no attempt is left", () => {
    expect(formatFailingCheckToast(check({ tests: ["a.T.one"] }), "auth", "Safe Push")).toEqual({
      title: "Air Tests of auth failed 2 of 3 attempts",
      description: "1 test failed: a.T.one · Patronus retries it",
    })
    expect(formatFailingCheckToast(check({ retrying: false, failedAttempts: 3 }), "auth", "Safe Push")).toEqual({
      title: "Air Tests of auth failed 3 of 3 attempts",
      description: "The Safe Push will fail",
    })
  })
})
