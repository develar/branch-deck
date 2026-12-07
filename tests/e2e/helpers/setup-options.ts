import { z } from "zod"

/**
 * Schema for test repository setup options with clear defaults
 */
export const SetupRepoOptionsSchema = z.object({
  /**
   * Whether to populate the Tauri store with repository data
   * Default: true - Most tests need a populated store to simulate production
   */
  prepopulateStore: z.boolean().default(true),

  /**
   * The repository is a copy of its template synced once (`Templates::synced` of the test server): its virtual branches
   * and their mapping notes are built, so the first sync of the page builds no copy, as the app finds a repository it
   * synced before (no mark of a sync, no cache: only the refs). false for a test of what the very first sync of a
   * repository does (it creates the virtual branches, their copies written)
   * Default: true
   */
  presynced: z.boolean().default(true),

  /**
   * Whether to create a recentProject entry for NO_REPO template
   * Default: false - NO_REPO typically used for welcome card (no recent projects)
   * Set to true for path validation tests that need a "saved but invalid" repository
   */
  createRecentProject: z.boolean().default(false),

  /**
   * What `suggest_branch_names` answers (`{ outcome?: BranchNameSuggestionOutcome, delayMs?: number }`, see
   * `ai-test-helpers.ts`), set before the first sync
   * Default: undefined - two names from the words of the commit messages after 100 ms
   */
  branchNameSuggestions: z.any().optional(),

  /**
   * How long ago (ms) the last sync of the repository ended, as the writer of the settings records it in
   * `repositoryState` (set through `/store` before the page opens): the window syncs a repository synced before by itself
   * Default: undefined - never synced, the Ready to Sync card waits for Sync
   */
  syncedAgoMs: z.number().optional(),

  /**
   * `brd sync` in a terminal synced the worktree before the page opens (`POST …/sync-outside`, before the other
   * fixtures): its virtual branches and the mark of its sync under the prefix of the session, which syncs as it opens
   * though the app never synced the repository (no `lastSyncTime`)
   * Default: false - nothing synced the worktree
   */
  syncedByBrd: z.boolean().default(false),

  /**
   * The window opens a slot of the lease pool of the repository (`POST …/lease-slot`, an agent's `brd lease get`), its
   * path the one of the repository from then on: `"now"` under the lease the setup took, `"again"` under the next one,
   * after what `syncedAgoMs` recorded of the slot (the slot returned and leased again, the same path)
   * Default: undefined - the repository itself
   */
  leaseSlot: z.enum(["now", "again"]).optional(),

  /**
   * The app starts warm (`src-tauri/src/warm_start.rs`): before the page opens, a sync without a page builds the frame of
   * the repository's session (`POST …/warm-start/build`, before every other fixture, so the first sync of the page
   * meets them), and the start opens the session seeded from it (`GET …/warm-start`), whose seed goes into the page as
   * `window.__BD_MODEL__`. A repository synced before (`syncedAgoMs`, an hour ago unless set): its session syncs as it
   * opens, with no page yet
   * Default: false - no frame, the page starts without a cache
   */
  warmStart: z.boolean().default(false),

  /**
   * Whether the setup waits for Sync to be enabled (the first sync of the page done); false for a test that holds that
   * sync (`remoteAnswers: { hold: ["sync"] }`) and looks at the page before it: the setup then waits for the header only
   * Default: true
   */
  waitForSync: z.boolean().default(true),

  /**
   * Whether the setup waits for the page to mount (the header, or the branch creator without a repository); false for a
   * page whose render fails, which shows the failure instead (`PageFailure`)
   * Default: true
   */
  waitForPage: z.boolean().default(true),

  /**
   * How many branches that last sync had (`lastBranchCount` of `repositoryState`), with `syncedAgoMs`: the table loads in
   * their room until the first sync's rows come
   * Default: undefined - not recorded, the loading table is one row tall
   */
  syncedBranchCount: z.number().optional(),

  /**
   * Additional store values to inject into the test
   * Default: empty object - Only used for specific test scenarios
   */
  initialStoreValues: z.record(z.string(), z.any()).default({}),

  /**
   * What the session's list of the pull requests answers (a `PullRequestsFixture`, see `pull-request-helpers.ts`), set
   * before the first sync
   * Default: undefined - the repository is not on GitHub
   */
  pullRequests: z.any().optional(),

  /**
   * The app's GitHub sign-in (a `GitHubSignInFixture` of `setGitHubSignIn`: the OAuth app of the build, the token file,
   * the token of `gh`), set before the page opens: the session reads the sign-ins when the window opens it
   * Default: undefined - a build without the OAuth app, signed in with the token of the host
   */
  gitHubSignIn: z.any().optional(),

  /**
   * The answers of the fakes held or failed from the start (the body of `holdRemoteAnswers`), set before the page
   * opens: the reads of the session's open (its sign-ins among them) meet them
   * Default: undefined - every fake answers
   */
  remoteAnswers: z.any().optional(),

  /**
   * What GitHub answers of the review requests (a `ReviewRequestsFixture`, see `review-request-helpers.ts`), set before the first sync
   * Default: undefined - the repository is not on GitHub
   */
  reviewRequests: z.any().optional(),

  /**
   * What the fake Patronus answers the session's lists and polls (`PatronusRobotsFixture` of `patronus-helpers.ts`),
   * set before the first sync
   * Default: undefined - the repository is off Patronus
   */
  patronus: z.any().optional(),

  /**
   * The TeamCity checks and problems the fake Patronus answers for robots (see `TestRepositoryBuilder.setPatronusDetails`),
   * set before the first sync
   * Default: undefined - no robot has checks or problems
   */
  patronusDetails: z.any().optional(),

  /**
   * The merge profiles the fake Patronus offers for a start (see `TestRepositoryBuilder.setPatronusProfiles`), set before
   * the first sync
   * Default: undefined - no merge profile, only the default checks
   */
  patronusProfiles: z.any().optional(),

  /**
   * What the fake Patronus answers the code-owner pre-check with, by branch (see `TestRepositoryBuilder.setReviewAnswers`),
   * set before the first sync
   * Default: undefined - the owners of the files a branch changes by the `OWNERSHIP` files of the target, each with its files
   */
  reviewAnswers: z.any().optional(),

  /**
   * The repository is in the middle of a rebase (`TestRepositoryBuilder.setRebaseInProgress`) when the page opens: its
   * syncs are deferred
   * Default: false
   */
  rebaseInProgress: z.boolean().default(false),

  /**
   * What the first sync reports differently (a `SyncOverrides`, see `TestRepositoryBuilder.setSyncOverrides`), set
   * before the page opens
   * Default: undefined - the first sync reports what the server computes
   */
  syncOverrides: z.any().optional(),

  /**
   * The route of the repository into master and the GitHub repository `origin` pushes to (`{ setting, gitHub? }`, see
   * `TestRepositoryBuilder.setLanding`), set before the first sync
   * Default: undefined - unset: off Patronus the pull request, `origin` pushes to its own path
   */
  landing: z.object({ setting: z.enum(["patronus", "push", "pull-request"]).nullable(), gitHub: z.string().optional(), autoSafePushGroups: z.string().optional() }).optional(),

  /**
   * What the fake YouTrack holds (a `YouTrackFixture`, see `youtrack-helpers.ts`), set before the page opens, so the
   * window starts with its sign-in
   * Default: undefined - no issue, signed out
   */
  youtrack: z.any().optional(),
})

/**
 * Input type for setup options (what users pass in)
 */
export type SetupRepoOptions = z.input<typeof SetupRepoOptionsSchema>

/**
 * Parsed type with defaults applied (what code uses internally)
 */
export type ParsedSetupRepoOptions = z.output<typeof SetupRepoOptionsSchema>

/**
 * Split stored as the layout of every diff view (`diffView` of the settings), for a test of what only Split has: its two
 * sides, its divider, the colours of a block by its type. A test that stores nothing runs in Inline, the default
 */
export const SPLIT_DIFFS = { initialStoreValues: { diffView: { mode: "split" } } } satisfies SetupRepoOptions

/**
 * Parse and validate setup options, applying defaults
 */
export function parseSetupOptions(options?: SetupRepoOptions): ParsedSetupRepoOptions {
  return SetupRepoOptionsSchema.parse(options ?? {})
}
