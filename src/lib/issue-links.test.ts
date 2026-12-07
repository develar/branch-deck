// @spec openspec/specs/commit/commit-row/spec.md
import { describe, expect, it } from "vite-plus/test"
import { compileIssuePatterns, parseTextSegments } from "@/lib/issue-links"
import type { TextSegment } from "@/lib/issue-links"

const patterns = compileIssuePatterns({ links: [{ issueRegexp: "\\b[A-Z]+-\\d+\\b", linkRegexp: "https://youtrack.example.com/issue/$0" }] })

function link(url: string): TextSegment {
  return { type: "link", content: url, href: url }
}

function text(content: string): TextSegment {
  return { type: "text", content }
}

describe("links of text", () => {
  it("links a web address as written, without the punctuation of the sentence after it", () => {
    expect(parseTextSegments("The build team prepares a better fix (https://space.example.com/p/proj/reviews/1)", [])).toEqual([
      text("The build team prepares a better fix ("),
      link("https://space.example.com/p/proj/reviews/1"),
      text(")"),
    ])
    expect(parseTextSegments("see http://example.com/a?b=1#c.", [])).toEqual([text("see "), link("http://example.com/a?b=1#c"), text(".")])
    expect(parseTextSegments("https://a.org, https://b.org!", [])).toEqual([link("https://a.org"), text(", "), link("https://b.org"), text("!")])
    expect(parseTextSegments('"https://a.org/x"', [])).toEqual([text('"'), link("https://a.org/x"), text('"')])
  })

  it("keeps a bracket the address opened itself", () => {
    expect(parseTextSegments("(https://en.wikipedia.org/wiki/Fold_(higher-order_function))", [])).toEqual([
      text("("),
      link("https://en.wikipedia.org/wiki/Fold_(higher-order_function)"),
      text(")"),
    ])
  })

  it("leaves an issue key inside an address to the address and links the keys around it", () => {
    expect(parseTextSegments("IJPL-1: https://youtrack.example.com/issue/IJPL-2 and IJPL-3", patterns)).toEqual([
      { type: "link", content: "IJPL-1", href: "https://youtrack.example.com/issue/IJPL-1" },
      text(": "),
      link("https://youtrack.example.com/issue/IJPL-2"),
      text(" and "),
      { type: "link", content: "IJPL-3", href: "https://youtrack.example.com/issue/IJPL-3" },
    ])
  })

  it("leaves what is no web address as text", () => {
    for (const value of ["ftp://example.com", "https:example.com", "https://", "https://.", "xhttps://example.com", "no links here"]) {
      expect(parseTextSegments(value, []), value).toEqual([text(value)])
    }
    expect(parseTextSegments("", patterns)).toEqual([text("")])
  })
})
