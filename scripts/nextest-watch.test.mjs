import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { test } from "node:test"
import { parseProcesses, sampleAfter, sampleName, slowLine, testTree } from "./nextest-watch.mjs"

test("samples a test one period before nextest kills it, by the slow-timeout of the config", () => {
  assert.equal(sampleAfter(readFileSync(".config/nextest.toml", "utf8")), 240)
  assert.equal(sampleAfter('[profile.default]\nslow-timeout = { period = "30s", terminate-after = 3 }\n'), 60)
  // no termination: nextest never kills it, the default bound stands
  assert.equal(sampleAfter('slow-timeout = "60s"\n'), 240)
  assert.equal(sampleAfter(""), 240)
})

test("reads the test and its seconds of a SLOW line of nextest, of an integration test binary too, and nothing else", () => {
  assert.deepEqual(slowLine("        SLOW [> 240.000s] (───) bd-cli process_budget_test::a_lease_get_and_return"), {
    seconds: 240,
    binary: "bd-cli",
    test: "process_budget_test::a_lease_get_and_return",
  })
  assert.deepEqual(slowLine("        SLOW [>  60.000s] host-agent::serve follow::a_follow"), { seconds: 60, binary: "host-agent::serve", test: "follow::a_follow" })
  assert.equal(slowLine("     TIMEOUT [ 300.024s] ( 184/1015) bd-cli process_budget_test::a_lease_get_and_return"), null)
  assert.equal(slowLine("        PASS [   0.591s] (1/3) bd-cli process_budget_test::a_lease_get_and_return"), null)
})

test("finds the process nextest started for the test and every process below it, never one of another test", () => {
  const processes = parseProcesses(
    [
      "  100     1 cargo-nextest nextest run",
      "  200   100 /target/debug/deps/bd_cli-1 --exact process_budget_test::a_lease_get_and_return --nocapture",
      "  210   200 git status --porcelain=v2",
      "  211   210 git-remote-https origin",
      "  300   100 /target/debug/deps/bd_cli-1 --exact process_budget_test::a_lease_get_and_return_twice --nocapture",
      "  310   300 git clean -ffd",
      "",
    ].join("\n"),
  )
  assert.deepEqual(
    testTree(processes, "process_budget_test::a_lease_get_and_return").map(it => it.pid),
    [200, 210, 211],
  )
  assert.deepEqual(testTree(processes, "process_budget_test::gone"), [])
})

test("names the directory of the samples of a test by its binary and its path", () => {
  assert.equal(sampleName("host-agent::serve", "follow::a_follow"), "host-agent__serve__follow__a_follow")
})
