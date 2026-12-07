import { describe, expect, it } from "vite-plus/test"
import type { News } from "@/lib/bindings"
import { describeRemoteCommitsNews, remoteCommitsNewsOf } from "@/lib/remote-commits-news"

describe("remoteCommitsNewsOf", () => {
  it("takes the commits of others the session fetched, and no other news", () => {
    const news: News[] = [
      { id: 1, event: { kind: "robotFailed", robotId: "r1", needsReview: null } },
      { id: 2, event: { kind: "remoteCommits", branch: "auth", tip: "d708d5b8", count: 2, authors: ["Lena Park", "Ann"] } },
    ]
    expect(remoteCommitsNewsOf(news)).toEqual([{ branchName: "auth", tip: "d708d5b8", count: 2, authors: ["Lena Park", "Ann"] }])
  })
})

describe("describeRemoteCommitsNews", () => {
  it("names who pushed how many commits to which branch, and that a push drops them", () => {
    expect(describeRemoteCommitsNews({ branchName: "dev-target-launch-v3", tip: "d708d5b8", count: 1, authors: ["Lena Park"] })).toEqual({
      title: "Lena Park pushed 1 commit to dev-target-launch-v3",
      description: "Your branch doesn't have it: a push drops it.",
    })
    expect(describeRemoteCommitsNews({ branchName: "auth", tip: "t", count: 3, authors: ["Lena Park", "Ann"] })).toEqual({
      title: "Lena Park and Ann pushed 3 commits to auth",
      description: "Your branch doesn't have them: a push drops them.",
    })
  })
})
