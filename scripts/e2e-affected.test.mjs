import assert from "node:assert/strict"
import { test } from "node:test"
import { grepOf } from "./e2e-affected.mjs"

test("the grep of a selection names every file run whole by its path and the titles of a file run in part", () => {
  const files = ["tests/e2e/branch-row/row.spec.ts", "tests/e2e/landing/landing.spec.ts"]
  const titles = { "tests/e2e/landing/landing.spec.ts": ["should land (the) branch?", "should land [it] once"] }
  const grep = grepOf(files, titles)
  assert.equal(grep, String.raw`branch-row[\\/]row\.spec\.ts|should land \(the\) branch\?|should land \[it\] once`)
  const matches = title => new RegExp(grep).test(title)
  assert.ok(matches("chromium branch-row/row.spec.ts Row should show the row"))
  assert.ok(matches(String.raw`chromium branch-row\row.spec.ts Row should show the row`))
  assert.ok(matches("chromium landing/landing.spec.ts Landing should land (the) branch?"))
  assert.ok(!matches("chromium landing/landing.spec.ts Landing should land the branch"))
})

test("a selection whose files all run whole needs no grep", () => {
  assert.equal(grepOf(["tests/e2e/branch-row/row.spec.ts"], {}), undefined)
})
