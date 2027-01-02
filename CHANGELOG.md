# Changelog

## [1.56.0](https://github.com/develar/branch-deck/compare/v1.55.0...v1.56.0) (2027-01-02)


### Features

* **brd-host:** run --artifacts takes a directory of any size, with its links ([95df310](https://github.com/develar/branch-deck/commit/95df310a040b6e72356432f8e4353f70d91b561b))


### Bug Fixes

* **brd-host:** no artifact upload runs beside a measurement, and a wait for one says so ([4686987](https://github.com/develar/branch-deck/commit/468698738cb16126d4319b1a45ece5c8b674e36e))


### Performance Improvements

* **brd:** ask git for the series of `brd series list` side by side ([8f9d28c](https://github.com/develar/branch-deck/commit/8f9d28c5438de0f493af0cc956784939ae88a46d))

## [1.55.0](https://github.com/develar/branch-deck/compare/v1.54.0...v1.55.0) (2026-12-29)


### Features

* **bd:** `brd robot --wait` ends at the first failure of the change while the robot runs ([ab13b4a](https://github.com/develar/branch-deck/commit/ab13b4a3e6f4a4876aa0b112ee8d3b79351b9949))
* **bd:** in Pi `patronus_wait` waits for a robot and wakes the session at each event ([202145c](https://github.com/develar/branch-deck/commit/202145ca00f2ab4c037af75a9fefad45c0f77f3c))
* **bd:** in Pi a command outlives a long timeout, and a short one names `background` ([57fac2e](https://github.com/develar/branch-deck/commit/57fac2e46b2f9ae0d18503ee9beb89ce6f8b11dc))
* **bd:** the wait for a robot ends when no agent can run a queued build, and looks up the `teamcity` CLI itself ([dc4439f](https://github.com/develar/branch-deck/commit/dc4439fcc387e6d2bd4b812d8171208d418d22f7))
* **release:** attach `patronus-watch` for six platforms ([256befa](https://github.com/develar/branch-deck/commit/256befafcb74b9a52143cec3690306f9dca53878))


### Bug Fixes

* **bd:** import `wait_for_maintenance` on Unix only: the tests did not compile on Windows ([0a336ad](https://github.com/develar/branch-deck/commit/0a336adbee860378b580be5ba2c763c5e1356b11))
* **bd:** in Pi a reload keeps the background commands ([7708a91](https://github.com/develar/branch-deck/commit/7708a9141e0b7abe998278e136426c16f5c38723))
* **bd:** take the last move of the HEAD of an idle lease from its reflog entry, not from the mtime ([#370](https://github.com/develar/branch-deck/issues/370)) ([33ddf40](https://github.com/develar/branch-deck/commit/33ddf402db44a7c90683dfde2c863484f67747fd))

## [1.54.0](https://github.com/develar/branch-deck/compare/v1.53.0...v1.54.0) (2026-12-26)


### Features

* **bd:** `branchdeck.agentRebase` lets the agents of a repository rebase in a lease ([680a2b6](https://github.com/develar/branch-deck/commit/680a2b600f8c16e4779aa608142b8ed1633943e9))


### Bug Fixes

* **bd:** in Pi the end of a background command comes in time, and a session takes no lease of others ([60c5903](https://github.com/develar/branch-deck/commit/60c59034cf51f0ab782f43434f836976f6b8b2e9))
* **bd:** in Pi the tools of accio search the worktree of the session ([28f2fa3](https://github.com/develar/branch-deck/commit/28f2fa3223debd65958e633ec6dbe4d6fb58bf3b))
* **brd-host:** a shallow host takes the pack of a client that has a bitmap index ([421bfaa](https://github.com/develar/branch-deck/commit/421bfaa599400d72abb56c4eb2b611ae4e1386d6))
* **brd-host:** an agent of Pi waits once for a run on a host, and hears of its end in time ([162d2ac](https://github.com/develar/branch-deck/commit/162d2ac85b2d9363162b6569e473d657ccde7847))
* **lease:** a lease cut from a lease lands and follows on the home branch of the first ([78b6917](https://github.com/develar/branch-deck/commit/78b6917f7e26e1a146e15f5e7d72c8e93a504170))
* **lease:** the lock of a killed git maintenance no longer turns the maintenance off ([9d6f807](https://github.com/develar/branch-deck/commit/9d6f807bd948aa37b4ae5ecd96766d45fa0610c2))


### Performance Improvements

* **check:** a trial check searches only the files that have the name ([486e2d6](https://github.com/develar/branch-deck/commit/486e2d63b43cacbb62608204f69692fe1ec1d402))
* **sync:** the remote statuses of the stack branches are computed side by side ([5db9461](https://github.com/develar/branch-deck/commit/5db94617e9dc43d4f5e983e43f2b18a08cefa3c1))

## [1.53.0](https://github.com/develar/branch-deck/compare/v1.52.0...v1.53.0) (2026-12-25)


### Features

* **app:** "waiting" counts only what waits for others, and each count says what moves it ([78a16c0](https://github.com/develar/branch-deck/commit/78a16c043b9e7cd19cc83f1b2d43a470599dc806))
* **app:** every refusal names its way out, one rule for the popover, the toast, the menus and brd ([7889228](https://github.com/develar/branch-deck/commit/78892283b1ac0c7b210f55fc4ff27ecf9cc4190f))
* **app:** remote commits a push would drop have a way out for a whole stack too ([48f7565](https://github.com/develar/branch-deck/commit/48f75657dc31ec28c2672936be052d160e32666a))
* **bd-host:** a Pi extension waits for a run in the background and wakes the session at its end ([54ace64](https://github.com/develar/branch-deck/commit/54ace645c5efe879bb1eaa5510cd4854e941e56d))
* **bd:** a Pi extension runs commands in the background, and brd robot waits for its end ([0a875a9](https://github.com/develar/branch-deck/commit/0a875a912f1ff38396ed83ea181fcc99e6ecf55a))
* **bd:** every refusal says what to do now, and brd workspace its rules in plain sentences ([eb245a2](https://github.com/develar/branch-deck/commit/eb245a25591069ad4fe53d474d9e8c14f2f6845e))
* **bd:** in Pi the calls of a session go into its lease, and git stash is blocked there ([eea3299](https://github.com/develar/branch-deck/commit/eea3299eee72c36b6bc3afd4fd1b057878067431))
* **bd:** the texts for agents are short, say which command to run, and keep to a limit ([3bae4d6](https://github.com/develar/branch-deck/commit/3bae4d69fb4871fecbe56e4d4d945849620fd954))
* **host:** heavy runs side by side count their means and one joint burst ([757da18](https://github.com/develar/branch-deck/commit/757da183a89415f6e61880a41e543a058e3dac4e))
* **stack:** a whole stack has the actions of a branch: a start without review, Copy ›, Cancel Auto-Merge, its rarer starts ([b5df7ea](https://github.com/develar/branch-deck/commit/b5df7ea85c3687269e81873524a866c6ba983c21))
* **stack:** the header of a stack shows no push that can't run, has the keys of a row, and Review Changes shows on hover and focus ([4c5fc32](https://github.com/develar/branch-deck/commit/4c5fc32893bab473bf8bd428b62d0f32857e554a))
* **sync:** a commit of the user that moved to another local branch is not lost to a push of the branch it left ([f62d1b2](https://github.com/develar/branch-deck/commit/f62d1b2628925c0836bc5e9ce32fed7911f99cb6))


### Bug Fixes

* **app:** the toast of a replace never covers Create, and the stack bar of a review slides nothing from under the pointer ([c2d2036](https://github.com/develar/branch-deck/commit/c2d203628819dc3e78a045cebc7291d2648a3b45))
* **e2e:** the submenu of Remove Need is not clicked under a toast ([82c3003](https://github.com/develar/branch-deck/commit/82c300388733f4d968e5245899cc067918ed3f01))
* **landing:** a branch that lands only with another says "Lands with X" and goes to its row, never offers a start that may be refused ([e748d77](https://github.com/develar/branch-deck/commit/e748d777fd667973d56871b4ab48908b3455a65e))
* **test:** the fake daemons of the lease tests run on Ubuntu 26.04 ([5f55bd7](https://github.com/develar/branch-deck/commit/5f55bd7948cc061117c3c3c14782444fc99836b1))
* **test:** the tests that failed now and then, and the two faults behind them ([35e86ca](https://github.com/develar/branch-deck/commit/35e86cab8072894f07e0e6939fee6c03d5d2a7ff))

## [1.52.0](https://github.com/develar/branch-deck/compare/v1.51.1...v1.52.0) (2026-12-25)


### Features

* **host:** count and end the processes that a run detached ([37c4862](https://github.com/develar/branch-deck/commit/37c48629c4a24c764da93526f918ce75053f927d))

## [1.51.1](https://github.com/develar/branch-deck/compare/v1.51.0...v1.51.1) (2026-12-25)


### Bug Fixes

* **lease:** remove an orphaned index lock before each status of the pool ([bad9ed7](https://github.com/develar/branch-deck/commit/bad9ed73a4a51d94eceb08518580b53ef0e6139c))
* **lease:** store a live fsmonitor token at the end of a get ([221c960](https://github.com/develar/branch-deck/commit/221c9608b522014a2f98da36a37bed3b15fa3eed))

## [1.51.0](https://github.com/develar/branch-deck/compare/v1.50.0...v1.51.0) (2026-12-22)


### Features

* **bd-host:** add --commit flag and main base ref support ([38cdf71](https://github.com/develar/branch-deck/commit/38cdf7166abeba925d00338f7d6014c5050d5731))
* **bd-host:** add --report-fd flag to wait ([b1c1c35](https://github.com/develar/branch-deck/commit/b1c1c359caa1f1c4de654b1f8bf29e33e0288b26))
* **bd-host:** add --run-id flag for idempotent runs ([324e7f8](https://github.com/develar/branch-deck/commit/324e7f8ad4351cf869842540bff2c52502a2792e))
* **bd:** add brd series materialize and --drop-ref ([59568f2](https://github.com/develar/branch-deck/commit/59568f2837e28ea05965d29e4d6b60f4198284c5))
* **host:** add host profiles, brd-host hosts, and --no-repo ([e54ac66](https://github.com/develar/branch-deck/commit/e54ac665396d5775d0cf3d9aa96a69d2806a01db))


### Bug Fixes

* **shown:** skip already-reviewed commits when extending a shown review ([a9e544d](https://github.com/develar/branch-deck/commit/a9e544d896acddceab8ac139cee2e6502fa50e53))

## [1.50.0](https://github.com/develar/branch-deck/compare/v1.49.0...v1.50.0) (2026-12-19)


### Features

* **lease:** add isolated commit series and brd lease park ([ef5551f](https://github.com/develar/branch-deck/commit/ef5551fb012241937ad1eca4e60d02fd7bc5ca04))


### Bug Fixes

* **lease:** recognize prefixed and line-editing folded fixups on return ([ff5ee47](https://github.com/develar/branch-deck/commit/ff5ee473ca00e3142b483b55707eaaf8264cfb31)), closes [#351](https://github.com/develar/branch-deck/issues/351)
* **ui:** show parked link on StackChip and reveal in Parked ([53f3225](https://github.com/develar/branch-deck/commit/53f3225fdb838653c1189be87270c9ba5bfd6a94))

## [1.49.0](https://github.com/develar/branch-deck/compare/v1.48.1...v1.49.0) (2026-12-16)


### Features

* **bd:** surface retry details and prompts ([fe68123](https://github.com/develar/branch-deck/commit/fe681239a9ae8fa9a254e3919ba5d76c8d6af4dd))
* **bd:** the commit row says when the content of a commit changed ([b58237a](https://github.com/develar/branch-deck/commit/b58237a3ee4f5ff90bf1f984a06ab024d2a81b23))
* **ui:** make overview a Landing section ([4e6a787](https://github.com/develar/branch-deck/commit/4e6a787d54cf6d7b13e167daa6136115ba5598ad))


### Bug Fixes

* **trial-check:** a Rust crate without a manifest is the directory above its src ([f6c803b](https://github.com/develar/branch-deck/commit/f6c803b88880627384d239b8f7588b178b97d786))

## [1.48.1](https://github.com/develar/branch-deck/compare/v1.48.0...v1.48.1) (2026-12-15)


### Bug Fixes

* **sync:** finish app Sync before unrelated archive checks ([a2120b9](https://github.com/develar/branch-deck/commit/a2120b96069f04c7b66c661d06271573fb759a6f))


### Performance Improvements

* **sync:** one notes write per short detection again, and one choice of the archives a sync checks ([197d80b](https://github.com/develar/branch-deck/commit/197d80b7707f27a1972e31954236696325bfa575))

## [1.48.0](https://github.com/develar/branch-deck/compare/v1.47.0...v1.48.0) (2026-12-15)


### Features

* **cli:** share skill destinations across agents ([1fd6efd](https://github.com/develar/branch-deck/commit/1fd6efdd4e88d0b68dc2b325deabc3a26ecdb89a))
* **ui:** Settings → Appearance → Look, Default · Classic · IDE, a view of the IDE always in the IDE look ([29dd6cd](https://github.com/develar/branch-deck/commit/29dd6cd4ef778e9b9e57593481fe9f9cb3928218))
* **ui:** the branch table in the tokens of the look ([4aaedc5](https://github.com/develar/branch-deck/commit/4aaedc591d959ed8f8305ed486379e78116ae8af))
* **ui:** the classic look by default in the app, the IDE look in a view of the IDE ([cf0efc5](https://github.com/develar/branch-deck/commit/cf0efc5a9a65811ae71e21884b4f300247f850bc))
* **ui:** the controls of src/components/ui in the tokens of the look ([12a2756](https://github.com/develar/branch-deck/commit/12a275609bbe81ba0502b1b72b3e63104ace5cb0))
* **ui:** the tokens of the classic and the IDE look in src/index.css ([ee4d829](https://github.com/develar/branch-deck/commit/ee4d82992603d75632eac84079a860c3c67267ce))
* **ui:** the window around the branch table in the tokens of the look ([bef79b5](https://github.com/develar/branch-deck/commit/bef79b5f6cf07561c1063c6f0f956c375d6df4b7))


### Bug Fixes

* **e2e:** a snapshot names a temporary directory of the test server under any TMPDIR, also the RAM disk of a host run ([ad0ac7f](https://github.com/develar/branch-deck/commit/ad0ac7f844ec6f8527e4ef82b0adc59fac8f7cb3))
* **ui:** show the unapplied and archived branches in the rows of the branch table, the Remote cell as its Status ([c41781f](https://github.com/develar/branch-deck/commit/c41781f99dfe9d589117b8c2b8afd7e0dcffad9c))
* **ui:** the classic look is the window before 1.47, the IDE layout of 1.47 only in the IDE look ([aa05ed6](https://github.com/develar/branch-deck/commit/aa05ed64b2b4d76fa67197ec47939a1578395080))


### Performance Improvements

* **sync:** every command but brd sync leaves unrelated archives out of its sync, and a path of log -z --name-only may hold 0x01 ([84f663e](https://github.com/develar/branch-deck/commit/84f663ef49f936f6ff86e659fcbd5f67b4ef203d))
* **sync:** keep unrelated archives out of Safe Push ([5fda916](https://github.com/develar/branch-deck/commit/5fda91602f68af08879d6aca33d6ec3515048352))

## [1.47.0](https://github.com/develar/branch-deck/compare/v1.46.0...v1.47.0) (2026-12-14)


### Features

* **ui:** apply Air html-kit.js with flat IDE layout and periodic sync script ([aa37c8a](https://github.com/develar/branch-deck/commit/aa37c8a5f06c443c86a330dfae995e13ab525e80))
* **ui:** apply IntelliJ-style branch tree, instant menus, and refreshed E2E snapshots ([10570e5](https://github.com/develar/branch-deck/commit/10570e50dac1ae9e217a27359b05bae2a6d36fd0))
* **ui:** show several toasts as one panel, the newest whole and the others folded to a line ([247c15e](https://github.com/develar/branch-deck/commit/247c15e951b4ca5f7139e1d722382e5a8f2742fd))
* **ui:** show the landing overview as the Overview view, with the IntelliJ New UI icons ([b7b192c](https://github.com/develar/branch-deck/commit/b7b192ce8efbcc703fbbf12ef9ca7d64f363c0d5))


### Bug Fixes

* **e2e:** lease_test imports the fsmonitor daemon guard only on unix, where its tests are ([b4c920a](https://github.com/develar/branch-deck/commit/b4c920a866e8267d83362e5cf0391e5ce38f53a9))
* **e2e:** refresh remaining amend and branch-row snapshots and narrow column-width probe ([c354c77](https://github.com/develar/branch-deck/commit/c354c77a32a787aab1d52d892ba8db01c856d0b1))
* **e2e:** the process count of a get at a remote-tracking ref counts the clone of a new slot on macOS ([baaff25](https://github.com/develar/branch-deck/commit/baaff259a01442d3346229e58ef044d984771580))
* **e2e:** the test guard of git's fsmonitor daemon builds on Windows, where it keeps no socket link ([0f51e85](https://github.com/develar/branch-deck/commit/0f51e85ef9a729dc4dc0bb367ebd8512edeeb611))
* **ui:** align tooltip and hover-popover open delay to 500 ms ([1064d85](https://github.com/develar/branch-deck/commit/1064d854d20227ad542e85b3d589870c802cfd86))
* **ui:** keep expanded toast stacks inside the viewport and scrollable ([94c781b](https://github.com/develar/branch-deck/commit/94c781b29db7a699ed1d728f2be32425eb315176))
* **ui:** limit menu icons to landmark actions and match IntelliJ icon color and stroke ([588b97c](https://github.com/develar/branch-deck/commit/588b97c24ff95fcc1f66a42785a5213ace393f76))
* **ui:** remove chevron hover box and tighten IDE tool window header ([41c4395](https://github.com/develar/branch-deck/commit/41c4395d6adc7098763db72fcd2be14ed5b090cd))
* **ui:** truncate long SafePushButton labels inside the step track ([0320a98](https://github.com/develar/branch-deck/commit/0320a987f7aa616b895dc28fe124f807e3f45d26))


### Performance Improvements

* **lease:** on macOS a slot of a large repository keeps git's fsmonitor daemon, named by the pool's gits ([d1393f3](https://github.com/develar/branch-deck/commit/d1393f3280684eff01b09f9fa2850c35138e2748))

## [1.46.0](https://github.com/develar/branch-deck/compare/v1.45.0...v1.46.0) (2026-12-13)


### Features

* **bd:** brd status names the checks of a running Safe Push that failed every attempt so far ([d14905c](https://github.com/develar/branch-deck/commit/d14905c4513d9a5e54d21ba74a5df18fe8fd9c2f))
* **checks:** a test still running a period before nextest kills it is sampled with every process below it ([5449f8e](https://github.com/develar/branch-deck/commit/5449f8e355e8c3e588e0a1f8c042e494c0fddc2d))
* **lease:** brd lease get --at &lt;rev&gt; places the slot at a revision, fetched first when it names a remote-tracking ref, and branchdeck.leaseAt is its default ([b284c56](https://github.com/develar/branch-deck/commit/b284c56cae64f5fde1cbddf18b6b49171cb79508))
* **patronus:** the app reads the failing checks of each running robot with its poll, names them on the row and tells each once ([e4d131e](https://github.com/develar/branch-deck/commit/e4d131e12c7cb54e44f7f5808abbfc4cf99f3425))


### Bug Fixes

* **e2e:** a drag Chromium ends before the release is made again, and no read of a drag waits for an element ([da28b41](https://github.com/develar/branch-deck/commit/da28b4164b6af2af4637484f1988a6640b5f33e0))
* **host:** the tests of brd-host here read no global git config, so no RAM disk of the host leaks per run ([31fc452](https://github.com/develar/branch-deck/commit/31fc452ed9f9290371e847b5644145d9af9a5e8c))
* **patronus:** the prompt for an agent counts the commits the robot tested and lists only what changed since ([bd16c7e](https://github.com/develar/branch-deck/commit/bd16c7e1481e02e09494889fa5db29d68efdfa5d))
* **update:** the prompt of a rebase without brd names the files and the git log, not the commits of each file ([4ec76f2](https://github.com/develar/branch-deck/commit/4ec76f2af7f49a681ea0e5f15f53fd03f7068d5a))


### Performance Improvements

* **sync:** the rechecks of the archived branches share one walk of the baseline commits since their notes ([5001cf0](https://github.com/develar/branch-deck/commit/5001cf0e47ee7ef77b2cffebefe1e4b1c871c6e9))
* **sync:** the remote status looks for the copies of remote commits above the remote branch by their paths, not by the patch id of every baseline commit ([01c0332](https://github.com/develar/branch-deck/commit/01c0332a20f2050ff31809d56fd8d2877c7c65bc))

## [1.45.0](https://github.com/develar/branch-deck/compare/v1.44.0...v1.45.0) (2026-12-12)


### Features

* **bd:** a branch another's running Safe Push lands says so in its Status cell, the robot on hover, with the commits it lacks ([f47c186](https://github.com/develar/branch-deck/commit/f47c186d07d577849f893338351418c1f07624cb))
* **next-step:** the landing needs before stand while those of a moved baseline are computed, not only of tips that moved ([4736620](https://github.com/develar/branch-deck/commit/47366208487402cc2d50942fea43ba861f4fa775))
* **next-step:** the restart of its own running Safe Push is the step where it helps, of a branch and of the header of an island ([7f5691e](https://github.com/develar/branch-deck/commit/7f5691e12b22a67b6866e86c1f353146c6a47903))
* **push:** a push that the remote fails for a moment goes again while every lease holds, and a start goes again while Patronus lacks the pushed branch ([ab89a36](https://github.com/develar/branch-deck/commit/ab89a3697e306e64acb5fc70c846fefbb2ca741f))
* **stack-island:** the header shows the running robot of the whole stack, its time and its actions, in place of its landing count ([7645e79](https://github.com/develar/branch-deck/commit/7645e796a585b02ec0443f29f074926de62463f2))


### Bug Fixes

* **log:** the parsers of rust-analyzer log only their warnings, and a span open a second or longer writes its close with elapsed_ms ([11cbca9](https://github.com/develar/branch-deck/commit/11cbca9b58264579e0871e2642e4ec505a1c226c))
* **review:** a change of a Python file is read by its grammar, as psi-syntax now gives Python tokens ([a6419df](https://github.com/develar/branch-deck/commit/a6419dfac6d67bc9a2ffcec00561e580f2ad1747))
* **specs:** the link of the tsconfig reader names the crate tsconfig of psi-syntax ([1478be1](https://github.com/develar/branch-deck/commit/1478be1ddcbe2c6a12cb1f2b86e66051b71f698f))


### Performance Improvements

* **trial-check:** a removal reads only the older files that name it, and a use the item can't reach allocates nothing ([8f76059](https://github.com/develar/branch-deck/commit/8f76059c132fd743212afe1b20473c6e5252a9b2))

## [1.44.0](https://github.com/develar/branch-deck/compare/v1.43.1...v1.44.0) (2026-12-11)


### Features

* **agents:** brd agents import adopts the agents of the scripts with their sessions and their runs in flight, without a restart ([3923b42](https://github.com/develar/branch-deck/commit/3923b428b64b784ec0317f9715f5a0bc14ad93d4))
* **agents:** brd agents resume queues a prompt that runs at once on an idle agent, else after the runs before it, with no process waiting for it ([e2ba3d7](https://github.com/develar/branch-deck/commit/e2ba3d7b07ce12e8cf75364f456f678fc7d1d43b))
* **agents:** brd agents spawn runs a headless claude -p of a fixed session under a supervisor of brd in a session of its own, and records every run ([4f2613f](https://github.com/develar/branch-deck/commit/4f2613fe44f069ff143e5456dd146bf7877cd89a))
* **agents:** brd agents status names each agent's state, run, context, cost, generation, lease and brd-host runs; brd agents stop ends a run, refused while it holds brd-host runs ([f574b4c](https://github.com/develar/branch-deck/commit/f574b4c5f94891734d9527b321a3b60db443fe8e))
* **agents:** brd agents wait prints each end its cursor was not told of, woken by a watch of the agents directory, never a poll of 30 s ([b2ec68d](https://github.com/develar/branch-deck/commit/b2ec68d3e7bdca3cc4200923805e9471ccebb87e))
* **agents:** past the context threshold the next run first asks the old session for a handoff, then a fresh session reads it ([a4cd39d](https://github.com/develar/branch-deck/commit/a4cd39ddb1bcc80ac0bb5dc7b4ea6bd168a87350))
* **brd-host:** a heavy run without --nice runs at niceness 0, as its turn reserved its cores; a light one stays at 10 ([238067f](https://github.com/develar/branch-deck/commit/238067f8d5f762ba8a7a8efab970b1d9c4038206))
* **brd-host:** a host file with "via": "ssh" reaches its agent through ssh -W ([cc27dcc](https://github.com/develar/branch-deck/commit/cc27dcc7b0bad5d5c80586ced94d344f404b487c))
* **brd-host:** a host's lane of measure classes goes ahead of every other heavy run and may take cores past the host ([6863de9](https://github.com/develar/branch-deck/commit/6863de92e143f9b669423363b61b561a69dd799f))
* **brd-host:** a Linux host runs its agent under systemd --user, and setup and upgrade take the brd-host of its package ([4175937](https://github.com/develar/branch-deck/commit/4175937e76c5441d4685d1c7154a7a3f65e7d971))
* **brd-host:** brd-host here runs a heavy command of a checkout under this machine's heavy turn ([d8e8c74](https://github.com/develar/branch-deck/commit/d8e8c743e9df16adf31ad834be69160c6448dd2d))
* **brd-host:** serve keeps one jobserver of the machine that every cargo naming it draws its jobs from ([7993710](https://github.com/develar/branch-deck/commit/7993710196817a85a220057671d31c3d7c7c454d))
* **brd-host:** the Linux packages carry brd-host and brd install links it ([171b09c](https://github.com/develar/branch-deck/commit/171b09c3af716b1b39a75263202bc4a180ca9794))


### Bug Fixes

* **build:** a prune moves an Air build aside before it removes it, and the copy of ide-host checks after it that its build is still in place, so a copy is never one file of a build emptied while it read it ([3787e21](https://github.com/develar/branch-deck/commit/3787e2195c313a9581ba41a3e95d5348ddff44fb)), closes [#306](https://github.com/develar/branch-deck/issues/306)
* **ci:** the Windows clippy passes, as lease_test imports reused_check only on unix, and the deb install job refreshes the package index first ([4d7333b](https://github.com/develar/branch-deck/commit/4d7333bb11e4f6879a591d58c7335d068e1b4405))
* **ci:** the Windows clippy passes, as the lease-pool lease_test imports SlotConfig only on unix ([937cacb](https://github.com/develar/branch-deck/commit/937cacbdba8c6e08c4982e6146de5ddc0dad8c7f))
* **lease:** a get hands out a warm index: the proof of a return holds only while its fsmonitor daemon runs, and a full checkout ends with a status that writes the index ([6800381](https://github.com/develar/branch-deck/commit/68003817eedc3b9e45dd52c16e0039215d4ce154))
* **lease:** on Windows a shell whose parent is gone cuts the chain of ancestors, so brd run from a bash script in a taken-over slot is not refused as lease_reclaimed ([6906f97](https://github.com/develar/branch-deck/commit/6906f976a3797bdf94440682fa6dfedb7b7dd8d6)), closes [#326](https://github.com/develar/branch-deck/issues/326)
* **lease:** the process scan of macOS reads again the argv of a process in its exec, so a declared server of a slot is never named other ([b0224f8](https://github.com/develar/branch-deck/commit/b0224f890fda38fcece1debf624aea73e244e06f)), closes [#307](https://github.com/develar/branch-deck/issues/307)
* **test-server:** a test binary that nextest runs outside its checkout finds the workspace root from CARGO_MANIFEST_DIR of the run, so the prebuilt runs on a host pass the tests that start the server ([a8e3385](https://github.com/develar/branch-deck/commit/a8e3385a4ef3d1fb30078e9f315ec72c5c85df3b))

## [1.43.1](https://github.com/develar/branch-deck/compare/v1.43.0...v1.43.1) (2026-12-09)


### Bug Fixes

* **diff:** Shift with the wheel scrolls a long line sideways in Chromium and JCEF, which send the delta horizontal ([ba3ade2](https://github.com/develar/branch-deck/commit/ba3ade265153103038404abb0542a1612ee34fe7))

## [1.43.0](https://github.com/develar/branch-deck/compare/v1.42.0...v1.43.0) (2026-12-08)


### Features

* **reviews:** Formal Approve approves a pull request at once, with the comment of a formal approval ([85295ad](https://github.com/develar/branch-deck/commit/85295ada4e7e215c7e8b30174e3835902c013ab1))


### Bug Fixes

* **update:** an RPM update installs through dnf or zypper, which take the unsigned package rpm -U refuses, and a failed install keeps the update ready ([40c12d4](https://github.com/develar/branch-deck/commit/40c12d4e07659ca308d2f45ff9978a4235ee5550))

## [1.42.0](https://github.com/develar/branch-deck/compare/v1.41.0...v1.42.0) (2026-12-07)


### Features

* **patronus:** a profile chosen beside an open pull request starts through the API, Safe Push Without Review is offered at rows 8 to 10, and the merge closes that pull request ([0295f15](https://github.com/develar/branch-deck/commit/0295f1566164bc9e40b983108f086953760171a4))
* **patronus:** another profile restarts the Safe Push running on the last commit, canceling it first, from Safe Push With Profile and brd safe-push --profile --cancel-running ([4a53f89](https://github.com/develar/branch-deck/commit/4a53f89903788be7682f19c892ffba0251cd1aa1))
* **settings:** Escape saves the typing of a field, Safe Push When Approved offers the groups Patronus names, and its opt-in names them by Always for ([cf2121a](https://github.com/develar/branch-deck/commit/cf2121ac4fdae6cc74700bbddb7ceeec455d0b83))


### Bug Fixes

* **ci:** the layout reads of the branch-table benchmark are summed, and the helpers the lease tests copied are shared, so vp check and lint:cpd pass ([5e3cfec](https://github.com/develar/branch-deck/commit/5e3cfec7d2893a214f034981902afeb5505bb2c6))
* **patronus:** a profile chosen in the popover of a Safe Push whose approvals are missing starts it without review, never swallowed by the mark of Safe Push When Approved ([ec785da](https://github.com/develar/branch-deck/commit/ec785da9a77f4de28a6ba06c94d122f65245fa93))
* **symbols:** a Rust method call on a typed parameter or let needs the commit that adds the method to that type, also in another crate ([c66891b](https://github.com/develar/branch-deck/commit/c66891b45ee2a9ed2f19a43680d8c6721d984927))

## [1.41.0](https://github.com/develar/branch-deck/compare/v1.40.0...v1.41.0) (2026-12-07)


### Features

* **brd-host:** a run of prebuilt artifacts: the host keeps them as objects by SHA-256 and the command finds them in BD_HOST_ARTIFACTS ([385b35f](https://github.com/develar/branch-deck/commit/385b35f588e510838b60c09e53b36e12ca3aceb6))
* **brd:** `brd lease follow` moves a lease onto the tip of its home branch without landing ([1817702](https://github.com/develar/branch-deck/commit/1817702ce6cf9aa755af6ca10a88f72295712c27))
* **landing:** Safe Push All of Your move marks the pull request of every unit that waits for the user's groups, told in one toast ([299693b](https://github.com/develar/branch-deck/commit/299693ba0aa6722137a866839dd3fd7debb967f6))
* **lease:** a get reuses a free slot proven clean since its return without a status ([e20ea31](https://github.com/develar/branch-deck/commit/e20ea3152d14b1fe40fd0c4b306c34a57b7ffab0))
* **lease:** a return leaves its trash to a sweeper process at the lowest priority and answers before the delete ([7bb7f08](https://github.com/develar/branch-deck/commit/7bb7f08763ccf016d77dfafe5562f08c43ed7416))
* **rust-affected:** `--build here` builds a middle or large run on this machine and sends its binaries, so the host only runs the tests ([03ed035](https://github.com/develar/branch-deck/commit/03ed0352e97cd53bd52ac16f8657a1141f62f280))
* **safe-push:** a marked pull request is listed every minute, a window focused or not ([682836f](https://github.com/develar/branch-deck/commit/682836f194a5816b3907d84339361fa801a5766e))
* **safe-push:** a marked pull request keeps its session watched with the window closed, and the whole stack marks the pull request of its stack branch ([1644243](https://github.com/develar/branch-deck/commit/1644243320b033b93cb75ac58410afefb7251851))
* **safe-push:** a review bot that asks for a person to read a pull request turns its wait into Request Review…, told once in a toast with Open Verdict ([6197abd](https://github.com/develar/branch-deck/commit/6197abd2d23d940b12a1b820f401047551937e1c))
* **safe-push:** Safe Push When Approved marks the pull request for the groups the user named, and the app starts it from its comment once a new approval of its head arrives ([bc39ebd](https://github.com/develar/branch-deck/commit/bc39ebdc8e7b39777a0b6f6af6ef270bcbdfc93f))
* **safe-push:** the start by an approval is told in a toast that names whose approval it was, and a start held for commits the approval didn't see asks for their push ([65b08d7](https://github.com/develar/branch-deck/commit/65b08d731027909cf6affd585a9545850a981c11))


### Bug Fixes

* **brd-host:** a wait for a run of an artifact set says that it waits for its files, and an upgrade waits for an upload of an object that goes on ([c64572e](https://github.com/develar/branch-deck/commit/c64572e17e4a12d41fa642fb31b12ca00550cd93))
* **lease:** a trim keeps a dirty free slot and one never returned, and moves only a directory of its repository ([9c658ca](https://github.com/develar/branch-deck/commit/9c658ca3dfcefa68cc8350836b90b052a4558c8b))

## [1.40.0](https://github.com/develar/branch-deck/compare/v1.39.1...v1.40.0) (2026-12-06)


### Features

* **bd-host:** a run id alone names its host and its checkout, and status is runs ([6218c73](https://github.com/develar/branch-deck/commit/6218c73041bf71c24c683bd78022058953afb235))
* **bd-host:** an agent waits for a long run with one brd-host wait in the background ([2dfd8a6](https://github.com/develar/branch-deck/commit/2dfd8a6a80a1e4c0920a04131870c575fc5d03f9))
* **bd-host:** run --max-queue refuses at once a run that its host would start later than the bound ([4d3c1f0](https://github.com/develar/branch-deck/commit/4d3c1f0bfa4706ade526915239aa8f10e830a467))
* **brd:** brd fixup commits the staged change as the fixup of an older commit, and brd takes a revision ([8bd8aba](https://github.com/develar/branch-deck/commit/8bd8abaf07c289a1a28578a88cd9429e6f26d7ad))
* **brd:** brd fold, squash and drop rewrite the unlanded commits of a lease on its detached HEAD ([bf3e58b](https://github.com/develar/branch-deck/commit/bf3e58b850950420f251bb26368e42fbbb5c9459))
* **brd:** brd notes names where the notes of a session go, those of its lease or of a holder without one ([0c6e075](https://github.com/develar/branch-deck/commit/0c6e0758f6ec8da5d330b73f76cb581528b4d2fc))


### Bug Fixes

* **bd:** the frontmatter of the skill is YAML a strict parser reads, its description a quoted string ([5971074](https://github.com/develar/branch-deck/commit/5971074ba23081bbbbb23238075e4a5cf2ddc1c0)), closes [#287](https://github.com/develar/branch-deck/issues/287)
* **brd-host:** the test of a program started after the SIGINT execs it after the trap, as bash 3.2 may run a trap with SIGINT blocked ([df853eb](https://github.com/develar/branch-deck/commit/df853eb03c5333846e5e82d47acf941ea1e7e894))
* **brd:** a return of a gone lease id names the lease, unchecked_tree runs the last check again, lease status --brief, and the skill says to parse stdout alone ([ecce49c](https://github.com/develar/branch-deck/commit/ecce49c3cc274a41a4d394e9e309afa784eb46f7))
* **next-step:** a stale readiness the rows don't read holds no action back, since nothing asks it ([18c3d12](https://github.com/develar/branch-deck/commit/18c3d127c2c41948fd14bea1617cb1822434b5ab))
* **next-step:** once Patronus answers again, a readiness kept of the same ask is fresh, so its Safe Push no longer waits for an ask nobody makes ([626b1d0](https://github.com/develar/branch-deck/commit/626b1d0e6eb0949d7cec963e9d2551d3bb693e35))
* **sync-utils:** a watcher whose directory went before its thread started it is no warning, and a dropped watch starts none ([2a0a0f3](https://github.com/develar/branch-deck/commit/2a0a0f3fb09f412413d4f35a2c2dc8536f0f5598))

## [1.39.1](https://github.com/develar/branch-deck/compare/v1.39.0...v1.39.1) (2026-12-05)


### Bug Fixes

* **app:** a Safe Push asked before the facts of its next step goes to the plan instead of doing nothing ([d68ffe4](https://github.com/develar/branch-deck/commit/d68ffe419b5edea44aafc93ea6f75a4492a76c08))
* **app:** the popover of a start says its status on a line of its own, a refusal of the step alone with its way out, and holds its Dry Run as the step does ([c2ddd04](https://github.com/develar/branch-deck/commit/c2ddd04d8cb8b629b93507ff387f63ad0d345da8))
* **app:** the popover of a start that waits says the words of its step, and Escape or a press outside every control ends a click that waits ([510abb4](https://github.com/develar/branch-deck/commit/510abb4fbe538f7f0ceb38c1fd96f7b287fe3c3f))
* **bd:** a sync pairs with the merged pull requests of a listing that came before its update check asked them ([d5890b5](https://github.com/develar/branch-deck/commit/d5890b5f9be144a4d39e3b34c3aa9fd35cc8b514))
* **bd:** a sync tells a copy once its fast-import ended, so the review check of a tip never reads a bad object ([4675603](https://github.com/develar/branch-deck/commit/4675603238419201ea8cc478d075ae5647d45861))
* **bd:** an operation answers once the patch of its end went to the windows, so S right after a refused start opens its popover ([15e314e](https://github.com/develar/branch-deck/commit/15e314eb38bb7d6e3e25f9a047571b8ec9159a2f))
* **brd-host:** a process that starts a program after the SIGINT of a cancel reached it gets SIGINT again, at each look a second apart ([7ed5681](https://github.com/develar/branch-deck/commit/7ed568175c893c4402305ef57e59ff86cf50e1ba))
* **e2e:** an update's toast is waited for beside its answer, and its count of syncs once its run ended in the window ([03268ff](https://github.com/develar/branch-deck/commit/03268ff83d942eb5d5333d41a322ecab2b5e01a7))
* **e2e:** the stack island tests wait for the plan a click of a start reads before they look for its popover ([cb23c2e](https://github.com/develar/branch-deck/commit/cb23c2ea2cd9d97bee7cef000044f02b506e7555))
* **e2e:** the starts of the whole stack from the island's ⋯, S on its header and S on its root's row are a test each ([ff366f0](https://github.com/develar/branch-deck/commit/ff366f0584f78ca21a32a62b517f9a0394d4a492))
* **test:** the host table test names e2e:affected a heavy script, as its pnpm e2e* pattern runs it ([344fe32](https://github.com/develar/branch-deck/commit/344fe3294607e8d8138695d237a02b29dbd27bd3))
* **test:** the outsiders test gives each look its time, so the cores of its busy loop do not depend on the load ([9389a8c](https://github.com/develar/branch-deck/commit/9389a8c25465e25c875d5826f1794fe6713abab5))
* **test:** the stale-index test of accio reads the niceness whole, and no held fake outlives its test ([d1242b1](https://github.com/develar/branch-deck/commit/d1242b1ba7141210c074f2c6b255cb6c51279e47))


### Performance Improvements

* **app:** the command palette loads its dialog at its first open, and the font preload names the URL of the stylesheet ([ae585c4](https://github.com/develar/branch-deck/commit/ae585c4c6a680ea69fe8f896aa108334f1a3c8cf))
* **test:** a history keeps its pack, a template's remote is one pack-objects, fixtures read files instead of git ([00713cb](https://github.com/develar/branch-deck/commit/00713cbbd4bf200e23f5e4b257df9059d6f0933a))
* **test:** the large-stdin test asks for the empty tree with --buffer, the bindings are exported once at opt-level 3 ([c37b7b2](https://github.com/develar/branch-deck/commit/c37b7b24d9e60b9657493f701e90f4eb0e3a8984))
* **test:** the source scans read the workspace once a process and search each text in one pass ([b8b7fbc](https://github.com/develar/branch-deck/commit/b8b7fbcaaba7f5646345eec89f8c3f08ee0f33f2))

## [1.39.0](https://github.com/develar/branch-deck/compare/v1.38.1...v1.39.0) (2026-12-04)


### Features

* **bd:** a Safe Push starts beside a running Safe Push that lands the same commits once its popover warned, never an error ([1160b4d](https://github.com/develar/branch-deck/commit/1160b4d69fd22b1875e9dab1007c4f3a313f083f))
* **brd-host:** a low run yields to the runs of other groups, at most 8 times, and the history keeps the priority of a run ([701acc0](https://github.com/develar/branch-deck/commit/701acc07824347017d0e55720c60504959d9c22c))
* **brd-host:** a pin of a lease is a preference: a run of another checkout that finds no idle unpinned slot takes the idle pin used longest ago, unless a run of the pin waits for it ([c28f011](https://github.com/develar/branch-deck/commit/c28f011de3baddfc17f64ae54e97580ddb7c6571))


### Bug Fixes

* **bd:** a focus whose poll is not due arms it a minute after the last poll, so a focus that comes and goes never pushes the poll back ([8ae3897](https://github.com/develar/branch-deck/commit/8ae38979fb8e6c54c8f358853073bd7337d4c776))
* **bd:** a robot the session saw start canceling is polled every five seconds for three minutes, focused or not ([ca2605d](https://github.com/develar/branch-deck/commit/ca2605deff7523913ba0f3bc9689a0dd611d8f37))
* **bd:** a start refused for a robot that cancels on the last commit says "A Safe Push of the last commit is still canceling" ([8cd6ee1](https://github.com/develar/branch-deck/commit/8cd6ee1750e59a0846ccacb30aa97b67e9b7984d))
* **bd:** the test of a robot on the last commit names whether it cancels, and FRAME_SCHEMA 35 for the beside reason and row 11′ a frame holds ([1c3c848](https://github.com/develar/branch-deck/commit/1c3c84849a0459672422b5850d9109430a43edf1))
* **brd-host:** `brd-host slots` says the host keeps at most N slots and a fill adds none past it, and a run whose pin went while it waited leaves its wait, named in the spec and a test ([0d785c7](https://github.com/develar/branch-deck/commit/0d785c7bc31963844f35ae55ad916bfac2bea404))
* **brd-host:** the series of the heavy turn drops the dry backfill, which found 9 starts in a week, and `serve` is no outsider by the CPU time of the runs it reaps ([f582c27](https://github.com/develar/branch-deck/commit/f582c2768f0069ea4d0b705c34bfc87a2f0cece5))

## [1.38.1](https://github.com/develar/branch-deck/compare/v1.38.0...v1.38.1) (2026-12-03)


### Bug Fixes

* **bd:** an edge restarts what it needs only where the row of that branch offers its restart ([ccbe803](https://github.com/develar/branch-deck/commit/ccbe803889c57c3e401af6c6dada91f2f6d5d931))
* **fixups:** the plan of the fixups comes with the table of each sync, so a reload or a prefixed fixup keeps the squash ([95c199b](https://github.com/develar/branch-deck/commit/95c199ba30d0842cf4f106692c3e9ef753023535))
* **session:** an archived branch without a result is unchecked in the table of its run, and the previews ask again by the commits revision ([931bb69](https://github.com/develar/branch-deck/commit/931bb690e8946ad5b8a7e59ad0161d3f8c4d5280))

## [1.38.0](https://github.com/develar/branch-deck/compare/v1.37.0...v1.38.0) (2026-12-03)


### Features

* **brd-host:** branchdeck.hostRamDisk gives each run a TMPDIR of its own on a RAM disk of the host, which its end removes ([e363c63](https://github.com/develar/branch-deck/commit/e363c63ad2e2f3dbccf3010fe39965d1652ae987))
* **lease:** a return stops the daemons that [slot] of .branchdeck.toml declares as servers of a slot, and the ones it ignores keep no slot busy ([8ffa8ee](https://github.com/develar/branch-deck/commit/8ffa8eed62af5d2cb63cb81044446745d9f1725f))


### Bug Fixes

* **bd:** an edge restarts the failed robot of what it needs only where the session offers that restart ([6368315](https://github.com/develar/branch-deck/commit/636831545af665f7c3dc7eb994904135c0723dfb))
* **bd:** the web addresses of a text are links, a link opens through the opener and takes its click, and the note of a parked branch reads whole ([94f381a](https://github.com/develar/branch-deck/commit/94f381a4816f5811d677d97c7581fdc9290af2d9))
* **host:** a look of the heavy queue that changes nothing takes no lock, and a take of the lock of a table wakes no wait ([07a91cb](https://github.com/develar/branch-deck/commit/07a91cbd8248d8d72330073e38d30adf4008e444))

## [1.37.0](https://github.com/develar/branch-deck/compare/v1.36.0...v1.37.0) (2026-12-02)


### Features

* **bd:** Take Out of Stack takes one branch out of its stack, and one "Stack ›" gathers the stack items of the branch menu ([3bb400b](https://github.com/develar/branch-deck/commit/3bb400b04568095aa2eb882b68e9c8cf233e1c39))


### Bug Fixes

* **brd-host:** the note of a forgotten pin is removed through fs_retry, as the scan of removals asks ([8f74ebd](https://github.com/develar/branch-deck/commit/8f74ebd65e4802861f64f4eb934cf9948a91a7ae))
* **ci:** the guard of rust:affected reads only the paths git knows, and a Windows build imports REBUILDING_NOTE only in its unix test ([74759bb](https://github.com/develar/branch-deck/commit/74759bbf6dfcb9538bb510c74051dc8aa3cc50ba))
* **test:** the fill tests of host slots assert on Windows that a volume without measured free space adds no slot past hostSlots ([5b1e271](https://github.com/develar/branch-deck/commit/5b1e271a0cebe78f24483f1108e0493e0599e604))
* **test:** the Windows branch of the fill tests of host slots is one helper, not a clone jscpd fails ([6524940](https://github.com/develar/branch-deck/commit/65249403f843b9b4b7e97fd1d05d29b0ab29c1f6))
* **trial-check:** the app's search of a conflict fix fixes the conflicts only and reads no dangling reference ([3c94302](https://github.com/develar/branch-deck/commit/3c943028b3adb6e34f5a2190e4f4d66f5390d1d4))
* **trial-check:** two private Kotlin functions of two files are no duplicate, and a whole stack is not refused for a use a branch of it changes ([a231498](https://github.com/develar/branch-deck/commit/a231498d336b630cb1bd10cedb6b0c930283b25f))


### Performance Improvements

* **model:** a derive decides the next step of each row once, for its node and its Status cell too, and the rare parts of a step view are boxed ([1cfab68](https://github.com/develar/branch-deck/commit/1cfab683fae9c29d1fc62332e8e570daae3de1dd))
* **test:** sha2 builds optimized in the dev profile, so a serve of a test hashes its 50 MB binary in 25 ms, not 500 ([b7c765c](https://github.com/develar/branch-deck/commit/b7c765cab89b8857a71d8bd04ceb6ae9629d93e3))

## [1.36.0](https://github.com/develar/branch-deck/compare/v1.35.0...v1.36.0) (2026-12-02)


### Features

* **brd-host:** a host slot pinned to a lease keeps one warm tree for its runs, the keeper keeps it hot, and the pool grows with its pins ([d575032](https://github.com/develar/branch-deck/commit/d575032905db5e96fe1d531d998b55f638a0d921))
* **brd-host:** a minute of the heavy turn whose load outside the heavy runs reaches 4 cores names the processes that took it ([543a5be](https://github.com/develar/branch-deck/commit/543a5bef3b7e1ea4cfd2a19b995672ded9d063d1))
* **brd-host:** the command of a run that is not heavy has 2 h, then the host interrupts it and ends the run with light_timeout ([f1453e8](https://github.com/develar/branch-deck/commit/f1453e8f0a3d0a436ea4ec6e9c61dd6c34ace37f))


### Bug Fixes

* **brd-host:** a fetched file larger than 64 KiB comes whole: the writes of the link check the limits its reads check ([ef777ee](https://github.com/develar/branch-deck/commit/ef777ee2e1accca71af0c7e4d998cc05e5caa319))
* **brd-host:** a fetched path keeps a `:` of its name, which only a client on Windows skips ([9f8b37b](https://github.com/develar/branch-deck/commit/9f8b37b24279198b85532d7b9d100d23e492cbde))
* **brd-host:** a shrink limit caps the slots of the pins instead of switching them off, and `brd-host slots` names the shrink that kept it ([9fc9cd2](https://github.com/develar/branch-deck/commit/9fc9cd29cd6fabb313cd51a43322212209475dd0))
* **brd-host:** the keeper names the rule that freed each host slot, and brd-host disk walks a slot it cleaned before showing its size ([bfd7d57](https://github.com/develar/branch-deck/commit/bfd7d573c9818de1c265ad28cddcad0321965a3f))
* **lease:** a clone leaves out the nested worktrees and repositories of its source, and a failed get leaves no slot or branch ([f57c1a0](https://github.com/develar/branch-deck/commit/f57c1a0e5bded08b4c31d3372c3e4839164530c5)), closes [#293](https://github.com/develar/branch-deck/issues/293)
* **review:** only a commit that moved a watched branch supersedes the read ahead of the plans ([9d0a06b](https://github.com/develar/branch-deck/commit/9d0a06bb775a8376bad9b098de2da7af820777b4))

## [1.35.0](https://github.com/develar/branch-deck/compare/v1.34.0...v1.35.0) (2026-12-01)


### Features

* **brd-host:** a waiting heavy run lasts while a client is in contact with it, and only one without a contact for 2 h ends abandoned ([a38b964](https://github.com/develar/branch-deck/commit/a38b9649c412b7a25975eddc7517b317d755ba90))
* **brd-host:** an address whose client passed a handshake gets 64 handshakes at a time for an hour, not 8 ([f14ad0f](https://github.com/develar/branch-deck/commit/f14ad0f459fbd9cfe23ae18243b73dfdaca719c6))
* **brd-host:** brd-host wait watches its run on one connection that the agent holds until the end, not a new connection every 5 s ([d4def52](https://github.com/develar/branch-deck/commit/d4def52fc3ed76eea7e9b3d60ccbf7d76d575d21))
* **brd-host:** brd-host withdraw takes a waiting heavy run of its checkout out of the queue, and it ends with withdrawn ([28e1a0f](https://github.com/develar/branch-deck/commit/28e1a0f3a25c8b0d9a89909bfe18ca2c7b998382))
* **brd-host:** the agent logs each heartbeat that goes out more than 30 s late, with the run or request and its client ([361aa66](https://github.com/develar/branch-deck/commit/361aa66d7df9935b1a65644ffceac9ea32ce6008))
* **patronus:** the new Patronus API is the only one: its switch and the requests of each build are gone ([c41f225](https://github.com/develar/branch-deck/commit/c41f2256c599b9487974d96a73683f2792cb0dee))


### Bug Fixes

* **bd-host:** the CLI tests drain the stdout and stderr of each client they spawn, so a pipe they read late never blocks its follow ([44c2e30](https://github.com/develar/branch-deck/commit/44c2e3048c45e2aaafec8ce5e4bccd5216c42951)), closes [#295](https://github.com/develar/branch-deck/issues/295)
* **bd:** the app and brd raise their open-files limit before any git ([6dc9244](https://github.com/develar/branch-deck/commit/6dc92447ee95bc5162a1ff48e65cb0d8d7b1c6e0))
* **brd-host:** the agent reads and writes the disk of every request on the blocking pool, so no heartbeat of a follow waits for a slow disk ([acdb362](https://github.com/develar/branch-deck/commit/acdb362e1dc8fa7efa242fcf886871d8d8c7cfa3))
* **landed:** a push of the branch itself is reported as landed ([b1e0200](https://github.com/develar/branch-deck/commit/b1e0200eebcca558f76e163aded77aaa6c030824))

## [1.34.0](https://github.com/develar/branch-deck/compare/v1.33.0...v1.34.0) (2026-12-01)


### Features

* **review:** the app rebuilds a stale accio index once and reads the plan again after ([c3007ba](https://github.com/develar/branch-deck/commit/c3007ba9a650698fba98705e03ba0f1c0465423c))


### Bug Fixes

* **patronus:** Branch Deck starts a robot as CUSTOM, named by its branch ([3961cf8](https://github.com/develar/branch-deck/commit/3961cf80b91a7e880e2b3ed719d0403a623fe4bc))
* **patronus:** the reviewer groups of the pre-check take their files from Patronus alone ([67d7648](https://github.com/develar/branch-deck/commit/67d76488016ddbb343f4c7b76bbcecd5e81befc8))
* **review:** accio's exit 3 is no index with its reason, not a failure ([c9205bb](https://github.com/develar/branch-deck/commit/c9205bb734b15843e3cf56155bb6317bc8abc6ac))

## [1.33.0](https://github.com/develar/branch-deck/compare/v1.32.0...v1.33.0) (2026-12-01)


### Features

* **diff:** a name of Python's data model has PyCharm's colour of a special name, apart from a built-in ([4066ee8](https://github.com/develar/branch-deck/commit/4066ee8a00f5286b4b3a6ea1386f68a24ed9d07e))
* **diff:** a Python file is coloured by the backend from ruff's tree, as PyCharm colours it ([c053226](https://github.com/develar/branch-deck/commit/c0532266c7583c3ad8ac6bc78b20cd0d64f0d9dd))


### Bug Fixes

* **patronus:** Patronus finds a repository on GitHub by its alias too ([06fc1fe](https://github.com/develar/branch-deck/commit/06fc1fe4c99f62f48849fcb94cd01109db056902))
* **patronus:** Patronus finds a repository on Space by its alias again ([71fe780](https://github.com/develar/branch-deck/commit/71fe78088c0808f1214766161cfead909f74f35a))

## [1.32.0](https://github.com/develar/branch-deck/compare/v1.31.1...v1.32.0) (2026-11-30)


### Features

* **patronus:** Patronus lands a repository on GitHub and finds it by its URL ([fb5bc57](https://github.com/develar/branch-deck/commit/fb5bc57656d646e04a9d79a9c0bb0f33bd018cfe))

## [1.31.1](https://github.com/develar/branch-deck/compare/v1.31.0...v1.31.1) (2026-11-30)


### Bug Fixes

* **cli-tools:** a slow line of an action no longer costs the lines that came after its child exited ([f4a09af](https://github.com/develar/branch-deck/commit/f4a09af45eb2cb1e98f9a5337b3c7bf20bca76d7))
* **git:** a slow handler of the progress lines no longer costs the report of a push after git exits ([bedead7](https://github.com/develar/branch-deck/commit/bedead75b79b4aec591da63ce9714e4dbb5254b7))
* **test:** the test of the rest of a host beside a run gives its second sample a second, not what passed since the first ([065fbc1](https://github.com/develar/branch-deck/commit/065fbc1fecd44cf484819a392c5449a54d3e1f35))

## [1.31.0](https://github.com/develar/branch-deck/compare/v1.30.0...v1.31.0) (2026-11-30)


### Features

* **review:** a Rust declaration moved into a module the crate root re-exports keeps its path in the API ([9a7681c](https://github.com/develar/branch-deck/commit/9a7681c14ad999345dc6aecf7707e4c6e3f77161)), closes [#281](https://github.com/develar/branch-deck/issues/281)


### Bug Fixes

* **move:** the finish of a killed move merges only the paths it did not write, and finishes on Linux where a file took the place of a directory ([3c64712](https://github.com/develar/branch-deck/commit/3c64712c2f3dbfc917546c02a2c45014a6678354))
* **review:** a file split into modules reads as moves, its old places the move alone ([1d591c1](https://github.com/develar/branch-deck/commit/1d591c13b30990afd99636d595698bb430e10e11))
* **test-utils:** a macOS without instruction counters (a VM) counts the work of a thread in its CPU time ([06b8a34](https://github.com/develar/branch-deck/commit/06b8a34d3a6c572abdf637fa57a18176745859e6))
* **test:** a test sets the time of a directory on Windows, and names a slot as the state does ([79fc07b](https://github.com/develar/branch-deck/commit/79fc07bd4ee7390d30d4d3a12f1e6d1729542bab))
* **test:** the tests build on Linux and Windows again ([25e2a48](https://github.com/develar/branch-deck/commit/25e2a483436fa4b60ac3af5121a823a5e376db1e))
* **test:** the tests keep the bytes of the blobs under the system config of Git for Windows and read its link targets ([5f2d9a3](https://github.com/develar/branch-deck/commit/5f2d9a36d14754a414a378db8e793bed8712d29b))
* **test:** the tests of the lease build on Windows, and the process of another session in a slot has a group of its own on Linux ([53d63e2](https://github.com/develar/branch-deck/commit/53d63e21c78d6f3068c7702d02749872f3b76faf))
* **update:** a rename upstream that changes only the case of a name is not in the way on a case-insensitive file system ([e7e5c8f](https://github.com/develar/branch-deck/commit/e7e5c8f1d423cf06413c008b333e71822f5af70d)), closes [#288](https://github.com/develar/branch-deck/issues/288)

## [1.30.0](https://github.com/develar/branch-deck/compare/v1.29.0...v1.30.0) (2026-11-27)


### Features

* **air:** Start in Air opens the New Session tab of Air with the prompt, and the dialog is gone ([7c8d0b8](https://github.com/develar/branch-deck/commit/7c8d0b8413ed4aa263e02775b5629d0d3232d160))
* **landed:** a pull request GitHub merged is a candidate of the commits it pushed, by its merge commit, after a conflict ([54ccc1a](https://github.com/develar/branch-deck/commit/54ccc1a562c63c77e40da6300ebe3d5d9dedda2b)), closes [#284](https://github.com/develar/branch-deck/issues/284)
* **update:** brd update asks GitHub for the merged pull requests once, only after a conflict ([f79b691](https://github.com/develar/branch-deck/commit/f79b6919707ed826ab917d7ae283b62b613f1752)), closes [#284](https://github.com/develar/branch-deck/issues/284)


### Bug Fixes

* **air:** the corpus copy of Air is the one of its trimmed local apps, and a refused draft is worded by the codes Air answers now ([17cbcfc](https://github.com/develar/branch-deck/commit/17cbcfc9f6fe251338a433d114ec91d85680cad7))
* **bd:** a command brd prints carries the --prefix of its command line, so run as printed it acts on the same branches ([6e048e9](https://github.com/develar/branch-deck/commit/6e048e901bb8cad8bb4b0433bce92719e905262b))
* **shown:** the brd output of a shown review says what was done: the close of an open one names the branches it deleted, a reviewer recorded in a draft is in reviewers ([0917554](https://github.com/develar/branch-deck/commit/09175543dc22eda6b143ef5dda0fbbec5c4592a0))
* **update:** the test of the round of a pull request squashed with a review edit runs `next` as brd prints it, with its --prefix ([b0bbe0c](https://github.com/develar/branch-deck/commit/b0bbe0c0a30e3873769105b858554b0a54819d96)), closes [#284](https://github.com/develar/branch-deck/issues/284)


### Performance Improvements

* **update:** brd update knows from the rev-parse of its directories that its worktree has no resolve session, without a cat-file ([5095cb4](https://github.com/develar/branch-deck/commit/5095cb406b6dcd4b91b5968cd9f55f5ac1de08e9))

## [1.29.0](https://github.com/develar/branch-deck/compare/v1.28.0...v1.29.0) (2026-11-27)


### Features

* **brd-host:** a heavy run without a measure takes the measure of its program, else half of the host, not the whole host ([c2deac9](https://github.com/develar/branch-deck/commit/c2deac9d027e99d722658a9e7d08de479511daa2))
* **brd-host:** the default group of a heavy run is the session that holds the lease, a priority orders the runs of a group, and the gate of an amended head supersedes the waiting one ([df1fc41](https://github.com/develar/branch-deck/commit/df1fc41524362cddff738934078cb93ea8d003f4)), closes [#279](https://github.com/develar/branch-deck/issues/279)
* **safe-push:** --keep-running starts a Safe Push beside a running one of another subject that lands the same commits ([bc3bb4b](https://github.com/develar/branch-deck/commit/bc3bb4bc5cf926c3ab98d50df01ea87ead012082))
* **shown:** a branch that landed and left the table gets its review after landing from its row of the Landed island ([88b32c6](https://github.com/develar/branch-deck/commit/88b32c6c2ab09f6e4418559460b429e10c7826b5))
* **shown:** a review after landing is marked ahead of the landing and opens on whatever landed the branch since, a branch with its own pull request included ([8093c6f](https://github.com/develar/branch-deck/commit/8093c6fbc27089f44659de78ac3852c906501afd))
* **shown:** a review after landing is titled "[post-merge review]" on GitHub, once, and the page shows its title without it ([115a5a6](https://github.com/develar/branch-deck/commit/115a5a6b6445eaf5003b4bd8a4ffd6da324fb838))
* **shown:** the branches of a review after landing closed on GitHub are deleted an hour after its close ([f900284](https://github.com/develar/branch-deck/commit/f900284bae99d3b9f305b77f9dc8ff2022b2a356))


### Bug Fixes

* **e2e:** the review of an unapplied branch is split from its Reapply in the window, and the tests of an unapplied branch start from a template with docs unapplied ([7141db3](https://github.com/develar/branch-deck/commit/7141db382f6b9b94380e8b5899a07b23b2318b17))
* **landed:** the commits that a clean replay leaves empty land as the squash their changed lines sum to ([395b0fa](https://github.com/develar/branch-deck/commit/395b0fa8340899f588138a36f4b9ec1fdefb829b)), closes [#283](https://github.com/develar/branch-deck/issues/283)
* **push:** a long refusal of the remote keeps the toast in the window, said once without the progress of a mirror ([a9aebdc](https://github.com/develar/branch-deck/commit/a9aebdc3e7e8a0ab9d8e6b84496d5eb4c91e8373))
* **shown:** a fix that conflicts on the commits of a review after landing takes the files as master has them after the fix, and the fixes after a conflict still apply ([4b9bf4f](https://github.com/develar/branch-deck/commit/4b9bf4f49e149d83c5dfdff7ef6731a9e5ac0136))
* **update:** a pull request squashed by GitHub, whose later commit rewrote an earlier one, lands as the squash instead of stopping on a conflict ([b62c9c7](https://github.com/develar/branch-deck/commit/b62c9c79174126583c29e820c719f3a7dd1da54e)), closes [#265](https://github.com/develar/branch-deck/issues/265)

## [1.28.0](https://github.com/develar/branch-deck/compare/v1.27.0...v1.28.0) (2026-11-26)


### Features

* **brd-host:** runs --json and the history name the slot of a run and how its lend chose it, and stats the share of runs that got the slot of their affinity ([50e855e](https://github.com/develar/branch-deck/commit/50e855e99574c13d9b92d74adf31e709ecab1a35)), closes [#280](https://github.com/develar/branch-deck/issues/280)
* **brd-host:** the heavy queue takes turns between the groups of its runs, `brd-host run --group` or `BRD_HOST_GROUP`, so the many agents of one session no longer keep the heavy runs of others waiting behind all their runs ([68569e7](https://github.com/develar/branch-deck/commit/68569e7e51af4e43f17bce5265af510ced942f2a)), closes [#279](https://github.com/develar/branch-deck/issues/279)
* **lease:** each end of a lease cancels the runs of brd-host that the lease leaves, through `brd-host cancel-unfinished` ([29a7226](https://github.com/develar/branch-deck/commit/29a7226e83e23564fc84443a84b43434c1b63b68))
* **push:** Push Rebased Branch pushes a branch only rebuilt on a newer baseline, and a Safe Push, a Dry Run, a restart and Create Pull Request push it first ([f8284f0](https://github.com/develar/branch-deck/commit/f8284f0251c64f8327bba42538fb00de11fd9df5))


### Bug Fixes

* **brd-host:** a cancel after its command exited leaves a run complete, and stats counts the first run of a checkout by its lend and a cancel as an outcome of its own ([933e168](https://github.com/develar/branch-deck/commit/933e168f7175ce7891992d54b40f18dd28a6562d))
* **brd-host:** a host that ran the first build of the groups keeps its heavy turn after an upgrade, and a run that an agent starts again keeps its place among the groups ([e5fa48d](https://github.com/develar/branch-deck/commit/e5fa48da764522d47179a18e1d9eba187a4ef56e))
* **brd-host:** a short run at the end of the heavy queue no longer stops the turns of the groups, and the estimate of a start places a run exactly where its join puts it ([0ddf002](https://github.com/develar/branch-deck/commit/0ddf0023412a0d8f5878d6b3a0a9a086be7cc4af))
* **brd-host:** stats tells per command what the warm hits, the hits on a cleaned slot and the misses of the host slots took, why a run missed the slot of its checkout, and leaves out every cancelled command ([06791d0](https://github.com/develar/branch-deck/commit/06791d029d4c8bd9c848f78bf8e6af097eb57de3))
* **conflict-fix:** a conflict is fixed by stacking the branch on what it needs before a commit leaves its group ([66113ce](https://github.com/develar/branch-deck/commit/66113ce39c13806bf881eb11741def7175e12e27))

## [1.27.0](https://github.com/develar/branch-deck/compare/v1.26.0...v1.27.0) (2026-11-26)


### Features

* **air:** Start in Air is a local app of local AHP: the IDE starts the default of its New Session button without an agent, and the toast follows the row of the local session id ([9e2984e](https://github.com/develar/branch-deck/commit/9e2984ecffe5528dddc120648268a5ec45b7601a))
* **git-ops:** the local changes of a lease slot become patches that their trees prove, no file and no index entry of the slot changed ([cec32c2](https://github.com/develar/branch-deck/commit/cec32c24f84aacec9d37b6e0027c8f5d3272835f))
* **lease:** a get and brd lease reclaim preserve the quiet local changes of an idle lease in its notes and take its slot ([8044dfd](https://github.com/develar/branch-deck/commit/8044dfd9753af826f6b4b717779fa98bb482eb87))
* **lease:** a lease whose holder is gone is busy in brd lease status and brd workspace while a process of another session works in its slot ([811190e](https://github.com/develar/branch-deck/commit/811190e43e3f8e0454cf8afe9deea8e094bebd71))
* **lease:** a session that runs brd workspace or a command that writes in its slot becomes the holder of a lease whose holder is gone ([40222ae](https://github.com/develar/branch-deck/commit/40222aec8669d85056a61ab1b6ec45d81c9692ec))
* **lease:** the gets that wait for a slot take the clones lock and a freed slot in the order they asked ([0f59e7d](https://github.com/develar/branch-deck/commit/0f59e7d0be3c1c10055231c6501b2b7adc5b580a))


### Bug Fixes

* **lease:** a get that adds a slot by a clone runs one `status` of the slot, and every `status` of a clean or a discard may write its index ([62bf2e0](https://github.com/develar/branch-deck/commit/62bf2e0ae51bd7dc005035105facc7429adb2b9f))

## [1.26.0](https://github.com/develar/branch-deck/compare/v1.25.0...v1.26.0) (2026-11-25)


### Features

* **brd-host:** `brd-host stats` gives what each exclusive command cost the host: the time its runs held and drained it, the runs that waited in those spans, and its outcomes ([39ecc79](https://github.com/develar/branch-deck/commit/39ecc793cb808b7b83ec27eba919cad463250813))
* **brd-host:** an exclusive run at the head of the queue drains the host for at most 5 min, not 15, so a drain that finds no quiet host gives the heavy runs behind it and the new runs that are not heavy their turn 10 min sooner ([c3f6759](https://github.com/develar/branch-deck/commit/c3f6759c1e17932e841aae1651c18db4a8c2cbc6))
* **brd-host:** serve keeps a series of the heavy turn by the minute, with why no run started and what a backfill behind the head would have started, and `brd-host stats` gives the idle cores while heavy runs waited by cause ([0b38aee](https://github.com/develar/branch-deck/commit/0b38aee31e756f33e447ca410938bc590fbef3ae))


### Bug Fixes

* **app:** a Safe Push pressed during the fetch of Update Project waits behind the update, and a branch the update rebuilt onto the new master with the same commits while the push sent no longer skips the start ("changed after the push") ([6a271eb](https://github.com/develar/branch-deck/commit/6a271ebeefcbc9ae4a63dcc2c361c8c20cac002f))
* **brd-host:** a holder past its grace counts at least the most of its live use of the last 5 min, so a holder of a measure whose window counts as its grace no longer counts its measure while its peak is above it ([eec1c68](https://github.com/develar/branch-deck/commit/eec1c6879050a9e4dc3ecca11f2d27be347c74ab))
* **e2e:** a drop that never reached the page is dragged again, every drop target answers its dragenter as its dragover, and a run keeps the evidence of its failed tests in tests/failed-runs ([632e843](https://github.com/develar/branch-deck/commit/632e843b15ce90b4c8c99f585d9f2d3f733f1515))
* **e2e:** an operation admitted behind a held sync, a lock or an update is read after the answer of its intent, and an update waits at the step a hold keeps it as long as the test lets it ([713036d](https://github.com/develar/branch-deck/commit/713036d5b3ec1873dbe750b1ae88daa1203a8aff))
* **patronus:** a Safe Push someone else started on a pushed branch of the user shows on the branch with who started it, brd robot reports it, and a push of the branch is refused while it runs ([#264](https://github.com/develar/branch-deck/issues/264)) ([99fcafa](https://github.com/develar/branch-deck/commit/99fcafa0d51a309f71093355b5775d37b2361926))


### Performance Improvements

* **e2e:** a test repository is a copy of its template synced once, so the first sync of the page finds every copy by its note and builds none (12 git processes where issue_links ran 41, stack_island 54); a test of what the very first sync does asks for the template as it is built (`presynced: false`) ([d51018e](https://github.com/develar/branch-deck/commit/d51018efa6a9b733682962c0ec2047f4f79848a4))

## [1.25.0](https://github.com/develar/branch-deck/compare/v1.24.0...v1.25.0) (2026-11-25)


### Features

* **app:** one need of the unit shows once: a branch of a stack whose root's row hosts its whole stack says a need of that unit as a quiet state, "Needs stills-codec with lane-run", whose press shows the root's row, not a second slot of the same need; the state a step waits in reads whole in the Status column up to 16rem ("Lands after stills-codec") ([dbcdcce](https://github.com/develar/branch-deck/commit/dbcdcce04c227a27e0044ff464b6a92f47d1547d))
* **app:** the row of the root of a stack that forks hosts its whole stack: its slot, S, the preview and the first start of its ⋯ are "Safe Push · 4" of the whole stack, its node and Status cell the whole stack's as the landing overview and the Plan say it of the unit, the root alone "Safe Push Root Only" of its ⋯; an island leaves the slot, the node and the cell of the root to its header, a straight chain and a stack that lands in pieces keep their rows, brd status says hosts_whole_stack ([a717c18](https://github.com/develar/branch-deck/commit/a717c1816bc1dd3c0f96bba6c25af7fd3445c412))
* **app:** the whole stack takes the needs of its branches outside it, as its unit in the landing plan, so the row of its root, the overview, the Plan and brd status say "Needs stills-codec" or "Lands after stills-codec" where they said a ready "Safe Push · 3" its start then refused; its start reads them fresh, its gate checks it while the needs of new tips are computed ([2ea588b](https://github.com/develar/branch-deck/commit/2ea588b541a8188c948114641c7b816571a1f830))
* **lease:** the keeper of brd-host prunes the build dirs of leases ahead of the minimum free space ([8156412](https://github.com/develar/branch-deck/commit/815641291525694c644e8113f657ed1c9e14ac98))
* **review-plan:** `brd review-plan` names the entries of the API that decide its verdict, so an agent reads why a change breaks without walking every entry ([ea52f66](https://github.com/develar/branch-deck/commit/ea52f662d931cc76b8402e57e8761e4d72d4cccf))
* **review-plan:** a concern is named by code, not by a word of the sentence a code span of prose quotes, and files of one name in several directories by that name, so jps-bridge has no concern "simple" or "outputs" and its 36 BUILD.bazel of a repeated edit are "BUILD.bazel", not "Root" ([d2c2a89](https://github.com/develar/branch-deck/commit/d2c2a8918d186b0358fb76223c9cb5be6f56c717))
* **review-plan:** the generated files of a generator's run fold in the plan of an agent, and a root of generated files alone is no module, so the plan of jps-bridge is 1.2 MB, not 11.7 MB ([8b75cd4](https://github.com/develar/branch-deck/commit/8b75cd455dcc6a0def41159b05e960c74266372e))
* **review:** the owner chips of a review stay a few rows, the others under N More with their search, so the tree of a change of hundreds of owners keeps its place ([73f274a](https://github.com/develar/branch-deck/commit/73f274a88631836299c64132f804c94c99ba9b6c))


### Bug Fixes

* **app:** the content of a popover trigger that opens on hover takes no pointer events, so the Landing overview closes as the pointer leaves its button also after the button changed under the still pointer ([d4b130d](https://github.com/develar/branch-deck/commit/d4b130d2ab949b9b88b0d6c978d9e4deede99bc0))
* **e2e:** a list the page shows is polled, never read once (lint:arch e2e-list-read-once), the hover of the rail of a review waits for its reading line, the owner chips for the answer of the owners, and the derive budgets count instructions on macOS, so a loaded machine fails none of them ([d1bd2e9](https://github.com/develar/branch-deck/commit/d1bd2e9b92ef2761cb4f361a0f7336823e434051))
* **e2e:** a page is handed to a test once its text font loaded, and the disk usage test waits for the walk of the slots as long as the test lets it ([0cab604](https://github.com/develar/branch-deck/commit/0cab604c88250024ab9ee92422f2a878c5aa0423))
* **e2e:** the copy of the cells of a file waits for its cells, the owner chip tests for the plan of the head before a key, and the warm start of a landed root for what landed before its frame ([83b1550](https://github.com/develar/branch-deck/commit/83b155046ba41306e9c7e55bb4dd65cb85b65366))
* **news:** a news that comes while a window reads its view anew is told once: the session numbers its news under a line that a session opened anew in place numbers on, and the mirror of the IDE and the main window tell each news past the last one they told of that line, from a patch or from a view read anew, in any epoch ([cecfc6e](https://github.com/develar/branch-deck/commit/cecfc6ead43888145946409e930a0a72115aaba2))


### Performance Improvements

* **review-plan:** the modules of a review read each file once, so a plan of a generator's run over thousands of modules walks no file per module ([2595fe0](https://github.com/develar/branch-deck/commit/2595fe00be4ee92839e53a64f846eddd979ec35a))

## [1.24.0](https://github.com/develar/branch-deck/compare/v1.23.0...v1.24.0) (2026-11-25)


### Features

* **app:** a binary of the app replaced while its window is open is one toast of the main window, "A newer Branch Deck is installed", whose Restart to Update restarts the app off the main thread with its windows as they are ([c06bf11](https://github.com/develar/branch-deck/commit/c06bf11b151b51bd80dd920e9dee0a72243cfac7))
* **app:** Landing is Plan | Statistics: the plan drawn as waves of units, its edges as curves with their evidence, each Land Together a frame around the pair with its price and buttons; "Lands after X" opens its edge, Show Plan in the overview, and the popover says the price of Land Together ([c2c3c31](https://github.com/develar/branch-deck/commit/c2c3c3180f4320a6a59ed5fb1da9c013eec5bd81))
* **app:** Safe Push and Request Review… starts a review after landing from the app with the reviewers picked in its popover, Request Review… and Close Review… act on an open one from the row, and a reviewer tells it by its badge ([97fc384](https://github.com/develar/branch-deck/commit/97fc38479ec878c753dbcbe5276af001a3dff341))
* **backend:** the pages of the app reach app-api through the in-process connection of the one host, so the desktop windows and the IDE share one host, one session per repository and one set of events, and a news is told once ([112a6cd](https://github.com/develar/branch-deck/commit/112a6cd39a844436556b7848f9404e8c8d13b51e))
* **bd:** `brd plan` prints the landing plan the app derives, read only: units, edges with their actions and commands, waves, parked, and Land Together with its price and `brd restack` command ([5e50f37](https://github.com/develar/branch-deck/commit/5e50f3737e9b76698ff1687cb851def0dff9ae83))
* **bd:** a branch lands first and is reviewed after (show of ship/show/ask): `brd safe-push --request-review` opens the draft of a shown review into the fork point before the robot starts, it opens with its reviewers once the robot merged, and closes with its branches once every reviewer it asked approved ([056b472](https://github.com/develar/branch-deck/commit/056b4725007f645d25aeea83f6c9cbedbc5451a5))
* **bd:** a fix of a shown review lands by its own Safe Push and goes onto the head of the same review, its reviewers asked again; the review waits while the fix lands, a draft whose robot left the listing opens by content, and a failed open, extend or close is told again ([16ddd0e](https://github.com/develar/branch-deck/commit/16ddd0e73526d1553c57879e0d088d1647799f71))
* **bd:** the command palette and Settings → General switch Unattended Mode, its mark in the title bar turns it off and tells how many requests the night denied, listed in Denied Requests ([bdc23ad](https://github.com/develar/branch-deck/commit/bdc23adc9f5cd191941d8ee4cd5176475a106e26))
* **bd:** the hook of Unattended Mode is in the settings of Claude Code only while the mode is on: the switch adds it before on and stays off when it cannot, removes it after off, and brd install writes no hook ([4b74205](https://github.com/develar/branch-deck/commit/4b74205d8006fc486fdda3d52f69cb26ad602d0c))
* **bd:** the landing needs find the footprint of every branch with them, the required checks of Patronus its paths start and the code owners of its paths, from one cat-file of the baseline remembered by its commit and the paths ([0f7c63c](https://github.com/develar/branch-deck/commit/0f7c63c761ec3ae1f8b5db707104e14d1c2dc6bd))
* **bd:** the landing plan is a fact of the session, its units, waves and Land Together with its price in Rust, the actions of every edge from one builder, the popover's detail short ([ff8f469](https://github.com/develar/branch-deck/commit/ff8f4695f3d9b7eaca2dd0d752175fae43fa4072))
* **bd:** the menu bar holds Unattended Mode after Settings…, checked while the mode is on, which switches it with the toasts of the palette ([f6f2740](https://github.com/develar/branch-deck/commit/f6f27408c44bd43b47ce13ac3bdb4e5aca197c05))
* **bd:** the needs of a start are edges of a landing plan, one per branch it needs, lifted to the root of a stack; a start whose every need is landing waits as "Lands after acp-load-replay", its popover starts anyway only from ⋯, and the toast of that merge offers its start ([d327640](https://github.com/develar/branch-deck/commit/d3276403c3eff45b565e2477a7265c055501a255))
* **bd:** Unattended Mode, whose PermissionRequest hook of Claude Code denies every permission prompt with a way on while the user is away, and `brd unattended on|off|status` ([0b46d3e](https://github.com/develar/branch-deck/commit/0b46d3e2bf8ca979405f94bfcf6e103337796ae6))
* **brd-host:** `brd-host run --measure-as <class>` gives a heavy run the measures of a class, not of its command, so a script whose text changes every run is measured once and then shares the cores of the host instead of waiting for an empty host each time ([cc35c53](https://github.com/develar/branch-deck/commit/cc35c538105c1f15ee5e043c6cca46dc535bdba1))
* **brd-host:** `queue.json` of a heavy run names whether it was short and how often short runs passed it, by the marks of the queue, and `brd-host stats` counts the short runs and the passes of its heavy queue ([66c4d4c](https://github.com/develar/branch-deck/commit/66c4d4c4fc585d3f05b56a78492c6fdccdd0a334))
* **brd-host:** a heavy run is expected at the level of its heavy phases, not its mean, and every holder counts its live use of the last 5 min after its first 10 min, so gates that build on 17 cores for minutes and run on one for hours no longer start five at once, nor hold their cores through their tails ([fd8a383](https://github.com/develar/branch-deck/commit/fd8a3830b31da586b0677de3b29ee66b0b45ea0c))
* **brd-host:** a heavy run without a measure holds the whole host only for its first 10 min, then the most of its live use of the last 5 min, so the first run of a class whose tail runs on one core for hours no longer keeps every heavy run behind it to its heavy_timeout ([edc7bfe](https://github.com/develar/branch-deck/commit/edc7bfec698bee28a94a42b1c9a9d1606fb34456))
* **brd-host:** a host whose slot limit for a repository is 0 refuses its runs at once with `no_slots`, naming `branchdeck.hostSlots` or the shrink limit and the command that raises it, and a set chooses no such member, so a run no longer takes the heavy turn and waits for a slot that never comes ([2011504](https://github.com/develar/branch-deck/commit/2011504d22f54e4706941c42bcdb29256d501061))
* **brd-host:** a run starved by the rest of the host adds no measure of its command, and its log says why ([199ca53](https://github.com/develar/branch-deck/commit/199ca53acaf3085ed498bfa61f085ac8b42f1c65))
* **brd-host:** the agent keeps a line of each ended run for 90 days, with the bytes of its packs, its output and its fetches and the place and the wait of a heavy run in the queue, and `brd-host stats` prints its summary, summed on the host ([f4da87f](https://github.com/develar/branch-deck/commit/f4da87f96bb0941f2f38b7ea356a6ce77aae09c7))
* **host:** a run to a set of hosts goes to the member where its estimate ends first, and a member of idle_only admits a run at once or answers busy, so a laptop takes a heavy run only when it has room and two clients never meet on it ([3c13eae](https://github.com/develar/branch-deck/commit/3c13eae50236b1ecaca15e47f2b4c4f34795d3e2))
* **host:** a short heavy run joins the queue ahead of the long ones: a run of a measure below the whole host, not exclusive, whose last passed runs took at most 2 min, goes before the runs that it may pass, each at most 4 times, and counts their earliest join for the load bound, so a lint of a minute waits for the holders and not for an hour of runs of the whole host ([625649b](https://github.com/develar/branch-deck/commit/625649b603649ed872fb276e2a19ba573188eebf))
* **ide:** a stop of the app without a window by macOS is recorded, and for a day the bridge serves its IDE itself instead of starting an app the system would stop again, telling the user once to allow Branch Deck in the background ([27ac421](https://github.com/develar/branch-deck/commit/27ac421ef41119e7561a85ab3bdb1bced0a2a049))
* **ide:** the IDE's process is the bridge `branch-deck ide`, a client of the one backend of the desktop app, which it starts without a window, with a backend of its own where the app cannot run and the way back to the app's ([a02fe71](https://github.com/develar/branch-deck/commit/a02fe71ed0ed4e9492fbbf9e0299b72b2b1f7fb2))
* **landed:** the session hides the Landed island a focused window saw, by the rule landed_island; the page only tells what it shows ([33dc4d2](https://github.com/develar/branch-deck/commit/33dc4d2f8cde4ab7f82119bdfea80b6dfd4ba3a1))
* **reviews:** the words of the field search GitHub for the closed pull requests the user reviewed or opened, shown last and read only, and a merged link opens with its commits ([6376b94](https://github.com/develar/branch-deck/commit/6376b947ed1b6911bf648673fabc3fc090e4f34c))
* **session:** the check of a focus that found nothing changed is a part of the view of the session, so every window of it and the IDE say "Checked just now", until a run ends ([5cc3d14](https://github.com/develar/branch-deck/commit/5cc3d141deb7981eafbc97e2bf05436c6057342f))


### Bug Fixes

* **app:** the detail of a refused start in the Safe Push popover is short: the commits by their hashes and the file by its name and line, each whole in its hover, and no sentence that repeats its fix button ([9c15e33](https://github.com/develar/branch-deck/commit/9c15e33728dfdb2bf2c15595d8be7d567daa7f09))
* **app:** the Plan of Landing keeps its cards 10 to 18rem wide at the top of their rows, scrolls across with a fade at the narrowest islands, meets the cards at their headers and fades what the hovered edge leaves; a Land Together of a stack that forks says the whole stack in its price and its toast offers Safe Push Whole Stack, and a press in the Plan keeps the Plan ([fc931bc](https://github.com/develar/branch-deck/commit/fc931bc18eb2a3b5bdb62dcca64163e81170d20b))
* **app:** the review after landing says what happens next: the popover of Safe Push and Request Review… without the whole stack, "Close Review [#12](https://github.com/develar/branch-deck/issues/12)?" with what closing leaves unreviewed, the marks and the badge in plain words, also on "Returned to you" ([8e7b63b](https://github.com/develar/branch-deck/commit/8e7b63b8960c4dbb2cbd9fc268cb6d5a92af3198))
* **bd:** a switch of Unattended Mode keeps the mode, its hook and the windows in step: a failed save puts the mode back, switches of two processes take turns under unattended.lock, brd install --uninstall turns the mode off, an older Claude Code is refused, the settings of Claude Code come back in their layout, and the menu item follows the mode without a main window ([eb7ea78](https://github.com/develar/branch-deck/commit/eb7ea78aedf98d8e641698050c2cd5d6d46b7508))
* **bd:** the hook of Unattended Mode runs brd with no shell and never blocks when it fails, the install keeps a write of Claude Code and a symlinked settings file, installs the rest past a file the hook cannot go into, and the app's switch answers once the setting is saved ([d1a4a6d](https://github.com/develar/branch-deck/commit/d1a4a6db2338ff246f2adbb591f696146830fa0b))
* **bd:** the popover's short detail is the one of master (6844097c) with the buttons of the edge, the unstack of a declared need said only where no button runs it, and the e2e of the edge actions run in WebKit too ([5f63f67](https://github.com/develar/branch-deck/commit/5f63f67fe5aaa536f624f0ac79253922e60f8fe6))
* **ci:** bd-cli's sync tests import bd_in on every platform, so the tests of bd-cli build on Windows again ([66a10b2](https://github.com/develar/branch-deck/commit/66a10b29188aefc4c913987c80efc9317c7b7c2a))
* **ci:** the tests of bd-update and bd-lease build on Windows again: `bd_in` of the pick tests for every platform, `shell_word` of the lease tests for Unix only ([b4b0a4c](https://github.com/develar/branch-deck/commit/b4b0a4cf9b9c319cdf5de7e159bb18b7a40ceda8))
* **ci:** the tests of the notes of a lease compare the paths as the code names them on Windows, not the `\\?\` of `canonicalize` ([c8e5c4a](https://github.com/develar/branch-deck/commit/c8e5c4afc6811f93dfe904aa389254445285344b))
* **e2e:** the Add Repository footer of an empty selector is pressed once the popup gave it the focus, not after a Tab decided by a look taken before ([1e6978b](https://github.com/develar/branch-deck/commit/1e6978b7692ffbefc504133ffce39c8f599ecab5))
* **e2e:** the merge of a running robot waits for the header to count it landing before its focus, so a focus before the session applied the list of the robots no longer leaves it running ([0197073](https://github.com/develar/branch-deck/commit/01970737ae47340d7a09e60d5bc4487cfab31fb4))
* **github:** an ordinary pull request is created without the draft field, as before the shown reviews ([ad515db](https://github.com/develar/branch-deck/commit/ad515dbcfb924d50e7352ede1de0fce6e5d00c2a))
* **host:** in a lease the log and the patch of a run go to notes.local/brd-host, in the pool directory, so a lead reads them without a prompt for .git ([c245846](https://github.com/develar/branch-deck/commit/c24584669968f4c07e579bdd2a1dec6337963dda))
* **ide:** a patch of the pull requests without shown reviews reaches the mirror of the IDE, so a Safe Push that fails while the tool window is hidden is always its notification ([06fa0f7](https://github.com/develar/branch-deck/commit/06fa0f74a23fd3db43b8e279585611d68cac9050))
* **ide:** the app, its bridge and brd take the data directory of the identifier compiled into the binary, so a build of another identifier keys one socket and its bridge never falls back onto the data of the installed app ([f6f1c6a](https://github.com/develar/branch-deck/commit/f6f1c6a8c546b17161cce6d92ef90ba61a4d96eb))
* **lease:** a slot gives a root of notes only in a pool directory of Branch Deck, and the expiry deletes only the notes of its own repository, so no user file beside an adopted worktree nor a held lease of another repository is lost ([df7b8eb](https://github.com/develar/branch-deck/commit/df7b8eb444d14292c79f7538d299e7c70ff35eec))
* **lease:** the notes of a lease live in the pool directory, beside the slots, so a lead reads them without a prompt for .git ([f03a7ae](https://github.com/develar/branch-deck/commit/f03a7aed6d87a509126c8910508a321f5b94a657))
* **operations:** the run of a start is a boxed dyn future, so the Send checks stay under the recursion limit of the trait solver ([eb840d3](https://github.com/develar/branch-deck/commit/eb840d30480c1a9cb8ceb7505506c0fcbb3af72c))
* **test:** the corpus fixture settles a session when the session says it rests, not after 500 ms without a patch ([be215b2](https://github.com/develar/branch-deck/commit/be215b203b00c4c8fb94dd3da21123cb374fbefd))
* **test:** the process test of brd mcp waits for the answer and the exit with no clock, as a start of a process under load took 6.6 s of its 10 s limit ([54deb37](https://github.com/develar/branch-deck/commit/54deb37a799849e57ea9af6e70f8f6003c55c71d))
* **test:** the settings writer's test of the system events saves a probe until its watch tells it, as FSEvents drops the changes of a stream's first moments ([5cb3de3](https://github.com/develar/branch-deck/commit/5cb3de317582e5adfc0659b44e77c590bfb173a8))
* **test:** the subscription test of a page finds the patch of its sync among those that came, since a patch of a read of a fact may come after it ([46a107e](https://github.com/develar/branch-deck/commit/46a107ef53ab8d2b6969e6b936c398603fe1b306))
* **test:** the test of the system events of dir_watch tells a watcher that did not start from an event that came late ([6b2bcee](https://github.com/develar/branch-deck/commit/6b2bcee6de64e89a6aa3ee83f462b36d37528947))
* **update:** in a lease the copies of a resolve session go to resolve/ of the notes of the lease, in the pool directory, so an agent edits them without a prompt for .git ([476e519](https://github.com/develar/branch-deck/commit/476e5194fc1ce07a83efbe16974a326e5ed2649e))
* **watch:** a watcher starts and stops on a thread of its own, so a window that follows a prefix never waits for fseventsd under the lock of the registry watches ([693bb06](https://github.com/develar/branch-deck/commit/693bb066eaed39f1aeb009f3e7aa05897cce0348))

## [1.23.0](https://github.com/develar/branch-deck/compare/v1.22.1...v1.23.0) (2026-11-24)


### Features

* **app-api:** a window is its connection and its label, a command takes the desktop of its window's connection, the events of the app go to every connection, and the requests for branch names and the search of a conflict fix are one per window ([63fe1a1](https://github.com/develar/branch-deck/commit/63fe1a1e027aa785c40a8e0091cf7bd62272b92d))
* **app:** the app starts without a window (--background) and outlives its last window and Quit while an IDE is connected, exits 30 s after the last connection, and shows its main window again by Reopen and showMain ([b8d745e](https://github.com/develar/branch-deck/commit/b8d745e56f1ebb205b6426eaea69611bca775d8e))
* **backend:** backend-host, the one backend of a user: an AHP-shaped host of app-api with the repository channels, the root commands and their fence, the Desktop of a client, the in-process transport and the local socket ([4c9cdbf](https://github.com/develar/branch-deck/commit/4c9cdbfe8782d0a9b4f34aef9e0348649e739e91))
* **patronus:** the session estimates how long each running robot takes, over the history of the repository's finished robots in its object cache, so every window says the same time ([2c9a8cb](https://github.com/develar/branch-deck/commit/2c9a8cb7759221f1ae4dcaa6ce56fe975e8a4a07))


### Bug Fixes

* **app:** the update check of the app without a window asks the desktop of the app's own connection, as `AppContext::desktop` is by connection since 420056ad5 ([f6165f7](https://github.com/develar/branch-deck/commit/f6165f76abfdf86a4ae055f204625a0fb15c5f25))
* **bd:** a command that an answer's message names for the repository is `brd -C <repo> …` as its step, so the text of `approvals_missing` and its `next_steps` name the same `--create-pull-request` ([e8b24d2](https://github.com/develar/branch-deck/commit/e8b24d25eba7d731872996b9d93f16b137f16270))
* **host:** the tests of brd-host compare a line that says a measured time by its shape, so a loaded host no longer fails the total of brd-host wait ([5c62dc1](https://github.com/develar/branch-deck/commit/5c62dc15344b0daaa11cff2bcd898cd774c817c7))
* **lease:** a lease pick whose update resolved the conflict by words lands nothing and names the merged files, so a merge of words that no build saw never reaches master ([dc8415a](https://github.com/develar/branch-deck/commit/dc8415a1472ebdfcbdb002d79cee0e7337f1cfd2))
* **move:** the entries a move by the small index puts back keep the stat data of their files where a local edit of a .gitattributes says other than the attributes the merge wrote them by, as on the whole index ([2d5bf25](https://github.com/develar/branch-deck/commit/2d5bf25cbce5e086c7970e195608ffd6eb36d913))
* **pick:** a check under the repository lock whose moves meet the index lock of another process waits for it outside the lock and checks under it again, so a pick whose witness missed after a wait no longer waits for git's lock under branch-deck.lock ([687c9b4](https://github.com/develar/branch-deck/commit/687c9b4dcea834c6e4ba466e5e5f88495904c1b2))
* **update:** `next` of `brd update --continue` in a lease is `brd -C <lease> lease pick` with one `-C`, and every command brd names for a worktree gets its `-C` from `in_worktree` only, its brd `brd -C <repo>` also when the binary is unknown ([123bc20](https://github.com/develar/branch-deck/commit/123bc20ccae8b1eb324881edfd6550bfefec862b))


### Performance Improvements

* **move:** in an index file of 16 MB or more the files of a move follow, and its exact dry run runs, by an index of the paths it changes, cut out of the user's index and put back under the index lock the move holds ([bde56be](https://github.com/develar/branch-deck/commit/bde56be5e9409f2998d1c1b55b67859cde304de2))

## [1.22.1](https://github.com/develar/branch-deck/compare/v1.22.0...v1.22.1) (2026-11-23)


### Bug Fixes

* **symbols:** a Rust call is judged by the count of its arguments, and a method call on a value needs the commit whose new arity only it fits ([32ddf75](https://github.com/develar/branch-deck/commit/32ddf75767955826f17d8581d159e63ef170ef06))

## [1.22.0](https://github.com/develar/branch-deck/compare/v1.21.0...v1.22.0) (2026-11-23)


### Features

* **host:** brd-host run --max waits for its run as wait does and leaves it going past its time ([24398d1](https://github.com/develar/branch-deck/commit/24398d1db8728d6c15f15ab65f400d78be32bbbd))
* **host:** brd-host wait waits for a run in calls of at most --max, says each change of its state, and finishes it as run does ([d17e034](https://github.com/develar/branch-deck/commit/d17e034c86940090d1b2f21ac8aaea247737b755))
* **ide:** the tool window of the IDE is the main window in one frame, with its switcher and its Activity panel, and a root and the home directory read as in the desktop app ([0a02f4a](https://github.com/develar/branch-deck/commit/0a02f4a532981ae8f248260b849674629b385c8e))
* **lease:** a green check record carries over a clean update onto the home branch ([ebaf726](https://github.com/develar/branch-deck/commit/ebaf726af9c02a2eea2ab80b49901850a948c627))
* **lease:** brd lease pick --return lands the commits without the follow and returns the lease in the same call, the pick being the proof of its commits ([fd8ba3e](https://github.com/develar/branch-deck/commit/fd8ba3e169c556ef8af76a85892eac82bec39e79))
* **lease:** brd lease return --holder returns the one lease of a holder, lease list is the status, a slot busy only with own commands names the --stop-own return, and a conflict of lease pick says no commit body and no unchecked reason ([d807d93](https://github.com/develar/branch-deck/commit/d807d93b2c6e7a8c8c3c686e86dfbb92567e2b49))
* **pick:** a pick waits for the repository lock while its holder lives, naming it every 10 s, up to --lock-wait (540 s), and checks under the lock at once after a wait whose witness missed ([8a62a7d](https://github.com/develar/branch-deck/commit/8a62a7df2e5afe2f3051d908a387b5f9be0aa98b))
* **pick:** each step of a pick names when it started, on stderr and in the steps of its answer, so a pick of minutes shows whether the checks, the lock or the moves took them ([2771e93](https://github.com/develar/branch-deck/commit/2771e935a2004996dd265a5b9caedb1ef8370f3c))


### Bug Fixes

* **ci:** the Windows build and tests again: imports of tests for every platform, the guard of an admitted run boxed, no const stop of the trees, and the tests of the racy margin and of the warning of a stuck deletion independent of the speed of the machine and of its paths ([483e80c](https://github.com/develar/branch-deck/commit/483e80ce2f63518981d596d4a86065f290d027a2))
* **e2e:** the Safe Push of a copy with a generated file merged by words waits for the answer of its start and reads the start once, never polls the log of Patronus (e2e-remote-poll of lint:arch) ([daa27ad](https://github.com/develar/branch-deck/commit/daa27adcb75823e2c7e54d235cf1bac0520e6a9c))
* **git-ops:** commit_count lives in revs, so carried_check builds on Windows, where host_client is not compiled ([c6b9a95](https://github.com/develar/branch-deck/commit/c6b9a959466f4368b0fb91536d1de080723eb27e))
* **lease:** the process budget of brd lease pick --return passes the directories of the lease, as the pick reads them once now ([904546d](https://github.com/develar/branch-deck/commit/904546d492eb2523f4f95c54b4b007853a65abe5))
* **operations:** a start pressed during Update Project waits for the sync of the update instead of a refusal of a plan that changed ([8b4c9a8](https://github.com/develar/branch-deck/commit/8b4c9a8bbd2e9e4729f03394721413ef8635753d))
* **pick:** a pick tells its move again under the lock, before the compare-and-swap of the locked apply, which the merge with the check by paths left without it ([2d8bdff](https://github.com/develar/branch-deck/commit/2d8bdff0dc79c21c5aec4d7188fa7d1c00862b27))


### Performance Improvements

* **pick:** a pick reads the directories of both worktrees once (a lease's not at all), its witness by one for-each-ref per worktree, the upstream and HEAD's branch with its baseline, and keeps the base of the range between its checks ([e7f0175](https://github.com/develar/branch-deck/commit/e7f0175cdddcda4f7b5b3e23f4ee5627beb2f174))
* **pick:** the check before the lock goes by the paths each move changes, never a dry run of the whole index, and a refusal of the files after the move blocks the pick with its paths ([1ad004d](https://github.com/develar/branch-deck/commit/1ad004d59e49319a2c2c989a96024efb4c0aca3e))

## [1.21.0](https://github.com/develar/branch-deck/compare/v1.20.0...v1.21.0) (2026-11-23)


### Features

* **air:** the field styles of the app file selects the theme tokens of the IDE, and merged stays violet ([8724121](https://github.com/develar/branch-deck/commit/8724121ff425579580326f00a14c5d79cd192ebe))
* **ide:** the row of the Settings window is in the title bar of the IDE, and the IDE moves the window ([1544cc0](https://github.com/develar/branch-deck/commit/1544cc092ddf3599b3ae0f3f79c792c94f57321a))


### Bug Fixes

* **lease:** a slot whose add never finished is removed by the next get that adds a slot, and the state keeps 100 local changes of a slot ([2513753](https://github.com/develar/branch-deck/commit/251375343316e65c6e9c4633eca8ca1655e3fc8a)), closes [#256](https://github.com/develar/branch-deck/issues/256)
* **lease:** the review of the removal of unfinished slots: the step names only the slots it removes, the rollback says the slot goes back unfinished, and tests of the idle cut and of the first record of an adopt ([a8565e3](https://github.com/develar/branch-deck/commit/a8565e383b86cb1f9f32942193cb434bea158cd5))
* **symbols:** a bare use of a name that a plain Kotlin or Java import of another commit binds is an edge ([e60a1b9](https://github.com/develar/branch-deck/commit/e60a1b90f70e96ec2997ea554383793f9daaff32))
* **symbols:** a name on a receiver of an unknown type is no use of a declaration of its file ([a0f356f](https://github.com/develar/branch-deck/commit/a0f356fc81bd9a7f3104a751fc620d448aabbd28))

## [1.20.0](https://github.com/develar/branch-deck/compare/v1.19.0...v1.20.0) (2026-11-22)


### Features

* **brd-host:** `brd-host setup --local` makes this machine its own host, whose agent listens on the loopback address only ([b868024](https://github.com/develar/branch-deck/commit/b8680240e00c295b7ca47b721243ebd439013321))
* **install:** the review recipe of the skill reads a move between files once, by the moved_to and moved_from of its units ([88ac3b8](https://github.com/develar/branch-deck/commit/88ac3b868272dbe20389a650aa84aeca35afbeb4))
* **install:** the skill teaches the review of a commit, a branch or a range by `brd review-plan` ([936f333](https://github.com/develar/branch-deck/commit/936f333a97791db0180c60ab1a1addf86c95e3e2))
* **review:** a declaration moved whole to another file is read once, at its new place, its old place one row that leads there ([336271d](https://github.com/develar/branch-deck/commit/336271d308f77e2af8e1dadd301db96e5d8000a2))
* **review:** a declaration moved whole to another file says where it went and where it came from, still two units ([deda357](https://github.com/develar/branch-deck/commit/deda3575844760a23e1baa864e572f07441d5e25))
* **review:** the heading of a file that moves came into names each file they came from once, a long list cut and whole in its hover ([d920007](https://github.com/develar/branch-deck/commit/d920007b27336cf48bda71a6241a8a65a1d2e130))
* **sync:** a copy that merges a generated file by words says so: the row says regenerate, and the push and every start ask first ([a2b5979](https://github.com/develar/branch-deck/commit/a2b5979eccd1e2bcbf112c8ab6089e4f0b07d4d5)), closes [#232](https://github.com/develar/branch-deck/issues/232)


### Bug Fixes

* **bd:** a commit that only makes an item visible is what a later use from another module needs ([#251](https://github.com/develar/branch-deck/issues/251)) ([a801bfd](https://github.com/develar/branch-deck/commit/a801bfd8befa7f0ad5f3a5d970990e8584e9b479))
* **brd-host:** a heavy run gets the turn of a busy free host after 15 min, the measures of a command ignore its fetched directories, and a held lock of the turn costs a look, not the run ([e6a394f](https://github.com/develar/branch-deck/commit/e6a394f21f9bfd6188e356bfeb531ea1c3c8ef9b))
* **brd-host:** a heavy run that fits starts past an exclusive run at the head of the queue once its drain has ended without a quiet host ([dd28dc1](https://github.com/develar/branch-deck/commit/dd28dc112a9c3b9187fcb9b36e8513ae84e98d4c))
* **lease:** a new slot by a clone keeps its cloned files, as the index takes their stat data without a hash ([ecdd477](https://github.com/develar/branch-deck/commit/ecdd47738cf32346c8ceb25a3e73722715944d84))
* **lease:** brd lease disk reads one history for every slot and walks in a budget of 90 s, so a report of the 16 slots of idea-1 takes two minutes, not 19.5 ([39ca64a](https://github.com/develar/branch-deck/commit/39ca64ad0d55024cc1c9cd4d979eb4b23e863b02))
* **lease:** the cargo rule keeps an incremental dir only for the current unit that wrote it, and the newest dir of each crate ([9c491de](https://github.com/develar/branch-deck/commit/9c491ded30b75de927298a2f90b88bb1ffa41df0))
* **review:** rows side by side of one place are one row, and the jump to the place a move left lands on its row and its section ([28da09a](https://github.com/develar/branch-deck/commit/28da09aba854e7594e114d5bbe2d4f6f8dcd0e6b))

## [1.19.0](https://github.com/develar/branch-deck/compare/v1.18.0...v1.19.0) (2026-11-21)


### Features

* **ide:** Branches, Reviews and Landing are tabs of the tool window of the IDE, and a switch to the view of another tab shows that tab ([63e27ee](https://github.com/develar/branch-deck/commit/63e27eede637b148fc71f8463e94f219a42cae91))
* **ide:** the progress in the tab of the main view names what runs, "Branches Safe Push 37%", and a robot without an estimate shows its text without a percent ([e7bd62a](https://github.com/develar/branch-deck/commit/e7bd62acd43d938eb92cff3a21cb83d81ea7ecf1))
* **update:** an update whose clean replay loses a binding is a conflict, and `brd update` fixes it in a lost-bindings round ([37de4a0](https://github.com/develar/branch-deck/commit/37de4a01515457b2d38f56bd5cd7fd83160cc0f2))
* **update:** Update Anyway keeps the lost bindings of the dialog, and the check of every sync reads them too ([e77537c](https://github.com/develar/branch-deck/commit/e77537ca192037fbf5566bd382fff047f7e184e6))


### Bug Fixes

* **brd-host:** the readers of the CPU of the host and of a process pass clippy on Windows, where they are const fns that tell nothing ([4c07e69](https://github.com/develar/branch-deck/commit/4c07e69b3e4e2039bb72b0ac8ccc00c5ed0aa77b))
* **e2e:** a wait for a frame waits for a rendering update, the first report of a ResizeObserver made for it, never for a requestAnimationFrame, which the test clock runs as a timer ([#235](https://github.com/develar/branch-deck/issues/235)) ([91ab850](https://github.com/develar/branch-deck/commit/91ab850e09ca6964b7c852b5e4f75693b8cb13c6))
* **ide:** the page in the IDE says it is initialized once it listens, and a branch that Activity reveals shows the tab of the branches ([e05a5bb](https://github.com/develar/branch-deck/commit/e05a5bbafd07745c868745a41dcde79d8f1fbdb9))
* **ide:** the tool window of the IDE names its main tab Branches (`tabTitle`), so no empty tab stands beside Activity ([c3c89f0](https://github.com/develar/branch-deck/commit/c3c89f0da9bf93a3d7af209ff3c181b467305e2b))
* **install:** the skill gives the commit body the form of the repository, and the labels only where the repository has none ([81631af](https://github.com/develar/branch-deck/commit/81631afdfe7b7dd8d12e74165f1381114dafda8d))
* **lease:** a background command of the session that holds a lease is `kind: holder` of `slot_busy`, and `brd lease return --stop-own` ends its tree and returns the slot, never a process of another session ([#238](https://github.com/develar/branch-deck/issues/238)) ([760b476](https://github.com/develar/branch-deck/commit/760b476f93130d7141d7c2b11c9edba340e8faf7))
* **policy:** a rewrite says whether it reads the original commits or the build, so a branch whose sync conflicts restacks and regroups, and a fix of several conflicts names each step once ([8ba9344](https://github.com/develar/branch-deck/commit/8ba9344f5896114c9fd05af41dd745054947f0f9))
* **policy:** Create Pull Request and Request Review wait in the menus for the push they make first, by the blocker the engine refuses them by ([a7e2fa0](https://github.com/develar/branch-deck/commit/a7e2fa09b4cd7796a2ab7625c9c4ca6385af334a))

## [1.18.0](https://github.com/develar/branch-deck/compare/v1.17.0...v1.18.0) (2026-11-20)


### Features

* **brd-host:** brd-host run --exclusive makes a measurement that needs a quiet host: a heavy run admitted only without a holder on a quiet host, and while it holds no heavy run is admitted and each new run that is not heavy waits for its end before its lend, in the step exclusive, with a line that names the measurement, so an A/B pair reads the host alone ([8e99220](https://github.com/develar/branch-deck/commit/8e99220450d3b6879ac3558e18c0b003afd3d65b))
* **brd-host:** the measure of the cores outside the command is the step measure of a run, so a volume that hangs the look at the Bazel servers of the slot shows in the phases instead of a gap before total, and each line of the log of the agent starts with the local time of the host to the millisecond, in one write ([6bc10f3](https://github.com/develar/branch-deck/commit/6bc10f3ae6be139aa66a0370179362f6ce97498f))
* **brd-host:** upgrade and setup of a macOS agent warn of each slot below /Volumes/, as the ad-hoc signed agent is a new code identity after each upgrade and loses its Full Disk Access, so its runs there hang in their checkout, and name the two ways out: the pools on the home volume, or the access given again ([dcb5488](https://github.com/develar/branch-deck/commit/dcb5488549943186128384172a29fedbc6d509c9))
* **brd-host:** while an exclusive run waits at the head of the queue with no heavy holder, the new runs that are not heavy wait for it too, for at most 15 min from the start of the drain, with a line that names the measurement and the most they wait, so a host of steady light runs drains for a measurement at all ([829d663](https://github.com/develar/branch-deck/commit/829d663b596594e2dd5ee90ad4a357953f73fd36))
* **conflict:** a Safe Push that lands what a fix brings is the wait, never a disabled fix ([64cc9df](https://github.com/develar/branch-deck/commit/64cc9df6faf070f75619c2a6153e875c319d5ba2))
* **landing-gate:** a commit whose branch keeps a use of the import or the private declaration it removes refuses the start as `lost_binding` ([eb0fcb2](https://github.com/develar/branch-deck/commit/eb0fcb2997cf7dc6aa298484475022eb709f3682))


### Bug Fixes

* **brd-host:** an exclusive run waits until no run that is not heavy is in its command, of any repository, and every sample of the host of the last 30 s is quiet, so a bursty run in a lull of one sample no longer lets it in beside the measurement, and its wait names each run it waits for and the most busy cores of the window ([7cf9e66](https://github.com/develar/branch-deck/commit/7cf9e66519d0c80a4f12c5afc64887dd451c2a48))
* **brd-host:** brd-host runs ends each run whose supervisor is gone before it lists them, so a killed run never reads as running until the hourly cleanup, and its refusal says that whether the command ran to its end is unknown and to run it again ([157f4a1](https://github.com/develar/branch-deck/commit/157f4a17d8cd25a6973fae097e7d46def3e51fb6))
* **brd-host:** the cores of a run count every descendant of its group and of the Bazel servers of its slot with the CPU of their reaped children, so a rustc or a test between two samples and an exec of the last command no longer hide the work (a cold build measured 0.8 of its 2.0 cores), and the heavy turn admits by the busy cores of the whole host, which serve samples every 2 s, so a load that no run counts holds a heavy run back and a run of the whole host waits for a quiet host ([68fd3f3](https://github.com/develar/branch-deck/commit/68fd3f355bc97ff529da3922afc041c696dff04d))
* **brd-host:** the exclusive run that holds the turn is also in exclusive.json, which a supervisor of an older build never rewrites, so the runs that are not heavy of every repository wait for the measurement after an upgrade too, a look of the run puts its mark back on the table, and the line of a taken turn names the busy cores of the host that its admission read ([5ea0cf3](https://github.com/develar/branch-deck/commit/5ea0cf3431a610ae482548e846bfe9d6b8fbb276))
* **brd-host:** the tables of the heavy turn and of the measures are written 0600, as every file of the agent of a host: a run that is not heavy joins the turn at the start of its command now, and the table it wrote was 0644 ([730c9e1](https://github.com/develar/branch-deck/commit/730c9e17dda95afb1a13f97434dbb2fd07825802))
* **landing:** a baseline on the remote of the GitHub repository of the branches has the target of origin, so Create Pull Request, Request Review and a Safe Push of a branch built on github/master start ([#245](https://github.com/develar/branch-deck/issues/245)) ([54dd2aa](https://github.com/develar/branch-deck/commit/54dd2aa75b9268e1cca9db356807090a202be1af))
* **mcp:** brd mcp answers initialize on its stdout, because run lets go of the lock of the stdout before the server starts ([45b62aa](https://github.com/develar/branch-deck/commit/45b62aa08569ff41864d149011939ad4250273d9))
* **remote-status:** the moved-remote statuses of a table walk against the baseline commit of its sync, not the name, so a baseline that moved since the sync no longer lists the commits between them as the branch's ([1e4af1f](https://github.com/develar/branch-deck/commit/1e4af1f657a03b5c382d43db69e5097e9f73bb76))
* **sync:** a sync whose history ahead of the baseline reaches a root commit is deferred with unrelated_history before it groups a single commit, so a baseline force-pushed to an unrelated history no longer groups the whole history of the repository into the page (1.6 million commits, 214 thousand branches of idea-1), and brd answers the same code with exit 4 ([5e7f276](https://github.com/develar/branch-deck/commit/5e7f2761e0abe81c782d6dd01f5a5702a6481a1a))
* **sync:** the commit of a virtual branch on the same parent with the tree, message and author its copy gets is kept with or without a mapping note, and so are the copies of a stack branch, so a fold below a branch no longer writes its copies again under a newer date, pushes the same commits again, or skips a Safe Push that raced it with "changed after the push" ([0b10016](https://github.com/develar/branch-deck/commit/0b10016abb685f02fc58bc01e1ec8c4328d2368e))

## [1.17.0](https://github.com/develar/branch-deck/compare/v1.16.0...v1.17.0) (2026-11-19)


### Features

* **brd-host:** a later heavy run of the same checkout and command supersedes the one that waits for the heavy turn, which ends with superseded before its lend; the agent names the abandoned slots of its host, so a lent slot of a live run is no longer marked abandoned; the lines of a wait, of another build and of a low disk say what to do ([e0d8b3c](https://github.com/develar/branch-deck/commit/e0d8b3c34bbd0fab9c38844c299e1d25e1d37797))
* **brd-host:** the heavy runs of a host share its cores by what their commands used in their last runs, so a heavy run of a measure goes beside the others while their expected and live cores fit the host, a command without a measure or one that measured the whole host runs alone, and the head of the queue is never overtaken ([a62c9ed](https://github.com/develar/branch-deck/commit/a62c9eded18d77e46d1adfce821eb25ab79ad7f3))
* **lease:** each step of a get names when it started, on stderr and in the steps of its answer, so a get of 25 minutes shows which step took them ([1782c29](https://github.com/develar/branch-deck/commit/1782c29332395129ac99daebe181bcab73102f99))
* **next-step:** the landing needs of tips a sync moved on the same baseline keep the steps of the needs before while the new ones are computed, so no step whose needs stay is patched, and every start, Dry Run and fix of what a branch needs waits for the fresh needs instead, Start Anyway lifting only the refusals it showed ([9932272](https://github.com/develar/branch-deck/commit/993227201b9cdec15faa50d6e0ad4e9049be4b35))


### Bug Fixes

* **brd-host:** a process that started before the command, a Bazel server of the slot found at a later sample, counts its CPU from that sample on, not its whole life, and a sample counts at most the cores of the machine, so a bt run no longer measures 153 cores on a host of 20 ([92134b4](https://github.com/develar/branch-deck/commit/92134b4fc3a80edfccadc5307fac92d8df63736e))
* **brd-host:** the heavy turn that only the holder of the build before holds, ahead of the first run that counts the cores of the host, says so in brd-host runs, not 0.0 of 0 cores held ([c05a0b1](https://github.com/develar/branch-deck/commit/c05a0b1819760764189ce082be11922ec10aa6b5))
* **lease:** a get below the minimum free space deletes no slot for branchdeck.leaseMaxSlots, only the output bases of gone workspaces, so with more leases than the limit it no longer deletes every free slot, the one it would reuse too, and clones one for 25 minutes; the shrink and the eviction free the space by the bytes ([7d9f760](https://github.com/develar/branch-deck/commit/7d9f760d6fe19c7a71124a46a26a13c7d7297c55))
* **lease:** a get that takes the clones lock moves into the trash what a get killed during its clone left, a number directory of the pool in no state that holds only &lt;repository&gt;.cloning, which nothing deleted and whose number was lost (51 GiB in the idea-1 pool from 2026-11-07) ([bb4fec2](https://github.com/develar/branch-deck/commit/bb4fec2aa3ab3e37f32434d0ff7462036995283a))
* **tooltip:** the words of a tooltip, a string, are the description of its trigger, its closed tooltip's too, so a screen reader hears why a control is disabled, and a lazy tooltip of a table row adds no node until it is reached ([e0bc16c](https://github.com/develar/branch-deck/commit/e0bc16cc19cc9a6500e38e7c7967bbc13d5d3769))


### Performance Improvements

* **row:** a component that shows one field of a part of its row selects that field, an object of it kept while it says the same, so the patches of the next step of every branch, which waits for the landing needs after each sync that moved a tip and then has them, render the step of each row, not the row, its status cell nor an island ([9d19ac0](https://github.com/develar/branch-deck/commit/9d19ac0b59406c1f3f8035dbd07fad8ecbfe9a31))

## [1.16.0](https://github.com/develar/branch-deck/compare/v1.15.0...v1.16.0) (2026-11-17)


### Features

* **bd:** a wait is a status, not an action: the Status cell says the state the next step of a branch waits in ("Awaiting review", "Changes requested", "Draft", "Into release-252", "In [#12](https://github.com/develar/branch-deck/issues/12)", "Merges when checks pass") where nothing of the branch's own says more, a click and O open its pull request, and no slot of actions shows it, the row, the header of an island (which says the wait of its whole stack beside its pull request) and the landing overview alike; Rust names the steps that are states (`StepKind::is_wait`, `NextStep.wait`, `RowFact::Wait`), `brd status` says `waits`, and UX Writing's "Status says, Actions do" replaces the quiet step ([6416da5](https://github.com/develar/branch-deck/commit/6416da571f02394c6822f6ec2d7b7bba132c70b9))
* **onboarding:** preserve first-time setup progress ([f82ab88](https://github.com/develar/branch-deck/commit/f82ab8800d3f2c533bde5e973c3e5d15f792f0b2))
* **review:** a BUILD file is folded by its content, not its name: the sections its generator writes, its load lines and its labels fold, the Starlark a person wrote is read ([f89ac08](https://github.com/develar/branch-deck/commit/f89ac08f200cfb4457c11f5ea89824249083a020))
* **ui:** add a fixed Add Repository footer to the picker ([2c69858](https://github.com/develar/branch-deck/commit/2c6985858870c67e0f5d8855518b4dd29cc74d89))


### Bug Fixes

* **bd:** a running robot reads whole in the Status column, which widens for it, so "1h 57m · usually ~1h 39m" no longer paints over the pull request chip after it under the cap of the state track; the robot chip of a row shrinks to its track, and the layout specs check that no track of a row paints over another ([b4ac579](https://github.com/develar/branch-deck/commit/b4ac57932df0fa383dcbf3b99907a25d701fc841))
* **e2e:** the deletion of a test repository closes again the sessions its commands opened after the first close and runs out the clock their operations wait on, and `setupRepo` deletes every repository it made, so a full run ends with no repository, no orphan session and no app of a deleted repository; `/debug/counts` and the warning of a stuck deletion name the test, the commands and the sessions that hold it ([cd10ded](https://github.com/develar/branch-deck/commit/cd10ded8f1625b6caad2486e98ae62b695e7f297))
* **e2e:** the long list of the repository selector asks its first and last option to show their whole height, not their whole width, which WebKit cuts at a whole pixel of the list's fractional width, so the footer test passes in WebKit too ([3bdbc0f](https://github.com/develar/branch-deck/commit/3bdbc0fed8be35d3a5b74a3ddd98aef95ca4c9a9))
* **facts:** the task of the facts of a session ends at its close, its timers with it, also while reads of it are in flight, takes its tickets of one epoch of its session, and hears the session close again as it opens anew for a new lease, so the E2E server's run-out clock of a deleted repository no longer fires its timers one after another (2988 waits for one test of a full run, 2 now) ([f7b67db](https://github.com/develar/branch-deck/commit/f7b67db2ca9cac1938d2c5277b0c63a8344c6395))
* **onboarding:** align steps and clarify setup progress ([4aedc97](https://github.com/develar/branch-deck/commit/4aedc97eb23974c2ce521ac866cfbe06e86d1f26))
* **onboarding:** explain the empty repository selector ([be68a6d](https://github.com/develar/branch-deck/commit/be68a6df57d0cd368bf9817ca5bbe7a4248289fa))
* **onboarding:** open the folder picker from the welcome repository step ([3a45be8](https://github.com/develar/branch-deck/commit/3a45be8a3c03a15b45c3b451b6e327457a2c3eb2))
* **review:** a review fetch tells the session how it ended and keeps the head it brought apart from the refs the prunes keep, so a fetch whose window moved on or closed keeps no refs but gives its window the head, a fetch that fails or is stopped keeps nothing while no window shows its pull request, and the prunes of a session run in order, the newest waiting one in place of the older, the first prune of a start pruning whatever it keeps, a fetch writing only once those decided before it ended, a wait its stop ends (the reviews of 366c4a3e6, 9b2b34249 and 06daf742d) ([#237](https://github.com/develar/branch-deck/issues/237)) ([b6dd952](https://github.com/develar/branch-deck/commit/b6dd952f91fef102fcf5554407c76d3a8109e55b))
* **sync:** the mark of a sync takes the lock of the lease only for a file it writes or one that is there to remove, so a sync of a worktree marked already writes no holder file beside the operations registry and never waits up to 10 s behind another process for a mark of a build before that is not there ([57c3abd](https://github.com/develar/branch-deck/commit/57c3abd0daa96fd4ce1e6ad9fe8381869043406b))


### Performance Improvements

* **engine:** a look of the watch of the operations registry reads `operations.json` only when its stat changed, a session joined or a window gained the focus, a read failed, or its last read is 2 s old, and the next look comes then at the latest, so the events of the other files of `$GIT_COMMON_DIR/branch-deck` cost four stats, and an open, a read or a close without a write wakes no watch, so on Linux the read of a look no longer asks the next one, for ever ([c005623](https://github.com/develar/branch-deck/commit/c0056236a962b81742350b98de4c0e6a02fb3bc6))

## [1.15.0](https://github.com/develar/branch-deck/compare/v1.14.1...v1.15.0) (2026-11-17)


### Features

* **host:** the host keeps the finished runs: a forget removes a run's files and keeps its end and the last 1 MiB of its log, so `brd-host runs` lists the recent finished runs with their exit, start and duration and `brd-host follow` of one answers its end instead of `unknown_run` ([5d35e57](https://github.com/develar/branch-deck/commit/5d35e5703ea455c418595964f87e87b6d6742840))


### Bug Fixes

* **air:** a line of the log the page sends to the IDE carries its reason, the detail of a warning or the error and the operation of an error line, so the log of the IDE says "Cannot run set_demand: Load failed", not the title alone ([cc28fad](https://github.com/develar/branch-deck/commit/cc28fadac26ab80c822823272adc8fa5ecbd95fb))
* **bd-remote:** the scenario table holds a running sync at its grouping under the lock of the table, so an event of the sync beside the grouping no longer lets the table take its end (`row-1-syncing` answered row 11 once in 30 runs under load), and its cases run in at most one thread per core and name their `given` when they answer otherwise ([d398b47](https://github.com/develar/branch-deck/commit/d398b473158eb20a92094a353ab132078b56e166))
* **button:** a disabled button cancels only Enter and Space, so the keys of a row reach it from its disabled Safe Push or push, and Escape closes a sub-window from a disabled button ([5f3b786](https://github.com/develar/branch-deck/commit/5f3b786a6204faa3f0d2deb89f160c26b520c8fc))
* **e2e:** a press late in its test keeps all but a quarter of what is left for the open of its sub-window, at least 250 ms before the timeout, and the harness test presses with 4 s left of 10 (the review of 9e40e277b) ([38502e4](https://github.com/develar/branch-deck/commit/38502e4719a415e2324f7caf9f8881e3ee1c2ecf))
* **engine:** a start, a push, a pull request, a restart and a close run their plan decided once admitted only on what their operation holds: what it needs more is held once, after the operations that hold it, and decided again, a second time refused before the first effect ([#237](https://github.com/develar/branch-deck/issues/237)) ([fe2cb97](https://github.com/develar/branch-deck/commit/fe2cb97ddf4a05f5e1211285c2579ab09ebe8ca8))
* **host:** the cancel of a test's teardown ends every command of its runs within its minute: the gate loop traps SIGINT, and the agent of a process test kills at a grace of 20 s, so `the_end_of_a_test_leaves_no_process_of_its_runs` no longer fails at 63 s when bash drops the SIGINT ([6566a24](https://github.com/develar/branch-deck/commit/6566a24ca877dbebca19792d8d471fc0279733db))
* **operations:** what an operation holds more once it runs goes into its record of the registry of its repository first, busy where another process holds it, and it is admitted again over none that waits for it in the queue, which follow it, so no wait goes round and none of them runs beside it ([#237](https://github.com/develar/branch-deck/issues/237)) ([b8d0306](https://github.com/develar/branch-deck/commit/b8d0306331f74c4331e98466d28a4d0198310e27))
* **page:** a command that answers a Result never rejects: the export of the bindings answers every failure of its call as the ApiError of an error result, a void of a command without one takes a catch (`void-command`), and Oxlint refuses a floating promise ([7008a9f](https://github.com/develar/branch-deck/commit/7008a9fbbf3731378b8aaa6a98fb35c2fa0f5d63))
* **page:** a failed call of a command that is no answer of it is a warning of the log by the name of the command, as the backend logged nothing of it, and the e2e test of a merge whose call fails declares no line of the catch that is gone ([95c74e5](https://github.com/develar/branch-deck/commit/95c74e5b6b147370f39d636049c1a3db3c47d832))
* **page:** a failed check of a typed branch name shows and is asked again, never kept for its name, so a brief failure of the call no longer blocks the name until the form opens again (the review of 3cc201801) ([f5cd6ec](https://github.com/develar/branch-deck/commit/f5cd6ec675d2c129485dd2988c8a472006183c56))
* **page:** every command answers a Result, the value of a body that cannot fail as Ok, so no call of the page rejects; a failure of the e2e mock server is an error line of the log (the review of b5bb7d0b6) ([132f12b](https://github.com/develar/branch-deck/commit/132f12b6bb373721495654b44f3f61d6a78033e4))
* **page:** the failure of a typed name stays its answer when a slower read of another name answers after it, so its field never hangs pending (the review of e44ced061) ([6ace906](https://github.com/develar/branch-deck/commit/6ace906696058b86dbf04a083fad2c02ae40cd11))
* **patronus:** a problems answer Patronus failed is no answer, the details and the read ahead of a failed robot share one problems request, and the notice of a missing review comes where its problems come (the review of c8460b7ed) ([8e07105](https://github.com/develar/branch-deck/commit/8e071056bae5fe07617c815ba7dce6e12ec686cc))
* **patronus:** a robot card pinned by its bottom edge keeps the box of its positioner and stands at its bottom, placed no more while pinned, so what its late details add grows above in the same frame and Safe Push stays under the pointer in Chromium too; the restart test fixes the time of the page with its timers running ([#237](https://github.com/develar/branch-deck/issues/237)) ([8e956b1](https://github.com/develar/branch-deck/commit/8e956b1e1a99b7a446bebc2458eb160389cc7c3a))
* **patronus:** only the read ahead of a failed robot leads the read of its problems and keeps them inside its flight, the details join it or ask on their own, and a late Safe Push of a robot without a pull request comes in the place of Restart (the re-review of 676061627) ([c7d6a52](https://github.com/develar/branch-deck/commit/c7d6a52e8be7e956cac6ce45096b472471cc3c69))
* **patronus:** the card of a failed robot shows why it failed in its first frame, above its actions, from the problems the session read ahead, and its details ask Patronus no problems again ([501a104](https://github.com/develar/branch-deck/commit/501a10404e73416c40f1ebae8dab6415a8e76143))
* **patronus:** the details of a chip hold still by the edge they hang by while the pointer is in them, and a robot card hung by its bottom edge stands its first row of actions there, so nothing that comes or goes moves an action under the pointer (the re-review of 0cb6b9cee, R3 of 46ece10d6) ([507a5cc](https://github.com/develar/branch-deck/commit/507a5cc17e4c62ff22bfd15fe153c3f29670aa44))
* **patronus:** the start line of a running robot says only what its card knew as it opened, the time left moves to the row Progress past the actions, and the details of a chip measure the edge they hang by as they move and at each open (R3 of 46ece10d6) ([63ac8ba](https://github.com/develar/branch-deck/commit/63ac8baf78b30709ee2113e7441ed25667e8d787))
* **review:** a review fetch tells the session as it starts, so the prunes keep its refs until its window closes, also when the demand of the window comes after a listing that withdrew the pull request, which pruned the refs of the review on screen and made the late demand prune again (`review-requests.spec.ts:1192` saw three prunes for one once in 1254, the fetch landed before the demand in 11 of 80 runs under load) ([#237](https://github.com/develar/branch-deck/issues/237)) ([dfbcf20](https://github.com/develar/branch-deck/commit/dfbcf20fdabfd9752314ea7a03e3fd4381470c06))

## [1.14.1](https://github.com/develar/branch-deck/compare/v1.14.0...v1.14.1) (2026-11-16)


### Bug Fixes

* **bd-lease:** the import of `Killed` in lease_test is `#[cfg(unix)]` as its every use is, so the tests of bd-lease build on Windows again (unused import under `-D warnings` since 7381d8268, which moved `Killed` to test-utils) ([73fc71e](https://github.com/develar/branch-deck/commit/73fc71e7ce9db016174c56fb2e2b5d9135fac961))
* **diff:** the diffs read as they mount the content box their observer reports, by its arithmetic, so its first report changes no size of theirs at any zoom of the app (the review of e4acc6530) ([95a82d2](https://github.com/develar/branch-deck/commit/95a82d2335ffc3194fc2247459f1b4ec80337f3b))
* **e2e:** `holdSizeReports` lets every report through once released, as the other holds do, and the test of the zoom resizes the diffs after the release (the review of e4acc6530) ([5a8e4d8](https://github.com/develar/branch-deck/commit/5a8e4d836b7d50f4110ce6fb1acb3fdf14a4433b))
* **e2e:** a press that opens no sub-window waits for its open by what is left of its test, so it fails with its own words before the timeout of the test also late in it (the review of f58794bd5) ([cca7fbe](https://github.com/develar/branch-deck/commit/cca7fbe02112c82786725f3e2026320ba2c6aadc))
* **e2e:** the deletion of a test repository removes its files only once the sessions it closed ended, so no git of a sync a Fetch let go runs in a removed directory, and the fetch of moved remotes holds the repository as the other reads of its facts do ([ef1b08d](https://github.com/develar/branch-deck/commit/ef1b08d9fa92508544d0375636f692ee7471cc15))
* **host:** $0 in a script that heavy reads names what the shell names, so a polyglot wrapper that runs itself again under bash is no heavy run by itself ([7d06228](https://github.com/develar/branch-deck/commit/7d062287b9638f5dd2ccacd6bc08f3157e079c6f))
* **host:** a fetch writes through notes.local of a lease while it links to the notes of a lease of the same repository, and through no other link, so `--fetch notes.local` brings the logs of a run into the notes of the lease; the layout of the notes moves to git_ops::lease_slot, whose paths lease-pool builds on ([3fe665f](https://github.com/develar/branch-deck/commit/3fe665f3f8514ecafce781343b774a98c91b22f3))
* **host:** the eight options that pnpm 12.18.0 reads with a value and pnpm 10 as a flag before a script count both ways, so `pnpm --no-proxy e2e` on a host with pnpm 10 is heavy; the test that keeps the tables apart covers the three ([799acb6](https://github.com/develar/branch-deck/commit/799acb6e648fe6fcd12ee1f8143d8d61b254930c))
* **patronus:** a repository is gone once the looks that find its git directory missing span a RECHECK, not at two looks, so the burst of events of a volume that unmounts closes no session, and the children of the tests are killed as they drop (the lows of e1a580253) ([e0af225](https://github.com/develar/branch-deck/commit/e0af225e38bcf2f8a6b0b262754235cebbe3ce5f))
* **patronus:** a restart is admitted with what its plan holds also while the session refuses it, and its plan once admitted runs only on what it holds, so a Safe Push of its branch waits for it and Patronus never runs two robots of the branch (the review of 46c8ecc2) ([1a8c613](https://github.com/develar/branch-deck/commit/1a8c613fafda44d43936c0a9c4ff294ab8fcd64d))

## [1.14.0](https://github.com/develar/branch-deck/compare/v1.13.0...v1.14.0) (2026-11-16)


### Features

* **lease:** a get below the minimum free space prunes the stale build output of the leased slots by their cargo rules before it cleans a free slot ([f834901](https://github.com/develar/branch-deck/commit/f8349017206067e43c85eda2f58f99cffbcedac3))
* **lease:** a get below the minimum free space returns the idle leases whose work landed, and a reclaimed slot counts as returned when its lease went quiet ([01758bc](https://github.com/develar/branch-deck/commit/01758bc85dd9b99ba7f94b1a1c8af93f2e841d70))
* **lease:** a lease has notes of its own outside its worktree, which notes.local links to and which outlive the return until they expire ([e9e8d36](https://github.com/develar/branch-deck/commit/e9e8d363f129656ade197052365afdc184a3df10))
* **lease:** brd lease disk reports the pool of its repository, and --all every pool of the machine ([ba7a533](https://github.com/develar/branch-deck/commit/ba7a533f4c4721ceb1747b3bc7633cf3a48dc13d))
* **lease:** brd lease disk tells each step on stderr, and the progress counts the slots that remain after the FSEvents check ([f0e193b](https://github.com/develar/branch-deck/commit/f0e193b7b9dcdaa29ae6e522b8ed4fa33902edcc))
* **mark-stats:** the moves are timed apart from the uses that follow them, and diff-view says what they cost on the Studio ([39b8224](https://github.com/develar/branch-deck/commit/39b82243c5be4994d8f9c6c9ff9ab78a05aaa0f8))
* **review:** Approve and Safe Push… of a pull request to review stands in its place, waiting for Patronus, from the first view where git names a repository Patronus knows ([2c07274](https://github.com/develar/branch-deck/commit/2c072747da7bf660c5f2a24b890402df90c16dcd))
* **workspace:** a lease names the build config files that its home branch changed since it forked, so the holder follows before the next build ([117cb2f](https://github.com/develar/branch-deck/commit/117cb2f274d8149dc840ab04dd84d24bf9a516b4))


### Bug Fixes

* **alerts:** the alert of a failed sync stays while the next sync runs, so the rows below it and its Sync Again stay under the pointer ([ee7ed6c](https://github.com/develar/branch-deck/commit/ee7ed6cd31684f43a3207e6e5ce1ff0c5b0e37e5))
* **build:** a cargo build beside the Air build of the page reads one finished build, so the e2e server no longer fails on "couldn't read dist-air/assets/…" ([05d55bb](https://github.com/develar/branch-deck/commit/05d55bbb0724a7edc470456c44b02e685d0e88e7))
* **build:** a publish link left by a stopped publish of the Air build is removed by the next one and waited for no more after a minute, a failed copy names `pnpm build:air`, and the e2e lock is a hard link of a written pid file (the review of 32b2ca2b) ([fa30bb8](https://github.com/develar/branch-deck/commit/fa30bb8ece436ff1dd7361afc034e16e2919aea2))
* **build:** each Air build of the page is a directory of its own that dist-air links to once finished, and the build script of mcp-host reruns on a stamp every publish touches, so a cargo build never keeps the stub or an older build (the review of 7e7d7b8d) ([13b2220](https://github.com/develar/branch-deck/commit/13b2220c15c08c4b95785d51c55cc56298bc1554))
* **button:** no aria-disabled control takes a hover or a press, by the hover and active variants of Tailwind, and the slot of a lost start is a status ([c829cf9](https://github.com/develar/branch-deck/commit/c829cf90e3f2cdb2c236248dfd87c0ce3865911a))
* **columns:** the items of Status and Actions stand at the end of their cell, so "⋯" stays under the pointer as the last push of the view ends ([3132066](https://github.com/develar/branch-deck/commit/31320660505d4eb2f0560a999f7fe3a232a6c712))
* **companions:** a primary that can not be read is unknown, so its companion is never taken over, and a companion unlinks its side of a half link ([64347d5](https://github.com/develar/branch-deck/commit/64347d5ab468ae061a3abf527450916b5fad7126))
* **companions:** a write of a companion reads and writes both configs under the companion locks of both repositories, the app holding both writers, and a half link shows on the side that has it until the next write repairs it ([0c6ea54](https://github.com/develar/branch-deck/commit/0c6ea54797d6cf579f391576314fa2d4f28741ea))
* **companions:** the check that a companion has one primary runs with the write of its side in the writer of its config, so of two primaries that add one companion at once the second is refused ([66f2e09](https://github.com/develar/branch-deck/commit/66f2e092d24d31f52fbc4f35a7cf7d6521120577))
* **companions:** the refusal of a companion of an unknown primary says "cannot" and where Unlink is, Unlink of a whole link is disabled with why, and a gone primary says it may come back ([09a41a0](https://github.com/develar/branch-deck/commit/09a41a0c2f66d8143be5b6abbde70c20ae62ee8e))
* **dialogs:** the lock wait of the squash dialog and of the commit preview comes over the lines of their footer, which keep their room, so Squash and Save keep their boxes under the pointer that pressed them ([3e9e63b](https://github.com/develar/branch-deck/commit/3e9e63b92823c25c17604538cbfcfa015a932ff9))
* **diff:** a caret the engine gives past the end of its text is no name under the pointer, never an error of the page (WebKit, `subject-marks.spec.ts:511`) ([d5f725f](https://github.com/develar/branch-deck/commit/d5f725f2278831da12cc315c51ff21966bef0078))
* **diff:** a pass of the painter reads the selection once, at the first row it asks about, not once a row between the rows it replaces, and the review benchmark measures H ([f51213e](https://github.com/develar/branch-deck/commit/f51213e5af8a5547fd416adc2901e04aed6f6b7a))
* **diff:** the diffs of a review read their height as they mount, so N pressed before the first report of their size scrolls to its stop, the space past their end laid out from the start (quiet-changes.spec.ts:484) ([e4acc65](https://github.com/develar/branch-deck/commit/e4acc6530b215358695b77cb2581f2a9e85e10d3))
* **e2e:** a request a leaving page left behind is told by the first line of its error, so the unhandled "Load failed" with the stack the log of the page puts after it counts no error (moved-lines.spec.ts:292 in WebKit) ([7fe94e5](https://github.com/develar/branch-deck/commit/7fe94e5cc376f53f59d8f5fd7b149e799b4c60b7))
* **e2e:** a stall is the machine by its swap from 50 pages a second, says when the page was not asked, and the probe near a timeout counts from the start of the fixture; the H of the benchmark checks the notes before the press ([978452c](https://github.com/develar/branch-deck/commit/978452ccc0446340d68aa0a102c7a790ea180edc))
* **e2e:** a stop of N or P in the quiet-changes spec is read once its row shows its code, which the painter draws after the text of the side came ([7dac93c](https://github.com/develar/branch-deck/commit/7dac93c3f368417984e922341ed3670293811814))
* **e2e:** Ctrl+, of the title-bar test and every open of Settings through openSettingsWindow check the window once its open answered ([5b54b5f](https://github.com/develar/branch-deck/commit/5b54b5f62a05156e204dfaa10fac184031adc25c))
* **e2e:** every press that opens a sub-window checks the window once its open answered, through one helper that takes the press, so no test polls the opens for 5 s after a press (the class of 1566c40a) ([21ced04](https://github.com/develar/branch-deck/commit/21ced0489bf381780c3975fdeebf184ac4bbb79e))
* **e2e:** every press that opens Settings checks the window once its open answered, through one helper that takes the press, so no test polls the opens for 5 s after a press ([ab31ee0](https://github.com/develar/branch-deck/commit/ab31ee0c448817dd41bb7d41470d46c8ab593daa))
* **e2e:** the first H of the quiet-changes test waits until the rows of Alpha.kt took Wrap.kt below the view, which the diffs of Alpha.kt can do after those of Wrap.kt ([73eaa63](https://github.com/develar/branch-deck/commit/73eaa6397f3e2263d736ee0b8db8d7a984dae353))
* **e2e:** the hover of a busy push is read with its description closed, which a hover opens and tints the button by aria-expanded ([b669d85](https://github.com/develar/branch-deck/commit/b669d852cd3aa9251d9865a7c7c640ba29bce240))
* **e2e:** the hovers of a status in the row layout spec wait for the first push, whose late track moved the status from under the pointer ([dea2796](https://github.com/develar/branch-deck/commit/dea2796077bb383d0ae0ac44061248b24380cfa5))
* **e2e:** the lock of a run that ended is taken over by one start at a time, the holder of `<lock>.takeover`, so three starts at once end with one owner; a start removes the files of the starts that ended, and on Windows a call another process holds the file of is tried again for about a second (the review of 9a71d13e) ([afb4960](https://github.com/develar/branch-deck/commit/afb49600da0a7b8a6b1f784212eadda127d0312e))
* **e2e:** the owner chip test of the review window waits for every file again after Show All Files before it presses P or K, so a key the page handled under the one chip is not lost ([7ea4eb3](https://github.com/develar/branch-deck/commit/7ea4eb39ce6f67c4c747a97a273f813d59536ede))
* **e2e:** the review window tests of review-requests.spec.ts read a pull request once its fetch answered, and a write's toast once its answer came ([177204d](https://github.com/develar/branch-deck/commit/177204df21bd97dc01159c0de39f2faf9d417c38))
* **e2e:** the robot card tests measure the card once its details came, a row above Safe Push that comes a frame or more after the card opened ([73d9c48](https://github.com/develar/branch-deck/commit/73d9c487c1ccb3b5159979a89937dc65df87c6ac))
* **e2e:** the Safe Push review test opens the menus of the rows once Patronus answered, and reads the commits of a pull request once its fetch answered ([feba53f](https://github.com/develar/branch-deck/commit/feba53fbf461ae5aff08ed6265a8bbc983dfe0f7))
* **e2e:** the Safe Push tests of a stacked branch that lands alone check the popover once the unstack or the move and its sync ended ([f7da60d](https://github.com/develar/branch-deck/commit/f7da60d2c3409a4d2352c871e1b0ab7e16e5aba1))
* **e2e:** the Stop Waiting test of Safe Push waits for its start in the backend before it looks for Stop Waiting, so a load on the way there misses nothing ([22d562e](https://github.com/develar/branch-deck/commit/22d562e9478ddabddf16089556fbf4d00b7005c1))
* **e2e:** the swap of a stall is the rate between the samples of the counters around it, the sampler takes one more as the run ends, a page that closes in the probe is unknown, and neither says when the page was not asked ([56c1e88](https://github.com/develar/branch-deck/commit/56c1e883bf8cbb776e8033469f50052fdbd83c93))
* **e2e:** the test of Approve and Safe Push… waiting for Patronus checks the review window once its open answered and its fetch of the pull request answered, before the confirmation ([a01df8b](https://github.com/develar/branch-deck/commit/a01df8b862c4e9f3979bd0c05038ff6deb57b6e3))
* **e2e:** the test of the git alert during the next sync waits for the view of its running sync, not for the busy Sync, and the JSDoc of addRecentProject is its own again ([a0be85d](https://github.com/develar/branch-deck/commit/a0be85de00ce97bfd2c4d9dc70e8e5a68e04217b))
* **e2e:** the tests of Settings → Tools check the rows once the read of the tools answered, which runs every CLI and its fakes ([6edbe9f](https://github.com/develar/branch-deck/commit/6edbe9f58c0985b817f26c5e4e337ba5354d14e9))
* **e2e:** the underline of the link under the pointer in the symbol navigation test is read in one evaluate of the page, not a list of the links and then a box of each ([de2b78f](https://github.com/develar/branch-deck/commit/de2b78f2d5c65c5d39b442232a0fa9b79746e3ec))
* **e2e:** two starts that take over the lock of a run that ended at once never both run: the dead lock is moved aside under a name of the start and dropped only if it is still that run's ([a524a48](https://github.com/develar/branch-deck/commit/a524a48b2c806565c228bfc503e4fdf2399a3618))
* **engine:** a park reads the Park of the branch as the menus have it, one rule with them, and the restart the same actions of the session; the refusals say "pull request [#7](https://github.com/develar/branch-deck/issues/7)" and "a Safe Push" after the colon (the reviews of 9270835a and b529ab6c) ([f2e5d29](https://github.com/develar/branch-deck/commit/f2e5d29dbc55f14993b88cbb50e4366c9315dc02))
* **engine:** one rule of Rust says when a pull request refuses a new one, an open one or a merged one that landed the subject, and the menus, the dialogs and the plan of a creation read it, so a follow-up beside a merged one is offered alike everywhere (the review of 939a5757) ([db6def3](https://github.com/develar/branch-deck/commit/db6def301f9ec20b2a806b2b894adbc57fb77aa8))
* **forms:** the lock wait of a form of a row comes where it moves no button the pointer pressed: on the line of the buttons of the drop and of the squash of the fixups, below the input of a move ([f2c8db3](https://github.com/develar/branch-deck/commit/f2c8db39e74423a4a3cde72166b615b1ef65a2b4))
* **header:** Stop Waiting comes on the left of the Update button, so the button stays under the pointer and its steps stay open as the update waits for the lock ([c8c1592](https://github.com/develar/branch-deck/commit/c8c1592c0a6a28e109f24ed441f6c1c74f295a9b))
* **header:** the landing indicator is of a selected repository, and empty it shows nothing ([9cae5bf](https://github.com/develar/branch-deck/commit/9cae5bf5412558265ba2cd79b5567d24ef8650f5))
* **header:** the landing indicator keeps its place, empty and disabled, while nothing is on the way, so the first work that comes moves Update and its Stop Waiting from under no pointer ([d8f860f](https://github.com/develar/branch-deck/commit/d8f860fef9b6a130a3154e2c1e891e688e5dc2f4))
* **header:** the time of the last sync keeps its room from before the first sync, so the first sync moves Activity and the landing indicator from under no pointer ([2c83d90](https://github.com/develar/branch-deck/commit/2c83d902164b3f40986e58143478b3b1da7ef0e7))
* **host:** `npx playwright test`, `pnpm playwright test` and `pnpm -C <dir> e2e` are heavy runs of this repository, as its table says of every Playwright run ([7dff170](https://github.com/develar/branch-deck/commit/7dff1701d26e4207168dd14b2624f5cbe0b3ab8e))
* **host:** a panic of a supervisor after exit.json reaches the log of the agent as one line with the id of the run, after the hook that wrote it to supervisor.log, which goes with the forgotten run ([a7598a2](https://github.com/develar/branch-deck/commit/a7598a243304864c803b536bcea1c0fb14e4a0ed))
* **host:** a pattern of heavy matches what a command runs: pnpm without its options before its script, and every run of playwright test by any runner, so `playwright test*` replaces the patterns per way of writing it ([d03932f](https://github.com/develar/branch-deck/commit/d03932fe76ec8a45773bfcf3b402a8ab8354e7ce))
* **host:** a process that started as the SIGINT of a cancel came gets it again a second later, so a shell that got it between two commands no longer runs on to the SIGKILL ([fa66a9f](https://github.com/develar/branch-deck/commit/fa66a9f41cbbd63ca237db8918d58a5375f9d97a))
* **host:** a runner of playwright test counts by its path and with the values of its options, and a long option of pnpm outside its documented value options counts also as a setting of .npmrc with its value, so `/usr/local/bin/npx playwright test`, `npx -p @playwright/test playwright test` and `pnpm --registry <url> e2e` are heavy ([40abba8](https://github.com/develar/branch-deck/commit/40abba843b464727b4702b14905a524be385e514))
* **host:** a shell that wraps a heavy command is a heavy run: the client reads the script of `-c`, `env` before a shell, a shell in it, substitutions in quotes and the script files of the working tree, and a shell's script it cannot read counts as heavy ([75c566e](https://github.com/develar/branch-deck/commit/75c566e02a10208cb4ad1914ed6e85c8269f8d4a))
* **host:** the lines of a supervisor after exit.json reach the log of the agent with the id of the run, since a client forgets the run once it ended and supervisor.log goes with its directory: why a give-back failed or a slot stays in quarantine is readable on the host again ([a243336](https://github.com/develar/branch-deck/commit/a24333642584b3f5c477924e4db995f1bdd4bcc5))
* **host:** the options of a runner before playwright, pnpm by its path and every documented value option of pnpm count, a text run by its path without a first line `#!` is a script, and a file read as no script is expanded when a shell runs it ([bbb849f](https://github.com/develar/branch-deck/commit/bbb849f2b9b80a0566e4c7174a0f7ff857906725))
* **host:** the starts of the second SIGINT of a cancel compare in clock ticks since the boot on Linux, and the doc of end_group is its own again ([f49be8a](https://github.com/develar/branch-deck/commit/f49be8af9629d3ae877f6832d3e8f5e8aca89d48))
* **host:** the value options and the flags of pnpm are those of pnpm 12.18.0, the packageManager, and the run options of pnpm 10, each --no-… but --no-proxy is a flag, and only a long option outside both counts also as a setting of .npmrc, so `pnpm --silent test:unit e2e-pins` stays a light run ([e8f8e9c](https://github.com/develar/branch-deck/commit/e8f8e9cfd6e97ac93003ba7208c175f3302a77a9))
* **host:** the wrapper itself counts before what it runs, each script is read once and 64 at most, and a script past the depth is heavy, so a pattern that names a wrapper matches it again and a script that reads itself is read once ([4de6776](https://github.com/develar/branch-deck/commit/4de6776ce0e233e2b0d3083eaab062282e4af8e5))
* **landing:** a start that fails after its push or merge ends the update in the toast of the push, by the error it answered or the failure of its call, so "Rebuilding on the new master…" never stays until closed by hand (the review of 6ccae40f) ([a44f174](https://github.com/develar/branch-deck/commit/a44f1741f1e260de8b8ac8ad8a9fbfe25b081240))
* **landing:** the toast of a push or a merge into the target stays while the update after it runs, so a slow update ends in that toast instead of a second one ([900eb5f](https://github.com/develar/branch-deck/commit/900eb5f83af7ca01ab45edf66047e80e6bd39f10))
* **lease:** a delete counts what each unlink frees, so a trim of APFS clones no longer reports more bytes than the volume gained ([e37890c](https://github.com/develar/branch-deck/commit/e37890c1bdd48b666333024453d078222dbc17db))
* **lease:** a failed reclaim of an idle lease waits an hour, and a reclaim moves only the slot it returns ([c4c7754](https://github.com/develar/branch-deck/commit/c4c7754b96fbbade0cd997c6613a33aee627fa4f))
* **lease:** a reclaimed slot is the coldest free slot of its pool for every brd, and a step back of the clock reorders no pool ([067da11](https://github.com/develar/branch-deck/commit/067da11b2ec83ff1674f9309d4f6c940b50cd3a9))
* **lease:** a reclaimed slot never reads as an earlier free period of itself, so `pool-disk` shows no stale measure as current and no app record of that period counts again ([0e56242](https://github.com/develar/branch-deck/commit/0e562427a0cdd9535e9379872ac2c4e90d2cae6d))
* **lease:** the cargo rule joins a classic unit by its hash, keeps an object newer than the outputs of its unit, and a low_disk_space counts only the shrunk slots that freed bytes ([e959dca](https://github.com/develar/branch-deck/commit/e959dcad3fa024f8aff6a2c2dda74a9442abea28))
* **lease:** the cargo rule keeps an incremental dir while a kept unit of its crate wrote its newest session, so the next build of that unit reuses its session (the review of 42871c47) ([f65aad8](https://github.com/develar/branch-deck/commit/f65aad8b0ad6bd87d16a9db9321eef2fd08fa20c))
* **lease:** the cargo rule moves stale units only under the locks of cargo, keeps the newest units of each target, and deletes the old objects of rustc that no build reads ([810059c](https://github.com/develar/branch-deck/commit/810059cb6aa71401bffa33e8cb2bf0625754d8e0))
* **lease:** the checkout of a new slot under the clones lock writes the pointers of Git LFS, and the get pulls their content after the release ([a9e1a46](https://github.com/develar/branch-deck/commit/a9e1a460dbdece25916e2b87509235af04504580))
* **lease:** the commit of the files of a worktree keeps the CRLF of an edited blob where git add keeps it ([1698e48](https://github.com/develar/branch-deck/commit/1698e48f37f9343bd2be354ea3d49d34ff346ebb)), closes [#230](https://github.com/develar/branch-deck/issues/230)
* **lease:** the concurrency scan holds the file locks of a lease and of the companions to the rule of the repository lock, and the mark of a sync waits for the lock of the lease on the blocking pool ([069305d](https://github.com/develar/branch-deck/commit/069305df6f156185cdf78c096a25351e3086e6be))
* **lease:** the intents of a window and brd write the files of a lease only under the lease they began under, under the lock of the lease, by one builder of their paths ([e93fe90](https://github.com/develar/branch-deck/commit/e93fe90905c05f89491c563d05a8680dc937b877))
* **lease:** the notes move across volumes by a copy, none expire where the state of the pool can't be read, a get whose notes fail leaves none, and no file in notes.local is a change ([c707fed](https://github.com/develar/branch-deck/commit/c707fed80dabb340952f4e166352aaff68521896))
* **lease:** the object pass of the cargo rule holds the objects that the sessions of every dir of incremental/ hold, so a build after the release keeps the parts it links again (the review of 42871c47) ([08330ee](https://github.com/develar/branch-deck/commit/08330ee9f58bb13749cf64739c0d775c9fed1733))
* **lfs:** a move of the files fetches the objects of Git LFS it needs before the repository lock, so its smudge under the lock reads the store only ([64f2e06](https://github.com/develar/branch-deck/commit/64f2e06986d1f2c2c48fa594df704a72908e0e00))
* **lfs:** a move whose fetch failed where the repository skips download errors downloads nothing under the lock, a failed pull of a slot is checked out, and the commands of Git LFS are killed after 10 minutes without progress (the review of 336c87f0f) ([beba961](https://github.com/develar/branch-deck/commit/beba9616a232bb2539bc0066fc017afcf5e3e05e))
* **lfs:** a repository that skips download errors goes on with the pointers of a failed pull or fetch, and the commands of Git LFS end at a deadline ([336c87f](https://github.com/develar/branch-deck/commit/336c87f0fa1957e00724fef2dfce353a4776553e))
* **lfs:** a resolve session fetches the objects of Git LFS of the upstream before its locks, the paths go in lists of 8 KiB, the fetch ends on a cancel, and a moved store is checked where the config puts it ([771fd68](https://github.com/develar/branch-deck/commit/771fd68f2ef19979fb8e9cfafb498260c896e788))
* **lock-wait:** a screen reader hears whom a rewrite waits for, and its Stop Waiting takes the focus the press left on the surface and gives it back as the wait ends ([72c0658](https://github.com/develar/branch-deck/commit/72c06585e6fa60306e459cd0bdd22faa21515c30))
* **lock-wait:** Stop Waiting gives the focus back before it leaves the document, so a popover takes no focus on the page for one that left it and stays open ([7e4a4fb](https://github.com/develar/branch-deck/commit/7e4a4fb75ba66c5fbde835ddb56350a427cf7979))
* **lock-wait:** the live region names the holder without backticks, a busy button that keeps the focus takes no hover and no press, and the focus tests of a lock wait run in WebKit ([139c528](https://github.com/develar/branch-deck/commit/139c528fc3a36c0faab32cbdcaabc25df727423d))
* **mcp:** brd mcp answers a tool it has not with -32601 unknownTool, the code the contract gives it, and a test pins every refusal to the code of its reason in ErrorObject ([a2eafa3](https://github.com/develar/branch-deck/commit/a2eafa32f0da0c709b150601f4d6c637d5af9e93))
* **menu:** "Squash 1 Fixup…" comes into a branch menu opened before the plan of the fixups answered, in the place it held ([8ac9d00](https://github.com/develar/branch-deck/commit/8ac9d00e1e44f08cbffc8984b2f843c404869595))
* **onboarding:** the fields of a lease in the state of a repository are one list that only Rust writes, each under its lease, so a slot leased again has no room for rows of the lease before ([bca7a21](https://github.com/develar/branch-deck/commit/bca7a21175aea35d197f1a9c2365948b70380eeb))
* **onboarding:** the time of a sync is the session's own record, of the lease it opened under, and a write of a window keeps it, so a slot leased again shows the Ready to Sync card ([d85271e](https://github.com/develar/branch-deck/commit/d85271e47d837c12e6de4370a95e0954d32351b2))
* **page:** a change in the chain of 256 microtasks after a callback of an observer lets go any element, past the flushSync with which floating-ui places a popup ([b6672eb](https://github.com/develar/branch-deck/commit/b6672ebc1732925d44c5a9ecbc9c29843f297116))
* **page:** a change in the delivery of an observer lets go every element of ours the update would skip, a change after it none ([9c4c8cb](https://github.com/develar/branch-deck/commit/9c4c8cbe70ddd6f8e7a5619c3200f70f55a650f5))
* **page:** a loop is told by the box each observation observes, as laid out with its scroll bar; an element observed again in a delivery leaves the engine ([811ba04](https://github.com/develar/branch-deck/commit/811ba04e5d5dde545d2761a6cba188b12023d273))
* **page:** an element first observed in the delivery of an observer waits for its end; a cycle counts a release after the element's report ([a51c217](https://github.com/develar/branch-deck/commit/a51c21709ba152de062efd694493a3b870599e0e))
* **page:** an element that changed or left the page between a loop and the report of the probe is not named, so a render in the task of a library's loop at a zoom of the app makes no error of the page ([c499404](https://github.com/develar/branch-deck/commit/c4994046b0d9582c90b946840379fcab5e1b3eca))
* **page:** observeSize watches the page to the end of a delivery, a late change letting go the elements it is in ([5756a8c](https://github.com/develar/branch-deck/commit/5756a8c76451799140d33573bfe253dbd79973bf))
* **page:** the delivery of observeSize takes the reports of the libraries and the changes of ancestors; a cycle is 10 releases within 20 frames ([e948d0d](https://github.com/develar/branch-deck/commit/e948d0d98b977f9b390d2f697b152fa3d85d622e))
* **page:** the elements a loop left pending are told by the engine's own boxes, and a cycle is measured against the layout of its element as reported, so a zoom or a fractional scale of WebKit makes no loop of the page ([b4bfaae](https://github.com/develar/branch-deck/commit/b4bfaae9d6677eed2bd2a99b44448803ec900f52))
* **page:** the line of a ResizeObserver loop names an element without a test id by its tag and role in the nearest named ancestor, and the first test of observeSize no longer imports the toasts ([a3806da](https://github.com/develar/branch-deck/commit/a3806daa392f20744474f43d2ec13878e1868a31)), closes [#234](https://github.com/develar/branch-deck/issues/234)
* **patronus:** a start with a profile the user chose, of a branch whose pull request starts it by its /patronus comment, is refused by its plan and its run, never dropped for the default checks ([e901028](https://github.com/develar/branch-deck/commit/e901028c38267eab1b9afa356b837a7ca3c6717c))
* **patronus:** the details of a robot that come after its card opened stand past its actions, so its Safe Push stays under the pointer ([46ece10](https://github.com/develar/branch-deck/commit/46ece10d666f0f7d64ee7e46540dddae8ec9ea00))
* **patronus:** the engine refuses a restart the session offers not, before any push or restart, with the code of its blocker, as the menus decide it ([4d91cb9](https://github.com/develar/branch-deck/commit/4d91cb95abc43062b86498107ed90ac95ecb4d68))
* **perf:** the H of `pnpm perf:diff` runs in Inline alone, where the note of a quiet run opens; in Split it opens nothing by the spec, so the phase is skipped there with its reason ([82f8668](https://github.com/develar/branch-deck/commit/82f8668435cede94ff70ac0b9d0db81c52dd79d1))
* **pick:** a pick that lands nothing follows without a green check, so a lease follows a build config change at once where pick_requires_check is set ([8f6b8f4](https://github.com/develar/branch-deck/commit/8f6b8f4ab347630e522ca484386b3550d77a8d8e))
* **process-scan:** the start clock of a platform without a scan is a plain fn with its reason, so the clippy of Windows passes again ([48f921b](https://github.com/develar/branch-deck/commit/48f921bb4e71c629db72e573e34db89a0f76c426))
* **processes:** a child never runs above its parent and no niceness fails its start, and the line before the command of a host run names the niceness the command got ([71e4377](https://github.com/develar/branch-deck/commit/71e43774f9abf803246a301886a6445829cbf561))
* **processes:** a kill confirms its tree only in a round in which every process halted, and a scan after the kill finds what an external SIGCONT let the child start, so settled no longer says more than the kill did ([b50e4a2](https://github.com/develar/branch-deck/commit/b50e4a2b6f10cfd4a25e898f077121f7080fb214))
* **processes:** a kill of a tree kills nothing before two rounds in a row found the same processes, every one halted, so a process a round missed at any depth stays below a living parent ([443a7fe](https://github.com/develar/branch-deck/commit/443a7fe56e8cf1d175ea72fc4499638ac3793d3c))
* **processes:** a kill of a tree kills the child only after a round of scans finds nothing below it, and the kill tests wait for the exits instead of a clock ([eecdef9](https://github.com/develar/branch-deck/commit/eecdef968a28683e4cdc3d434b38b2e8a7f79e1e))
* **processes:** on macOS a killed process of a tree counts as exited only once its exit ended, so its parent is never killed while the kernel still gives its children away, and macOS sends no SIGHUP to the caller ([c86ea0b](https://github.com/develar/branch-deck/commit/c86ea0b234aaf4da045f75edff4729057e83e9d8))
* **processes:** on Windows a child of a tree starts suspended and runs only once it is in its job, so a process it starts at once is in the job too ([ecdb776](https://github.com/develar/branch-deck/commit/ecdb776750f31ae787e92d29e63ccda1bd0faac1))
* **processes:** on Windows a child that gets no job runs without one, said once, and the test of an external SIGCONT waits for a fork the rounds did not find ([82a1893](https://github.com/develar/branch-deck/commit/82a189391cfd9599d3835b8d104f027bb45d144e))
* **processes:** the scan after a kill runs whatever its waits did and reads its list again, and an unsettled kill names why ([2061acc](https://github.com/develar/branch-deck/commit/2061acce9f26313cc8d40e79fd05bb1878ee83c9))
* **pull-request:** the engine refuses a second pull request of a branch that has an open one, or one merged into the target, before any push, as the menus offer Open Pull Request in its place ([bdd39f1](https://github.com/develar/branch-deck/commit/bdd39f1e1acabd85ef45718f1138605943b40895))
* **review:** a failed fetch of the request the review window shows stays until Retry, so the window no longer fetches it again of itself while the user moves to Retry ([b4b828e](https://github.com/develar/branch-deck/commit/b4b828e3ffd7259e497cbb49072ea8e06e64827e))
* **review:** a moved head the late view of the session brings with the review plan keeps the review on screen until it is read ([e347243](https://github.com/develar/branch-deck/commit/e3472432084e499d17b04c03955c3d3918028702))
* **review:** a read ahead is best effort through one helper, `readAhead`, so a failure of the IPC of the read ahead of a review is a warning of the log, never an unhandled rejection of the page, and the next open reads it ahead again ([ce7c607](https://github.com/develar/branch-deck/commit/ce7c607470ad21fbd00befb16726a623d29a4d3a))
* **review:** a review window whose session tells the review plan after it showed the review shows the plan at once, not once it is whole ([8fa1ab3](https://github.com/develar/branch-deck/commit/8fa1ab3b89e914a75463da99c17c78c5e83c5ac9))
* **review:** N and P step from the selected file while the diffs showed no change, and the tests check what a push, a CLI action or a link of a GitHub stack did once it answered ([69e649f](https://github.com/develar/branch-deck/commit/69e649feb9d71baccd8d6a7c422088843e7be6eb))
* **review:** N and P that start from the selection take the section of its row, the part of a file in parts, not the first section of its path (the review of d16c99b4) ([f45d716](https://github.com/develar/branch-deck/commit/f45d716a426157ecc0d05adf277d7494f5adceb7))
* **review:** the engine refuses a Safe Push of a reviewed pull request the session offers not, before the approval, with the code of its blocker, as the menus decide it ([9ab48da](https://github.com/develar/branch-deck/commit/9ab48da2683794df85cc57c28b3814a605a48ddd))
* **review:** the groups of a code-owner check are of the tip it asked about, so a review window whose session told it the branches after the check answered marks them, and the test of Approve on a new head holds the plan it waits for ([7733e45](https://github.com/develar/branch-deck/commit/7733e459f40a08c4ac548dd23674720b45d6e6a0))
* **review:** the review window keeps the request as the list had it last, so a request pushed and then withdrawn is not fetched again, and the fetch of a stack has the tests of its failure ([2bd2173](https://github.com/develar/branch-deck/commit/2bd21739363211eb993ca2614efd066b0788499c))
* **rewrite:** the engine refuses a park of a branch a robot holds, as the menus do, so the table never says parked while the robot lands it ([39287e3](https://github.com/develar/branch-deck/commit/39287e37697a599bd4c7e70c81721e34029c4c0e))
* **safe-push:** Stop Waiting and the actions of a lost start come on the left of the Safe Push button, so the button stays under the pointer that pressed it ([6f41e4e](https://github.com/develar/branch-deck/commit/6f41e4e4351305629af6f99370d6585e72136850))
* **safe-push:** the slot of a lost start keeps its one button, disabled and not dimmed, its reason its description, so the focus and the keys of the row stay as a start turns lost ([58a5e4f](https://github.com/develar/branch-deck/commit/58a5e4f256cf39d3e120dec7ce7faf2c17c48abe))
* **session:** a hide of the Landed island on the view of a session that knew no lease of its slot asks again on the view of the lease read, and lease_read_again says no sync of a rewrite ([aad3e37](https://github.com/develar/branch-deck/commit/aad3e37556a58f147ba4dd63884b2068fac49108))
* **session:** a run of a session writes the files of the lease only under the lease its session opened under, and a run whose slot holds another lease syncs nothing and the session opens anew ([aab3d1a](https://github.com/develar/branch-deck/commit/aab3d1ababd2cf23102e20cc446da1822b14a2af))
* **session:** a session opened while the epoch of its slot could not be told opens anew once the slot reads a lease, so its syncs write under that lease ([b7c518e](https://github.com/develar/branch-deck/commit/b7c518ee2ef384c9dc9eeb825717a8d8a6286d9f))
* **session:** a stamp of a new lease during a run opens the session anew once the run ended, the stores that hold a row by its branch forget it, and a rewrite asked on the rows of the lease before is refused ([da8184b](https://github.com/develar/branch-deck/commit/da8184bfca676fe1e0abd0e7d7472b5685fd9dfe))
* **session:** an intent of a session that knew no lease of its slot is refused as lease_read_again, and the refusal opens the session anew under the lease read at once ([c71f3ae](https://github.com/develar/branch-deck/commit/c71f3ae94cab03479ed6d7e7e48959647d0cd623))
* **session:** every file of the lease of a slot has one writer that writes under the guard of its caller, so a run across a return and a new lease records no landed state into the new lease either ([012d45b](https://github.com/develar/branch-deck/commit/012d45b626b84325c07769246fac484b357c4415))
* **session:** the lease refusal of a run is its own outcome, a stamp that found the lease first keeps its waiter, and a session of an unknown lease writes nothing of one ([a58b98d](https://github.com/develar/branch-deck/commit/a58b98da63484f5c9c6e07d26338087dd62c2d27))
* **session:** the session marks a run synced only under the lease it began under, every file a lease leaves in the git directory of its slot is forgotten at its end, and row-store keys on what identifies a row ([734aa33](https://github.com/develar/branch-deck/commit/734aa335705c3382f6f0e1fa3a7512ef8cf6fb30))
* **session:** what git tells of the services comes with the rows of a sync, so the first push of a branch in a repository on no service shows with its row and moves no status from under the pointer ([b1f9846](https://github.com/develar/branch-deck/commit/b1f984688b9ceec26082aa86f1314165ce4aa0ba))
* **settings:** a config file has one writer for every spelling of its repository, a companion's side goes through the companion's writer, and a save still running at the close of Settings is told as progress ([d8d47f4](https://github.com/develar/branch-deck/commit/d8d47f46e940cfa70e9fdced6e85af264aa6faf8))
* **settings:** one writer per git config file runs the writes of a repository in order, a write of a page applies newest first by its number, the close sends its edit at once, and the main window tells a save the close could not finish ([2f74eb4](https://github.com/develar/branch-deck/commit/2f74eb4a1ecb2d0dc06d09bcac2adca13e2ff765))
* **settings:** the edit queued behind a write that threw is written ([34fcdcf](https://github.com/develar/branch-deck/commit/34fcdcfdb34b3a39696a99b5cdcdc555b69e1428))
* **status:** a press of the details of a chip ends with its cancel too, and a test presses in the robot card and leaves for the chip with the button down ([6eafdb8](https://github.com/develar/branch-deck/commit/6eafdb88a15dfdb2a37181bb74759436defaa178))
* **status:** the details of a chip hold still while the pointer is in them, so a Safe Push pressed in the robot card stays under the pointer as Stop Waiting comes in its row ([628d3f9](https://github.com/develar/branch-deck/commit/628d3f9eda69b4a1f21f29aa6704a9bdc8d7dee7))
* **sync:** the mark of a sync is read in the git directory any .git names, a submodule and a separate git directory too, and the file of a prefix is named by its hash and holds it, so a prefix of any length is marked ([be17368](https://github.com/develar/branch-deck/commit/be17368637364ddf2a8e69066e8adda3131d6dc2))
* **tests:** the companion test compares canonical paths on both sides, and a killed child brd of a test takes its git processes with it ([f244650](https://github.com/develar/branch-deck/commit/f244650bafd3b7db9d5f96a6350112691850e518))
* **tests:** the slot root of the reclaim disk test is in the form the pool writes, and the takeover refusal test expects no refusal where the chain of its process is cut ([2b4b57a](https://github.com/develar/branch-deck/commit/2b4b57a6448f947745fdaa85893fcfee30271154))
* **test:** the process budget of a bd update that reads both sides of the generated files names the guard of its lease ([15b447e](https://github.com/develar/branch-deck/commit/15b447e19c225e0701139bc7699f89188ffdeb5d))
* **update:** a file taken from onto in a round the user dropped as empty is named to generate again ([7e58ab2](https://github.com/develar/branch-deck/commit/7e58ab21a0a1029a71e92195e1f8b17c4d12733f)), closes [#229](https://github.com/develar/branch-deck/issues/229)
* **update:** a file that differs from its blob only by the clean filter is no blocked path ([77c6bc4](https://github.com/develar/branch-deck/commit/77c6bc458622bea3289c1e7026e8e557f60a160b)), closes [#230](https://github.com/develar/branch-deck/issues/230)
* **update:** a file that holds its blob as it is blocks nothing only where git keeps such bytes, and the probe of the preview is tested ([135b980](https://github.com/develar/branch-deck/commit/135b9803e2ccc4f38675e81131fc707f0e2b16c8)), closes [#230](https://github.com/develar/branch-deck/issues/230)
* **update:** a generated file is never resolved by words: its conflict opens a round, and the finish names the generated files both sides changed in verify.regenerate ([bc35a0c](https://github.com/develar/branch-deck/commit/bc35a0c703b5e05661f99e6f2ffb248341bd2ab6)), closes [#229](https://github.com/develar/branch-deck/issues/229)
* **update:** the old crlf attribute converts as text does, the probe of the preview answers only under the attribute sources it hashed under, and the commit of a worktree is what add stages beside ident ([dd8bc53](https://github.com/develar/branch-deck/commit/dd8bc53f22d180cb6c32e263e42b475c6b7d4373)), closes [#230](https://github.com/develar/branch-deck/issues/230)
* **update:** the probe of the preview watches core.attributesFile and the system file of attributes, and a file under a tracked .gitattributes the working tree lacks blocks ([e519b16](https://github.com/develar/branch-deck/commit/e519b16f84d537fa1934b3a03652216cdf205fe0)), closes [#230](https://github.com/develar/branch-deck/issues/230)
* **update:** verify.regenerate takes the update's side as it replayed, so a commit dropped as landed names nothing and a file one side deleted is named ([67a4409](https://github.com/develar/branch-deck/commit/67a44090d213eafd2587771a6f6c9de2dbc9cb2e)), closes [#229](https://github.com/develar/branch-deck/issues/229)
* **watch:** a look that finds the repository gone closes its sessions and syncs nothing, a stamp that went away asks no sync, and the cross-process fixture drops its runtime before its repository, so its teardown takes 1 s instead of 25 to 66 ([c9144fd](https://github.com/develar/branch-deck/commit/c9144fdc7ce32eaf5d37aa613caf90a246c6add2))
* **watch:** a repository counts as gone only when two looks in a row find its git directory missing, and another error of its stat keeps the sessions, so a volume away for a moment closes no window ([877b28a](https://github.com/develar/branch-deck/commit/877b28a6a18ed46aee9cd55c4c857e65cf77c9ac))
* **watch:** a watch is a hint and a look every 2 s is the guarantee, so a window shows another process's operations and syncs for a stamp under an overloaded fseventsd, and an event of any name of the directory wakes ([fd61e49](https://github.com/develar/branch-deck/commit/fd61e49207aeff50f9cb8a18722f846d65d8021c))
* **watch:** dir_watch::watch_from takes the first look before it starts the watcher, so no watcher of the helper opens the window of the start again, and the journal told at a look and app_events_test wait at a deadline ([99e414f](https://github.com/develar/branch-deck/commit/99e414f64423a9fccaccd992f8a13a718c4964e3))
* **watch:** the first look of the registry watch comes before its watcher and a focus looks at the journal too, so a change the stream drops at its start and a lost journal event are told within 2 s, and the cross-process harness waits for the looks of the app ([c7d8c67](https://github.com/develar/branch-deck/commit/c7d8c6792c7d7ab0f3267fe03076f523f31601df))


### Performance Improvements

* **lease:** each thread of a disk walk reads every directory into one buffer of its own, not a new 128 KiB buffer per directory ([adced41](https://github.com/develar/branch-deck/commit/adced41f90dd2e244916009b1159c10ca5dcf606))

## [1.13.0](https://github.com/develar/branch-deck/compare/v1.12.0...v1.13.0) (2026-11-14)


### Features

* **diff:** a declaration the index says moved whole is a move between files in another layout too, and the owner in front of its uses follows the move ([58d9f9b](https://github.com/develar/branch-deck/commit/58d9f9b549720aeb3e0f9f49da10f6fe2cb03fca))
* **diff:** an answer of the index is kept when accio says it is final, and a question asked again asks only the pairs the clock cut ([8f5cae5](https://github.com/develar/branch-deck/commit/8f5cae5fac8e501b21da519ab26d7490598df820))
* **host:** the full suites, the E2E runs and clippy of this repository are heavy runs of the host ([2337888](https://github.com/develar/branch-deck/commit/2337888a263fb3af57a145d31f112ea2bd06dc85))
* **host:** the heavy runs of a host run one at a time, by heavy of [host] or --heavy ([39f21bb](https://github.com/develar/branch-deck/commit/39f21bb44ac223a7e7002eef474b652c2eb3fb43))
* **review-requests:** what each waiting request leaves to read is read ahead ([e9c5079](https://github.com/develar/branch-deck/commit/e9c5079cf5e3da156fac26cef1c778f10ab3d059))
* **review:** a declaration that moved is folded where the index says its order is free, and the diff names such a move ([0042436](https://github.com/develar/branch-deck/commit/00424363439821ebc7517e5983d97f5872f0a967))
* **review:** Approve N Pull Requests of a stack approves every layer on the head the window shows, skipping those approved on it and refusing a moved layer with the layers above it ([35ae944](https://github.com/develar/branch-deck/commit/35ae9447d576878be3a3711989b48e4f47dbdcdd))
* **review:** Approve of a layer says when Patronus counts it: once the layer goes into master, the bottom for its own Safe Push alone ([3c2dfb1](https://github.com/develar/branch-deck/commit/3c2dfb1ab7adbd0904d23ac26e1c14fefbc6a8f5))
* **review:** Review Stack reviews a stack of requests in one window ([c4f9158](https://github.com/develar/branch-deck/commit/c4f9158fbb86ae6dcaeaa57345dd4d625f4cc759))
* **review:** the modules of a review are those accio reads in the build files of the head and the base ([0baa4eb](https://github.com/develar/branch-deck/commit/0baa4ebabe92b253cc7e6a4f0fb2613196882d02))
* **review:** what a range leaves to read, in the window, the stack and brd ([8223e69](https://github.com/develar/branch-deck/commit/8223e69b6cd453b741ac0b456c365f9572ed3408))
* **specs:** a test link and a target name a file of psi-syntax as psi-syntax:crates/&lt;crate&gt;/&lt;path&gt;, read at the revision of Cargo.lock ([cc1c2b1](https://github.com/develar/branch-deck/commit/cc1c2b196aa792b0788bd422902a7c3ed6808b78))
* **symbols:** a tsconfig's path aliases come with its extends chain, read by js_syntax::tsconfig ([1308883](https://github.com/develar/branch-deck/commit/1308883c2733353540ed8c7d6e37508aed9315d1))


### Bug Fixes

* **bd:** every push reads the hold of the view of the branch as it is, and the page gets no landing of the view at all ([cfdb490](https://github.com/develar/branch-deck/commit/cfdb49097a0823c6bbfc7023f9b7cf53ac34d626))
* **bd:** one function makes the view of the robots, the table and the remote branches as they are, also while it is derived ([27ae3b1](https://github.com/develar/branch-deck/commit/27ae3b1ef5df8a18876a5a127d78301b11df31a1))
* **bd:** the page reads what landed, the count of a Safe Push and the rest of a whole stack of Rust's answer of the table as it is ([c17dd2d](https://github.com/develar/branch-deck/commit/c17dd2dfac36139370d11662b4708eabf57666c4))
* **bd:** the stack branch is held of the table and the robots as they are, and nothing only Rust reads goes on the wire ([bc5c3ff](https://github.com/develar/branch-deck/commit/bc5c3ff80052635680f5a462cc36635e89ff7da6))
* **branch-view:** an item of a column that a commit resizes in the rendering update of a report is measured at once, no ResizeObserver loop in WebKit ([8881728](https://github.com/develar/branch-deck/commit/88817280d828437ec57df7d7cc3de9e8adf2bde6))
* **diff:** a block the render of the measured heights resized is rendered at once and observed again from the next frame ([b690d15](https://github.com/develar/branch-deck/commit/b690d15e8959463cbfc26f7107f45c2b62c29e4c))
* **diff:** a stored diff is keyed by the summaries its scopes are read from too ([e8316f8](https://github.com/develar/branch-deck/commit/e8316f81e611a9675e534eb37494cdd3b0dda535))
* **diff:** the blocks the comparison cut out of one change of formatting are read as one ([788ac8b](https://github.com/develar/branch-deck/commit/788ac8bbfbe036e5e369f12a73df6dbf5aaaff91))
* **diff:** the height of a view in the scroller of its parent lays out nothing again, and the reads of the rows above wait for them ([0fc6f35](https://github.com/develar/branch-deck/commit/0fc6f35ef941871f1edfe34540b6699fae4622c6))
* **diff:** the map of the files observes the sizes of its track and the view once, not on every layout of the diffs ([7c4d787](https://github.com/develar/branch-deck/commit/7c4d787c3895f5310db1ba0656c56f6009528af5))
* **diff:** the selection put back as the focus returns to the diffs only at offsets its nodes still have ([2f2119a](https://github.com/develar/branch-deck/commit/2f2119ad4e04dbb3ef99c4bbd691f45536bccb27))
* **e2e:** scrollDiffsTo never scrolls past a target painted meanwhile, and leaves it in view ([1a8a625](https://github.com/develar/branch-deck/commit/1a8a625a7933101002b0a1dbed90979bc4fdc213))
* **host:** a commit with heavy refuses before the start on an older agent, SIGTERM cancels a run, heavy_timeout never runs locally ([e24ad53](https://github.com/develar/branch-deck/commit/e24ad531f5f61b1e17fd1d8a5abd02a894216f56))
* **ide:** a subscription brd refused reaches the page as its error, the end of a mirror subscribes the page again, and the copy of the contract answers a viewOpen of the held view ([72e4f1b](https://github.com/develar/branch-deck/commit/72e4f1b1ce742f9003c3d7fbf08c624279bc6d4d))
* **ide:** a subscription that joined a view of the frame whose subscribe failed subscribes anew ([7807619](https://github.com/develar/branch-deck/commit/7807619837a855a303395e693697ab7000dc8757))
* **lease:** the return of a slot takes the mark of a sync out first, so a takeover that fails after it leaves none ([402e8bb](https://github.com/develar/branch-deck/commit/402e8bb013c0c37bb79eb5863cc3a40100b29996))
* **page:** a delivery of observeSize ends at the next task or frame and lets go only what the update would skip; a cycle is ten frames in a row, a loop of ours an error ([7b22482](https://github.com/develar/branch-deck/commit/7b2248244a195b4e68551fd000776ef3bfa722b4))
* **page:** a single ResizeObserver loop is a warning of the log and a repeated one an error, checked in WebKit with the loop attributed in the test ([a3e515e](https://github.com/develar/branch-deck/commit/a3e515e0beaf08c36e1ad3a90f301f35223edefc))
* **page:** an element a change resizes in the rendering update of its report leaves the observer at once, and is measured in the next task ([5866f52](https://github.com/develar/branch-deck/commit/5866f52dc800f4e15524979dee51abb0f2da0021))
* **page:** an element its observers let go in one commit counts once toward a cycle of observeSize ([05629e5](https://github.com/develar/branch-deck/commit/05629e58fe55090d7944a20dd47b2e8481e4abda))
* **page:** every error of the page reaches the log of the app, and a test fails on a console.error it does not declare ([fa7c0c2](https://github.com/develar/branch-deck/commit/fa7c0c2fb1fd614a2ff71b110f724e7d90906b6d))
* **page:** every ResizeObserver of the page is made by observeSize, which lets an element a change resized in its report go, and logs a cycle ([a6ae324](https://github.com/develar/branch-deck/commit/a6ae3245b9ba37e50bac6c6e19a9a37a08838b0a))
* **patronus:** a content git fails to tell fails the derivation, a landing holds only the branch as it landed it, and a frame keeps the answers of its table, asked again by the first derivation ([0fae678](https://github.com/develar/branch-deck/commit/0fae678f64f44e50f0593b19dd2e10c85ed806a3))
* **policy:** a merged robot lands only the commits it took, so new commits under its name are new work, also before a remote status ([5ec7f87](https://github.com/develar/branch-deck/commit/5ec7f87b011d43c4025bf28f28e3f61967974e45))
* **policy:** a view of another table leaves its branch and whole stack pending, and the whole stack reads what is left of it of the table as it is ([e160fc6](https://github.com/develar/branch-deck/commit/e160fc65b69f9016dbb75ebfed9762410a953566))
* **policy:** the step names a robot of an earlier state, which the preview keeps with its dot, and a view of an older table lands no commit added since ([1b4e72e](https://github.com/develar/branch-deck/commit/1b4e72eaba91319e09f3f726828f8da37bee9c69))
* **processes:** a kill on Unix ends a tree from the bottom up, so no stopped process outlives its parent and macOS sends no SIGHUP to the caller ([51996f0](https://github.com/develar/branch-deck/commit/51996f074d6fcbd9b3bcdede40242b8cbc3156ee))
* **processes:** on Windows the job of a child allows no breakaway, so what git starts through its sh ends with the kill ([6e259f7](https://github.com/develar/branch-deck/commit/6e259f76f577b4561b94388c7ac2eed31f844037))
* **pull-requests:** Copied keeps the width of Copy Pull Request Link, so the details of the chip stay open under the pointer ([7326f39](https://github.com/develar/branch-deck/commit/7326f39f6ce02cd9afc339718aaeadc4b43027aa))
* **push:** a file counts once toward the push size limit, by what it adds to the remote's version ([a0e4ed9](https://github.com/develar/branch-deck/commit/a0e4ed905a59d932295093dea5a25f0a16ba63ee))
* **review-requests:** a label the diff proves wrong is its own warning chip, a stack sums each count in its unit, and the stack column says what each layer leaves to read ([8577de4](https://github.com/develar/branch-deck/commit/8577de41999b31ca702cfe72291f92cc8be2b3f7))
* **review-requests:** a narrow row gives way in its established order again, the meta first, then the title, then the labels ([3073b39](https://github.com/develar/branch-deck/commit/3073b39c29fa42085aaf2e1318fa9699ac38f5a3))
* **review-requests:** a row's meta with no room for its number is hidden whole, never a bare "#" ([4f427ed](https://github.com/develar/branch-deck/commit/4f427ed1e8c847c33488623db1a887fa40e6e0c2))
* **review:** a body changed in a rename no index proved says the rename, not that its body changed ([3d758e5](https://github.com/develar/branch-deck/commit/3d758e558fd3761d59818f980ce15a771e66f480))
* **review:** a declaration renamed where no index proved it is one unit renamed from its old name, not a new one beside a removed one ([0ee4bba](https://github.com/develar/branch-deck/commit/0ee4bbad996fa8976dcd945242e5844893c66ab4))
* **review:** a layer into the branch below says Patronus starts a Safe Push only from a pull request into master ([bf6fc9f](https://github.com/develar/branch-deck/commit/bf6fc9f2efbdead4b36b18d0ed0018068497f3e2))
* **review:** a plan told again with its modules folds the wiring of a large step where it stands now, and keeps the reader's folds ([4f050c4](https://github.com/develar/branch-deck/commit/4f050c4aa90fe7301c8a2a0f393fdaddd1b8f519))
* **review:** a rename waits only for an index of its repository, and a reading without one is final ([e74018f](https://github.com/develar/branch-deck/commit/e74018fccacd2852e9e27c16fd37d9039c4ab019))
* **review:** All Changes of a stack offers Approve N Pull Requests alone, a moved head is refused by what the window fetched with Fetch Again, and a layer counts its files once read ([907be6e](https://github.com/develar/branch-deck/commit/907be6e74824f206e2c5890aa821d4ed6d5b69d6))
* **review:** the author's word is flagged only by changes of the files the reading proves ([030cb53](https://github.com/develar/branch-deck/commit/030cb5302781df29dbdb499aeea95d7eae297d1b))
* **review:** the row of a declaration renamed says the rename once, its note only the sites ([9adabfb](https://github.com/develar/branch-deck/commit/9adabfb2277ad634db539325b821882ac8a44301))
* **review:** what enters a new module is read from the files that resolve it ([b4e6367](https://github.com/develar/branch-deck/commit/b4e6367bbaffff4d1960db844cf917dfac887496))
* **session:** a failed run without inputs is not repeated on every focus, and a lease that goes back takes the mark of a sync with it ([6947ea5](https://github.com/develar/branch-deck/commit/6947ea5261e66a574263966d31683212e252a134))
* **session:** a focus and a stamp read one predicate of a session that syncs of itself, which knows of brd sync ([22864dc](https://github.com/develar/branch-deck/commit/22864dc8545bc197225a9adec49c0d9e1866f623))
* **session:** a focus syncs nothing before the first sync of a repository, which is the user's ([588da89](https://github.com/develar/branch-deck/commit/588da89571208c6e1a731ec013e82a8a565496e9))
* **session:** a slot leased again under a window opens its session anew in a new epoch, the page forgets the rows of the lease before, and the mirror of brd mcp moves to the new view ([cef855e](https://github.com/develar/branch-deck/commit/cef855e788439522e9f410467bcbb06a1b420f60))
* **session:** a submodule and a separate git directory are no slot, an entry written while its epoch is read stays, and the parse of a pool is kept by its bytes ([d6f0e35](https://github.com/develar/branch-deck/commit/d6f0e350d21f469a0b098ad780d15b1df4df8eb4))
* **session:** an epoch of a worktree that cannot be read forgets nothing, and a state of a later build still tells it ([f493c7a](https://github.com/develar/branch-deck/commit/f493c7a7bd5a32357a6c80da5a9687d5ee21c5b2))
* **session:** the mark of a sync is a file per prefix, last-sync-read takes a ternary for a read, and the e2e of a repository synced before holds its open sync ([6c00fcb](https://github.com/develar/branch-deck/commit/6c00fcb6b8068f5fce762f5b011ece4528b7d353))
* **session:** the page reads whether the session syncs of itself from its view, and the mark of a sync names its prefix ([2828a8b](https://github.com/develar/branch-deck/commit/2828a8b8fe74b5da88511713e860c49ee9ea3a08))
* **session:** what the app keeps of a slot of a lease pool by its path is of the lease the slot holds ([dc1ae34](https://github.com/develar/branch-deck/commit/dc1ae34715b95763fa3aa921b9b1c80a4f87d062))
* **settings:** an edit back to the value shown during a write is written, a write that threw lets the field write again, and a close waits for its saves at most 3 s ([e438320](https://github.com/develar/branch-deck/commit/e4383205b30a3304fc2aa8d0e6b3fb4b4052358c))
* **settings:** an edit saved while the write of a field runs is written after it, and the prefix of every repository saves when the window closes ([0003404](https://github.com/develar/branch-deck/commit/0003404eb62f7f5e5c5a48132e6859e898bc05b3))
* **settings:** one change of a field is one write, also when the window closes as the write of its blur answers ([a37840d](https://github.com/develar/branch-deck/commit/a37840d85d8e75f44e8fbe5b998bf0cbad03b798))
* **specs:** cargo metadata of spec-links runs without colour, so CI's CARGO_TERM_COLOR=always no longer hides its error ([91bb4af](https://github.com/develar/branch-deck/commit/91bb4af30bd8ab072e9354b7267ad12ab97770a5))
* **ui:** a toast keeps its content at its own height in a box the root clips, so stacking toasts make no ResizeObserver loop ([8e8e3a9](https://github.com/develar/branch-deck/commit/8e8e3a9448ae2c5d9714bf46a7f1c4959ab5ccda))
* **ui:** every label that says Copied in place holds the width of its words, in one WidestLabel ([40ea807](https://github.com/develar/branch-deck/commit/40ea80775c5d9293d0b1bd5342cfe13a0d8c2a13))
* **ui:** the toast of Base UI sets its height in the next frame, not with a flushSync in the delivery of its observers ([cedec5b](https://github.com/develar/branch-deck/commit/cedec5b217f7b51e3dad1324e97970ad8d3ad9fb))


### Performance Improvements

* **host:** a wait for a host slot keeps one watch of the lend table, not one per look ([1cc993e](https://github.com/develar/branch-deck/commit/1cc993ee35909c209237bb7003a9aec0c78275d9))
* **review:** the usages and the moves of a review plan are asked beside the modules, as soon as git read the plan ([6ee880a](https://github.com/develar/branch-deck/commit/6ee880a431abe02143de7b37fec280e5ae1078cd))

## [1.12.0](https://github.com/develar/branch-deck/compare/v1.11.0...v1.12.0) (2026-11-13)


### Features

* **review-requests:** a chain of requests is one stack in Your Turn, each with its labels ([64ad68e](https://github.com/develar/branch-deck/commit/64ad68e4d793587c58a52f1555ebf4fbe6450238))


### Bug Fixes

* **app:** a window whose page fails says so and logs why, instead of a blank canvas ([fcbe8e6](https://github.com/develar/branch-deck/commit/fcbe8e6403f55bcc56b102de12ac2d86097d71c9))
* **e2e:** the Air spec syncs a view by one helper, so jscpd finds no copy ([da20db9](https://github.com/develar/branch-deck/commit/da20db97c3bc9f6aa3ce515a4bbdd492fa59d75a))
* **host:** a run keeps every byte of the stdout of its command, and the cut of a line longer than 64 KiB adds no line end ([2fbecf3](https://github.com/develar/branch-deck/commit/2fbecf3daf8a78a2dfafcfa82029a36e3e9410c9))
* **ide:** the views of a frame share its one view of Air, and a change of the prefix moves the mirror to the session of the new prefix ([6229d9d](https://github.com/develar/branch-deck/commit/6229d9d8b670b57e3104a3cdcbf9bf28d3541e13))

## [1.11.0](https://github.com/develar/branch-deck/compare/v1.10.0...v1.11.0) (2026-11-13)


### Features

* **diff:** a renamed local is quiet where nothing but quiet lines changed between its places, a move is told by a line that stands once, and brd counts the marks of real commits ([d7c2ea3](https://github.com/develar/branch-deck/commit/d7c2ea3b70afc4dcc8626ef23bc1ad4b304175da))
* **ide:** a Safe Push that fails while the IDE shows another tab is a notification of the IDE whose action shows its branch, and the page in the IDE offers no folder dialog ([7f34fe8](https://github.com/develar/branch-deck/commit/7f34fe8e0a83d602a1ac2f820964a022fc724caf))
* **ide:** Settings in the IDE offers no install of brd or of the app file of IntelliJ IDEA, which the desktop app installs ([4a578db](https://github.com/develar/branch-deck/commit/4a578dbf6723244b4fca21fbbef127a953ed32e2))
* **ide:** the badge, the progress, the notifications and the close of a window of the page go through brd, and the actions of the title of the tool window are tools only for the app ([dfa550d](https://github.com/develar/branch-deck/commit/dfa550d12685668f455c2bfdb9add9a6ec31f539))
* **ide:** the copy of the contract follows the page entry of air-ide on 127.0.0.1, and the app file shows Sync, the command palette and Settings in the title of the tool window ([145bf7c](https://github.com/develar/branch-deck/commit/145bf7c86a92d6073b98f315c903319e8fdbd440))
* **ide:** the main view in the IDE shows the Git roots of its project as its repositories, and brd remembers the root picked last for those roots ([19e2626](https://github.com/develar/branch-deck/commit/19e2626de1e0ad9d19a15fb78b14577e13bd74be))
* **review:** a fact of the review plan shows when its query answered, and the read ahead yields to a window ([30ffbed](https://github.com/develar/branch-deck/commit/30ffbed61146d06857b4cdaec86d6dcee2d869ab))


### Bug Fixes

* **diff:** a merge of three texts whose deadline ran out reaches no store ([65249e4](https://github.com/develar/branch-deck/commit/65249e450d2b09113999df64c0e39f90a1baebfa))
* **diff:** a renamed local is quiet only where nothing else of its member changed, a name declared by other code is another thing, and a move holds a third of edited lines ([46df4fa](https://github.com/develar/branch-deck/commit/46df4faab82c4d54a29ba7a74825858a99068873))
* **diff:** a renamed local is quiet only with the heads of its types unchanged and never by one statement of a function without a member, and a selection stays through the answers that come after it ([25dcdef](https://github.com/develar/branch-deck/commit/25dcdeffeaca738afc4263a656ca5c93998b5c2b))
* **diff:** a scan compares without the deadlines of the views, and a diff whose lines ran out of time reaches no store ([f5943d9](https://github.com/develar/branch-deck/commit/f5943d9bb363234df5783b1963c2c46d61f68a93))
* **diff:** the diffs stored before the quiet locals met the diffs no time cut short are made again ([d2e6385](https://github.com/develar/branch-deck/commit/d2e6385a0babcefb51e58ea793aac30d4a104884))
* **diff:** the end of a question of the index that gave way does not end the question that took its place ([ae53e55](https://github.com/develar/branch-deck/commit/ae53e550fa885d2ccdc5a0a77c0aff63b84e6d3a))
* **diff:** the scopes and the blocks of the imports alone are read at the lines of the diff under a lone carriage return ([99e1c31](https://github.com/develar/branch-deck/commit/99e1c31f8570d353ab8f205ea4a5b4a63a455740))
* **e2e:** stacked branches read the toast of a push once its execute answered, not within 5 s of the click ([e657af7](https://github.com/develar/branch-deck/commit/e657af78b2d530c07d2aa1af2ccc669a3aac9b89))
* **ide:** the canvas of the page in the IDE is the background of its place and darker than the cards in the dark theme too ([ae6e72b](https://github.com/develar/branch-deck/commit/ae6e72ba89b14fe56fbc40b0e3fa82f2efbba93f))
* **review:** a plan reads the cut that accio names, so an answer a bound on files read stopped is kept ([beb7223](https://github.com/develar/branch-deck/commit/beb7223fed2605cc1835f3fd00ba9cdf044515ec))
* **review:** a plan reads the same text of a blob from git and from the object cache, and the word diff of the brief has no time limit ([ce9d6c1](https://github.com/develar/branch-deck/commit/ce9d6c1d1607ba38d6fb61aa38e1cb595c1bb2e1))
* **review:** a plan whose module entries accio's budget cut short is not kept, so a plan a loaded machine read is asked again ([236d2fd](https://github.com/develar/branch-deck/commit/236d2fd989e1bd956a51c5a140d99157781b49d0))
* **tools:** an action of a CLI shows running in every window, Settings shows its paths under ~, and Tools is one list with one sign-in per server ([5e47b99](https://github.com/develar/branch-deck/commit/5e47b9947596146dfd6f03d04560855a46ac258c))

## [1.10.0](https://github.com/develar/branch-deck/compare/v1.9.0...v1.10.0) (2026-11-12)


### Features

* **bd:** brd suggest weighs a conventional scope by its spread over the range, so a scope of most of the commits names an area, not a branch ([ff3280e](https://github.com/develar/branch-deck/commit/ff3280ebeda4dbf72cbc925fbc6c80b42fae9694))
* **diff:** the diffs of a subject say which lines moved between two of its files and which names one file declares and others use, and ask the index whether such a rename is one at every use ([b650458](https://github.com/develar/branch-deck/commit/b6504589dd3313d2590ace9b7a82ea05ed815ead))
* **diff:** the views name a rename once, at its declaration, and draw its name in a mark of its own at every site, never as a change ([b489a3b](https://github.com/develar/branch-deck/commit/b489a3b65968031a874a464cc4f9113bfb03823f))
* **diff:** the views word what the files of a subject say of each other: a move between two files names the other file at both ends and shows it, a name another file declares is named where it is used, and a rename says what the index proved ([05f9828](https://github.com/develar/branch-deck/commit/05f98283b2ba3e98f1532fa8a1783e9f28cef240))
* **ide:** brd mcp hosts app-api for an IDE with Air: MCP with x-air-app over stdio, the commands by name, the mirrors of the views, the windows as views, and the corpus of the app link run against it ([2bf09c5](https://github.com/develar/branch-deck/commit/2bf09c5536ac9d4564c9970fb4d348a87af2c794))
* **ide:** Settings → Tools installs Branch Deck in IntelliJ IDEA: the app file of the IDE for this binary with its icons, and Remove deletes them ([ad9c8f4](https://github.com/develar/branch-deck/commit/ad9c8f4cee4e508e6bef86408d3fa2e4902ff84c))
* **ide:** the mirror of a view holds the version of the session, set last in each change, and an emit of the page through brd mcp is an event of the views ([2a53396](https://github.com/develar/branch-deck/commit/2a53396117d41c907ee3ea3844bedbda1468bc7d))
* **ide:** the page runs in a view of the IDE: the Air build, a shim of Tauri over x-air-app, the mirror back into patches of the session and the theme of the IDE ([5785130](https://github.com/develar/branch-deck/commit/578513011822f5a17eee895dfc800aed3ccabe39))
* **lease:** the keeper cleans a host slot that waited idle since its last run ([3a619e3](https://github.com/develar/branch-deck/commit/3a619e39019fe5deb94bd838e5ad0695c31f224e))
* **review:** the step of a concern says what the change does to the declaration of its name: "Add probe", "Change the parameters of open" ([64c491b](https://github.com/develar/branch-deck/commit/64c491b2f3310933b94e61c5887a250d2f9bfb60))
* **settings:** two processes on one app data directory keep each other's settings: a save merges what its process changed into the file under a lock, and a change the other saved reaches every window ([e8c6526](https://github.com/develar/branch-deck/commit/e8c6526f6cfdd2dc3fb565a4407cd7162f27e489))


### Bug Fixes

* **diff:** a place a note names in another file is shown once, Back from a declaration returns to the site of its note, and the note at a declaration counts the places of the whole change ([ec2dc55](https://github.com/develar/branch-deck/commit/ec2dc55c5e6b8f99a525bb68929180ca7c850025))
* **diff:** a use on a line that only moved proves no rename, and an answer of the index that its query cut short is asked for again ([85432bc](https://github.com/develar/branch-deck/commit/85432bc355c23efa3e35469a0bd9c1635a793a07))
* **diff:** the diffs of a subject wait for no index, which the window asks of the subject it shows, and the pass over a subject adds labels alone ([9694b4d](https://github.com/develar/branch-deck/commit/9694b4d0b668d57709e29d7e1e83d14644cff149))

## [1.9.0](https://github.com/develar/branch-deck/compare/v1.8.0...v1.9.0) (2026-11-11)


### Features

* **bd:** an open menu doesn't move, and Request Review… stands in its place from the first view on GitHub ([79e5279](https://github.com/develar/branch-deck/commit/79e5279a941d8d449d3a81306c20db402b4ed728))
* **bd:** the branch menu keeps the places of its starts and its pull request while the first answers come ([36e34a8](https://github.com/develar/branch-deck/commit/36e34a87e39697a0ce5ed8ef0608a652230db33e))
* **diff:** a diff marks the lines that changed in their formatting or their comments alone, and names the line the reading of each block starts at ([82cfe0f](https://github.com/develar/branch-deck/commit/82cfe0fe83bd36117922276bcd1da52d3cbb5329))
* **diff:** a diff names the lines that moved within a file, read once where they stand now, and the review plan calls a moved declaration Moved ([d5732bd](https://github.com/develar/branch-deck/commit/d5732bdf9235e9329bb64226fdef784e1b429f38))
* **diff:** a diff names the names a change renamed within a file and the lines that changed in such a name alone, proven for a local of its body and a label until measured ([802ba80](https://github.com/develar/branch-deck/commit/802ba80a945f93711d4c2a6b292d0e1aab250bf7))
* **diff:** the views show the lines that changed in their formatting or their comments alone, and N and P pass what needs no reading ([a22c421](https://github.com/develar/branch-deck/commit/a22c4218a50f0d3f9955adc0960f0703877fe68a))
* **diff:** the views show the lines that moved within a file once, where they stand now, with a note at each end that shows the other ([15b3b4d](https://github.com/develar/branch-deck/commit/15b3b4d8ee93e26c552aa5735765f5cddb2011ef))
* **navigation:** the names of many places of a file are answered from one parse, each with what declares it, its uses, their sites and the clashes of another name ([ebd8655](https://github.com/develar/branch-deck/commit/ebd8655b76c36f50d6986fc3140e4ad8b41901ba))


### Bug Fixes

* **bd:** Request Review… without an open pull request says that Create Pull Request… asks for a review as it opens one ([382ee89](https://github.com/develar/branch-deck/commit/382ee89a81365f256bec0b935548959f41a7b284))
* **clients:** the test of a read that timed out stops its clock once the request reached the fake ([877307f](https://github.com/develar/branch-deck/commit/877307f819c36aa17cad8c5225e6349976ec5edd))
* **disk:** the test of the disk report waits until the event log holds its files before it measures them ([80219ce](https://github.com/develar/branch-deck/commit/80219cea0b8a80e84621ee6ef8c8bc28114cfb7d))
* **e2e:** a queued push to master presses Enter once the start of its popover has the focus ([fb0cd94](https://github.com/develar/branch-deck/commit/fb0cd945704d90c734972a5baf7fb33729275116))
* **e2e:** the column tests read the restart of a failed robot once Patronus told why it failed ([c56ab46](https://github.com/develar/branch-deck/commit/c56ab4666c890923c1d71b0047ad5abc2f538e77))
* **e2e:** the footer of the pull request dialog is measured once the code owner Patronus names is a chip of it ([27e6a15](https://github.com/develar/branch-deck/commit/27e6a15fb78c9c40191140743f61bd583c56a645))
* **e2e:** the Landing view's sentences of the history are read once its statistics answered ([1386bea](https://github.com/develar/branch-deck/commit/1386bea195c97a41fa904759fdb87c431ea435d5))
* **e2e:** the retarget before a comment start is asserted once GitHub has both writes, without a limit of its own ([0da8574](https://github.com/develar/branch-deck/commit/0da8574df573eb38bd4d5241b35f367bfe7c5960))
* **e2e:** the step of a branch whose approvals count in the pull request of its whole stack is read once its facts came ([63a0099](https://github.com/develar/branch-deck/commit/63a00994b96949054e8186cef448a01ae04b59bc))
* **e2e:** the tests of the Patronus chip hover it once every step of the rows came ([a98bdee](https://github.com/develar/branch-deck/commit/a98bdee316d9356d43a2ad5e0be35e498edc0e00))
* **files:** a short directory of the Files tree starts at its icon, never by the counts, and every path cut from its start is one component ([e5767ab](https://github.com/develar/branch-deck/commit/e5767ab0340995a04ce63798372e1fc3f756cd86))
* **navigation:** a name is bound as its language binds it: one variable per name in a def and a function, a local before a member, a type and a named argument of no variable ([9a36054](https://github.com/develar/branch-deck/commit/9a36054e8473c429ec551d7080aea6061b8e2714))
* **navigation:** a name is bound where the compiler binds it: a pattern variable where its test matched, a resource in its block, a parameter of a constructor in its initializers, and a parameter an annotation names says so ([4eb86c4](https://github.com/develar/branch-deck/commit/4eb86c45d477ad5fe347105403f80dfeb618b18f))
* **review:** ⌘F pressed before the diffs of a review came opens the find as they come, also from the frame of the review ([9967d41](https://github.com/develar/branch-deck/commit/9967d412bd085417706f83d11dd6e15b883f5eb3))

## [1.8.0](https://github.com/develar/branch-deck/compare/v1.7.1...v1.8.0) (2026-11-11)


### Features

* **diff:** Inline is the default layout of every diff, its rows found, scrolled and selected whole ([108f71a](https://github.com/develar/branch-deck/commit/108f71ac8a07ceacc2bbe1e751c7755cf50cbcb2))
* **review-plan:** whitespace of a file of a grammar is told by the tokens of its parse, a space inside a string is real work ([00c796b](https://github.com/develar/branch-deck/commit/00c796bb76f949b5dec1f7105c2787f5ff5cfdb2))


### Bug Fixes

* **bd:** Activity shows an entry the page recorded once, whichever of its record and a read answers first ([ac607f8](https://github.com/develar/branch-deck/commit/ac607f8d5219501a9fab97046296e5eb47d9288a))
* **diff:** Inline pairs only the lines one row shows whole, and the old line of a row is found, copied and navigated where the row shows it ([cdf50a4](https://github.com/develar/branch-deck/commit/cdf50a4f9b744f126cc0e99777d5e0e51914b420))
* **diff:** the menu of the code opens by a key on the name at the selection, and by the pointer only on the name under it ([13f6320](https://github.com/develar/branch-deck/commit/13f63200f903862d2534017922466d4d7f1a2dbc))
* **diff:** the number of a changed line reads on the colour of its line ([3e916d7](https://github.com/develar/branch-deck/commit/3e916d75fe4c7d885dc7aa6ee5f0477723cc3727))
* **e2e:** a menu is opened once the session answered the facts of its first sync, and a submenu only by openSubmenu ([f38e1d6](https://github.com/develar/branch-deck/commit/f38e1d6ae14f0c6775bf969896cade154872cae3))
* **e2e:** a move of the session clock waits for the state it brings, and the waits of a sync and of the step facts have no limit of their own ([140fa8f](https://github.com/develar/branch-deck/commit/140fa8f6605181ee74612bc22b1042022c175bd5))
* **e2e:** the menus after the first sync wait for its step facts by waitForStepFacts, the helper that waited for them already ([3d2b9ca](https://github.com/develar/branch-deck/commit/3d2b9ca425e76dfc37287a7fc4c76a64bc09f32a))
* **e2e:** the result of an Update Project is read once the update answered, not within 5 s of its start ([1a551b0](https://github.com/develar/branch-deck/commit/1a551b05fb0d8628417361f8e16274954bfe7c03))
* **e2e:** two moves queued behind the lock are checked once both answered, not within 5 s of the release ([2b10fdc](https://github.com/develar/branch-deck/commit/2b10fdc07f0e9548c2e01a9e55dd5242c24d9d63))
* **navigation:** the usages of an accio that answers lines are each mark of a line ([eb1bafb](https://github.com/develar/branch-deck/commit/eb1bafbb7a8e7a33942161f0b0073893bacb9bfc))
* **processes:** a kill waits until each thread of a stopped process has stopped, so the ssh a git forked meanwhile is found ([a6b6cdb](https://github.com/develar/branch-deck/commit/a6b6cdb3d7dc1fe1409d090f40d427c5d8c3a1cd))
* **review:** a place shown before the diffs mount waits for them, so a link of the overview followed early selects its name ([04459af](https://github.com/develar/branch-deck/commit/04459afa9c736c8e26351c7b04842a8f13981530))
* **review:** a stop at the first card of a group shows the heading of the group whole, an opening goes wholly above the view ([adb673b](https://github.com/develar/branch-deck/commit/adb673bbe9a9d854b267dd15ef8efe2c567c53ed))

## [1.7.1](https://github.com/develar/branch-deck/compare/v1.7.0...v1.7.1) (2026-11-11)


### Bug Fixes

* **bd:** a menu keeps an open submenu when a group comes above it, its groups known by their items, not their place ([3ff7c7b](https://github.com/develar/branch-deck/commit/3ff7c7b07d43895da54b28be081ee7b21ba0572c))
* **bd:** a submenu whose trigger moved from under a still pointer stays open until the pointer moves ([52e12ce](https://github.com/develar/branch-deck/commit/52e12ce8238f7191566a399ba9a5a3ba42cae864))
* **e2e:** the toast of an unstack held behind the first sync is checked once the rows of its sync show ([fbef324](https://github.com/develar/branch-deck/commit/fbef32409b78d650b048c99310af5f78d381519d))
* **lease:** a get that waits for the shrink or the eviction of another goes on once the volume has its minimum ([a37154c](https://github.com/develar/branch-deck/commit/a37154cc651a095aa7459eb1b8a7cb0de8e71c27))
* **lease:** the shrink and the eviction stop within the delete of a slot once the volume has their target, and a wait says its progress ([5e408b2](https://github.com/develar/branch-deck/commit/5e408b222fec2c736cc165b3fbacff87e7a1c4db))

## [1.7.0](https://github.com/develar/branch-deck/compare/v1.6.0...v1.7.0) (2026-11-10)


### Features

* **air:** Start in Air asks each running IDE for its hosts, and the instance file names only its socket ([4ada4b7](https://github.com/develar/branch-deck/commit/4ada4b74579d0a4d47c23f8f2d39ff09b7aca7c4))
* **review-plan:** an API form writes each type as the source does and marks what the change did to each parameter ([2828a8d](https://github.com/develar/branch-deck/commit/2828a8d9a4433773a52217469e909f998658caed))
* **review:** a part of a file says which part it is and its own lines, a fold names the changes it hides ([f7b144c](https://github.com/develar/branch-deck/commit/f7b144c623495949f405c80859b14b4e332e8c77))
* **review:** the diffs of a review scroll past their end, so J, K, N, P and a row bring any section to the top ([1d445bb](https://github.com/develar/branch-deck/commit/1d445bbc8d3a9f945c1a10e7f078d77ff7b38efd))
* **review:** the title bar of the review shows the robot that lands the branch, Open Pull Request names its number ([eae6bfd](https://github.com/develar/branch-deck/commit/eae6bfd75e7eabb49c5f8bc92f9a7400771d5870))


### Bug Fixes

* **bd:** a lane keeps its width across the border of a row, the robot's line as wide in the branch row as on the rail ([ee6e5f3](https://github.com/develar/branch-deck/commit/ee6e5f3f47bb1c6239bd2fccedc09d5e96eb747e))
* **bd:** a robot past its usual time says the minutes after the hour, "1h 36m · usually ~1h 14m" ([a34a566](https://github.com/develar/branch-deck/commit/a34a5663038992a3f035240d48f118c66b3daf1c))
* **bd:** a tooltip enabled with the pointer resting on its trigger opens after the delay of its hover ([342c8a8](https://github.com/develar/branch-deck/commit/342c8a8a590fb1855a2d5c130ab93b455974d8ae))
* **bd:** each menu of a branch memoizes its own selector, so two menus of one branch never blank the window ([2577e61](https://github.com/develar/branch-deck/commit/2577e61b75c24c6476ff5ae2294c597bf77c6b8c))
* **bd:** the line of a running robot starts at the ring of its node, its dots and a failing robot in its colour ([7e4d3d2](https://github.com/develar/branch-deck/commit/7e4d3d28c975f034af2fce77d3e783e98f465de3))
* **bd:** the pointer back over a trigger opens its popup after the delay of its hover, also once the closed popup went ([c554ac5](https://github.com/develar/branch-deck/commit/c554ac5dc847bef83513f0948a8ce57dfea0d570))
* **e2e:** a long test is split into tests of a few starts, or costs no start that is not its subject ([8b2e9bb](https://github.com/develar/branch-deck/commit/8b2e9bb0b9cfd122c07b5e7ccb00e37028c8bfbd))
* **e2e:** a push to master asserts each landing at its answer, its open toast, and waits for a held push without 5 s ([bc718bb](https://github.com/develar/branch-deck/commit/bc718bb437b49738739d2f9de3f895947cd21bb9))
* **e2e:** a push to master waits for the answer of its landing, not 5 s of polling the remote ([6ad52fc](https://github.com/develar/branch-deck/commit/6ad52fc2ff8447a680c58965f3a576166f9edec7))
* **e2e:** a pushed toast is checked once the push answered, and the Your Turn card once a focus past the answer asked ([2106954](https://github.com/develar/branch-deck/commit/210695438a575d5ded8cc126f44c2faaeb3adda7))
* **e2e:** a review test waits for the plan of the new head and for a closed card, not its exit, and two long ones are split ([b7a1707](https://github.com/develar/branch-deck/commit/b7a1707c2a9d238cf8ddbda698eaa9028226f3f0))
* **e2e:** a review window opens on the answers of its plan and its diffs, not on a 5 s look at its first file ([93f1059](https://github.com/develar/branch-deck/commit/93f1059ee9d3860a9631fc22d8a74b6126bf5c44))
* **e2e:** a test asserts a closed popup by its state and ends its exit, never waits for the exit by time ([37a4816](https://github.com/develar/branch-deck/commit/37a481607a6a1ded47a9992d8ad932ffdfefaa51))
* **e2e:** a test reads what an operation wrote once after its answer, and waits for a held request by its arrival ([ba55d82](https://github.com/develar/branch-deck/commit/ba55d826bb1fa5537deaf5ed33240c4e5db31730))
* **e2e:** a toast or a row after an operation is checked once the operation answered ([17eaa5d](https://github.com/develar/branch-deck/commit/17eaa5d072177676f30fe1499df559fcceec6f17))
* **e2e:** the exit guard answers a removal assertion that finds nothing in its one look ([80620f6](https://github.com/develar/branch-deck/commit/80620f64f677a1b3dc076c0e5e71ccae3410d718))
* **e2e:** the parts of a split test share their setup, so the clone check finds none ([3f678e4](https://github.com/develar/branch-deck/commit/3f678e454284349e4736a2885c0d02cadac54a68))
* **e2e:** the renders of a sync are counted once the session answered the facts of the first sync ([9088bb7](https://github.com/develar/branch-deck/commit/9088bb723fc8ade8cb0551865a5c5cc9b5c841ed))
* **e2e:** the test of the menu of the row the palette listed last asserts the close of the palette by its state ([dcb1b0c](https://github.com/develar/branch-deck/commit/dcb1b0c9e8f0bac33b9e15f4639fe8378f66ce83))
* **e2e:** the two tests of the tallest settings window open it in one beforeEach, so the page answers stay at their pins ([1fe7dbe](https://github.com/develar/branch-deck/commit/1fe7dbec21031836022c3a299c308da63975a6ce))
* **e2e:** the wait for a sync and for the search of a conflict fix is the test's, and a check after a reword waits for its answer ([3a80b7f](https://github.com/develar/branch-deck/commit/3a80b7f323891c670206badeb33211f4bb7aff68))
* **host:** only a run and a hello hash the client's binary, and the process tests get a handshake deadline no run reaches ([874b546](https://github.com/develar/branch-deck/commit/874b5468735040118ee77c987b029d29bd636138))
* **lease:** a get records its holder on Windows, a reclaim names a lease without one ([8873906](https://github.com/develar/branch-deck/commit/88739065b63df982357b464e45ff6edaf2f3db76)), closes [#204](https://github.com/develar/branch-deck/issues/204)
* **processes:** a kill ends the processes its child started, a git's ssh on Unix too ([7988d11](https://github.com/develar/branch-deck/commit/7988d11ecbd43c9d7de6ca3bed6045f4924c1420))
* **processes:** a kill on Unix stops the tree pass by pass until a scan finds nothing new, and says what it misses ([4bb8aad](https://github.com/develar/branch-deck/commit/4bb8aad3075bb6b3fb589504d5cd030b85eaa8ce))
* **review:** commit titles keep their prefix apart, symbols follow the source, a name shows in its own section ([2bf8797](https://github.com/develar/branch-deck/commit/2bf87971a6731b47fe6e06dff2dfece263ecc7ba))
* **review:** the bar names Other changes and a group after the steps alone, a fold names a group without its count ([5a08fbb](https://github.com/develar/branch-deck/commit/5a08fbb6412dd84efe3edc561d82e7d76cacb0d8))
* **review:** the brief reads specs by their format, a test link from its spec's directory ([cc7c3f9](https://github.com/develar/branch-deck/commit/cc7c3f97e83a62d6204e2afaf4e9c71d1f43e9ed))
* **review:** the counts of a group mark the lines its read files hide, as the counts of a file do ([76dc32e](https://github.com/develar/branch-deck/commit/76dc32e4d8ffea753ab4ec2a8bf6adfa965d935e))
* **review:** the focus of the tree follows the selection, the first J goes on from the overview ([e49fb4a](https://github.com/develar/branch-deck/commit/e49fb4aa916add80ada2a0154d1d2c803a39ffa8))
* **review:** the rows of the Shape share their columns, the folders of a module in words ([2b0f261](https://github.com/develar/branch-deck/commit/2b0f2615c01201a2d4eb193ab6d1fdeb1d87cb5d))
* **review:** the scrollbar of a long line takes a strip of its own below the rows, never the lower half of the last row ([205bdd1](https://github.com/develar/branch-deck/commit/205bdd1d2bf0d7b217f4135541f71f6b46e6c8e4))
* **review:** the Shape counts the lines as git does, "+204 −6" as `git diff --stat` ([9f80036](https://github.com/develar/branch-deck/commit/9f8003644bdbe2ad65d86c4509e4e38246aab7f8))
* **specs:** spec-links lists the tracked files through the executor and runs openspec without a console window ([934504e](https://github.com/develar/branch-deck/commit/934504e91bfdfd0175c5433f843b9ce840c25c4d))
* **specs:** the target of the process tree is its file in sync-utils ([d187996](https://github.com/develar/branch-deck/commit/d1879961ef02d69e7042fe9539ad4dea06e5cd33))
* **sync:** a copy of an older resolve by words is checked once, kept with its note upgraded where its bytes hold ([e59cbee](https://github.com/develar/branch-deck/commit/e59cbeef2350801984a1a7fc4461cbc21fb27fe9))
* **text-diff:** a merge again with its result may conflict as in git, and a resolve that leaves nothing is the empty file ([c961efd](https://github.com/develar/branch-deck/commit/c961efda7ee32cc1cb89d8489e50705bfbc05c58))
* **text-diff:** the empty line after a final line end pairs only with its like, so a file counts the lines git counts ([9797a41](https://github.com/develar/branch-deck/commit/9797a417b5ab567c73f062fa68d912135b7f88d4))
* **text-diff:** the merge pairs the empty line after a final line end only with that of the base, so the conflicts at the end of a file are git's ([7eff899](https://github.com/develar/branch-deck/commit/7eff8990bb04162045cccf5c3fdb65334617c3ab))
* **text-diff:** the resolve by words takes the default policy alone, and a last line without an end pairs only with its like ([7766200](https://github.com/develar/branch-deck/commit/77662006473587a28d670f7751f7db8239fb3eaa))

## [1.6.0](https://github.com/develar/branch-deck/compare/v1.5.1...v1.6.0) (2026-11-09)


### Features

* **review:** each group of a large step opens above its first card ([80c5ca8](https://github.com/develar/branch-deck/commit/80c5ca8bc539c30c7b42d3f9c2d15e4977589e06))
* **review:** the brief reads the specs and the changes of OpenSpec ([86e22ad](https://github.com/develar/branch-deck/commit/86e22adb9aa8eb3ee2cc08792117525274cec424))
* **review:** the group of a new module names what enters it and reads from there ([1005c26](https://github.com/develar/branch-deck/commit/1005c26d33798bac19112393827aeffa06ad1f0f))


### Bug Fixes

* **e2e:** Disk Usage holds the reports of the hosts instead of slowing the walk with 80,000 files ([58287c2](https://github.com/develar/branch-deck/commit/58287c2d0d18b61279db6f51cce9c7cf4b9b51a3))
* **e2e:** the index of a declaration outside the review answers the columns of its name, as accio does ([0fdab39](https://github.com/develar/branch-deck/commit/0fdab39162aa4cf805053b9500dc4047765ae918))
* **e2e:** the snapshots of a commit body wait for the body Rust read ([e3e202c](https://github.com/develar/branch-deck/commit/e3e202c338c40cfee9b5b2eebaebd748c1035703))
* **e2e:** the toast of a review request is asserted after the answer of its request ([1fb6691](https://github.com/develar/branch-deck/commit/1fb66914f9a550c260f96af61a54925c92d5f584))
* **host:** the spec names the author of the commit of a working tree as the code writes it, bd-host ([0c73a00](https://github.com/develar/branch-deck/commit/0c73a008dea595a3b72305cbfd612828025d693e))
* **host:** the spec of brd-host is in the OpenSpec format ([5c46b68](https://github.com/develar/branch-deck/commit/5c46b68f8348ac8d296bb5ce7afa0f5da6052860))
* **navigation:** a declaration and a usage outside the review are where accio says, never a word guessed on the line ([eda5bdc](https://github.com/develar/branch-deck/commit/eda5bdca22849be514cc3c8d78877c4e8b441d61))
* **review:** a review stays at the file on screen by its path while the files of its chip lack it ([4a3dce9](https://github.com/develar/branch-deck/commit/4a3dce9d62e1c5065097f2597264ef0376cdb619))
* **review:** a segment of the whole stack pressed before the window holds its view opens its branch ([e0293a7](https://github.com/develar/branch-deck/commit/e0293a7aa52d7c826f00fbe62202172db18d8940))
* **review:** the read ahead of a review answers once it ended ([43e99dc](https://github.com/develar/branch-deck/commit/43e99dcd69d79ff6aa488aa61788de43ef55f6d9))
* **specs:** convert.mjs closes a code span at a run of as many backticks as opened it, as CommonMark does ([bb60b9e](https://github.com/develar/branch-deck/commit/bb60b9e86d4093c632bd4eb6f2db4e217a61b29f))
* **specs:** convert.mjs counts a fenced block as one token, its backticks no code span ([96f8ce7](https://github.com/develar/branch-deck/commit/96f8ce7885c72bbcab465695de2f08ea60c87c6c))
* **specs:** convert.mjs reads a code span of two backticks as one token ([9d4259e](https://github.com/develar/branch-deck/commit/9d4259e120ad61726a1294791a96499a32edf0f6))
* **specs:** convert.mjs takes two old groups of one title as one group ([86c3a0e](https://github.com/develar/branch-deck/commit/86c3a0e77b458215955aa93ad5151721fee39d6e))

## [1.5.1](https://github.com/develar/branch-deck/compare/v1.5.0...v1.5.1) (2026-11-09)


### Bug Fixes

* **cache:** the object cache's environments are psi-syntax's lmdb-env, with accio's fixes ([9e37f67](https://github.com/develar/branch-deck/commit/9e37f67cfd1ef2c1cb1cd45348f72f38fe73f6be))
* **fs-walk:** the stubs of Linux and Windows pass clippy's missing_const_for_fn ([24b50f6](https://github.com/develar/branch-deck/commit/24b50f6cb5b7f09ef44eb05b2174b54d65910010))
* **lease-pool:** removal_error passes clippy's missing_const_for_fn on Linux and Windows ([30770ca](https://github.com/develar/branch-deck/commit/30770caf3bc519c533082ec575e56c63b09f855e))
* **review:** the fold of a new spec in the contract says it is new and how many requirements it has ([2695e0f](https://github.com/develar/branch-deck/commit/2695e0f4de58910be6b21678691fc826ef7c2748))
* **review:** the opening of a step names a long list by its first names, the rest on a click ([7af4428](https://github.com/develar/branch-deck/commit/7af4428bf1ba4dfec3193586cfa73c4a1120f5be))
* **review:** the review window reads no plan before its sync says the plan is on ([ea487a5](https://github.com/develar/branch-deck/commit/ea487a5657f3967acbd6516847866817b7f81310))

## [1.5.0](https://github.com/develar/branch-deck/compare/v1.4.0...v1.5.0) (2026-11-09)


### Features

* **bd:** brd workspace says whether an agent opens the pull request after the pick ([41175d0](https://github.com/develar/branch-deck/commit/41175d0ce1112a7f92359738559bc0e0d335b682))
* **bd:** the agent rule of the pull request follows the route into master ([22a7244](https://github.com/develar/branch-deck/commit/22a72442de3ae13f4a62758fa4f7e566cb6c5271))
* **code-symbols:** Go to Declaration and Find Usages of Rust on rust-analyzer's tree ([dbc7b4b](https://github.com/develar/branch-deck/commit/dbc7b4b21f36a21ced99a38ec70e706b2cf5eb32))
* **code-symbols:** Go to Declaration and Find Usages of TypeScript and JavaScript on js-syntax ([fa97733](https://github.com/develar/branch-deck/commit/fa977337a03e012e9024231df11437c8395e05f1))
* **code-symbols:** the highlighting of Rust on rust-analyzer's tokens, tree-sitter-rust gone ([b1b9991](https://github.com/develar/branch-deck/commit/b1b9991b74434a032abc795ff3149c116a436e30))
* **code-symbols:** the highlighting of TypeScript and JavaScript on js-syntax, tree-sitter gone ([1e24d0a](https://github.com/develar/branch-deck/commit/1e24d0acb536deaa5fc6e92884f9c1759041950e))
* **code-symbols:** the summary of Rust on rust-analyzer's parser ([76ba2c2](https://github.com/develar/branch-deck/commit/76ba2c2a52b70580676bb899c68d91cee6b41214))
* **code-symbols:** TypeScript and JavaScript summaries on js-syntax, in the dialect of the extension ([b485a3d](https://github.com/develar/branch-deck/commit/b485a3db465344f2b7f6cd9063b46301ef30f185))
* **review:** a large step reads as its contract, its modules and its wiring ([ca955a6](https://github.com/develar/branch-deck/commit/ca955a67aa13d134ff3af04785c9867f3345634d))
* **review:** a widening is no break, the forms show their reach ([90ddd00](https://github.com/develar/branch-deck/commit/90ddd001339d9e89e07243ee647ab82beb495bf8))
* **review:** the bar above the diffs says the group of the reader and its part seen ([671fbf1](https://github.com/develar/branch-deck/commit/671fbf12ed1fe59be65a18bde616bc80c4e0826c))
* **review:** the contract of a large step folds under the line of its sections ([b831206](https://github.com/develar/branch-deck/commit/b831206983371e160f7907db5d02f3da6c2c4b37))
* **review:** the description of a pull request is its Markdown, tables included ([05cd3f5](https://github.com/develar/branch-deck/commit/05cd3f55146a3fee9de4ba11306e8812111104dc))
* **review:** the map names what each module registers in the platform ([a4a4e4d](https://github.com/develar/branch-deck/commit/a4a4e4d074e215ac10770fe538d54728220febe5))
* **review:** the map quotes the texts of the UI a change adds, changes or removes ([6b9438b](https://github.com/develar/branch-deck/commit/6b9438be68dcb10ebe971f41bf6464e7a0ab8bc3))
* **review:** the map says the verdict on the API once, a new module counts its declarations ([64f0da9](https://github.com/develar/branch-deck/commit/64f0da9f6743c6ee51baf6f09d7e91868648334b))
* **review:** the overview of a pull request is its description and its shape ([f7c03c3](https://github.com/develar/branch-deck/commit/f7c03c31f89c52c92417420a76405218b868e975))
* **review:** the overview opens on the map of the change ([0d2222a](https://github.com/develar/branch-deck/commit/0d2222a902d1a5c46401ed272608653148bb7ec3))
* **review:** the plan names the modules of a change and what each newly uses ([1249aae](https://github.com/develar/branch-deck/commit/1249aae44bade4b3bcca5bb9e6ebd9c15646eb45))
* **review:** the plan names the texts of the UI a change adds ([a6f5851](https://github.com/develar/branch-deck/commit/a6f5851c4f5f9f779121b30b5deb24df1b433500))
* **review:** the plan names what a change registers in the platform ([9400c87](https://github.com/develar/branch-deck/commit/9400c87f419dbf1a03251dc77468a8889520d302))
* **review:** the tree reads a large step by its groups ([5e5480d](https://github.com/develar/branch-deck/commit/5e5480d918126cbf2e0adef2962e63a7a699cb89))
* **review:** why accio did not answer is one line above the map ([fe46ee3](https://github.com/develar/branch-deck/commit/fe46ee3cf10ea0a7191efc18cd3bfd8d26dcacd8))
* **settings:** one scope model for the git config, pages by subject, a larger window ([2ecb126](https://github.com/develar/branch-deck/commit/2ecb12629b2adf61b539585c76576ce05a5c6c92))


### Bug Fixes

* **review:** a JSON list of the module names a change adds is its wiring ([e170609](https://github.com/develar/branch-deck/commit/e170609ac30504aed014ac9d5afe031dacf4023f))
* **review:** the code and the tests of a module share its folders, its resources apart ([674ec37](https://github.com/develar/branch-deck/commit/674ec3723c425991695bf6037b1e98aa315a3fcb))
* **review:** the contents leave the uses of modules to the map, a new file counts its last lines ([c929a88](https://github.com/develar/branch-deck/commit/c929a88f4fadfc4413a702c0b69db7a6e16b3083))
* **review:** the folders of a module are below the packages of each of its source directories ([bfb4959](https://github.com/develar/branch-deck/commit/bfb4959589c5444ef67b98f61f92829eafd2db02))
* **review:** the folders of a module start below the packages its files share ([4f68ae1](https://github.com/develar/branch-deck/commit/4f68ae1f2ac9a56c2f46a88dff41743cc96f69a1))
* **review:** the line of the selected step starts under its row, never across its chevron ([aa756a9](https://github.com/develar/branch-deck/commit/aa756a9dfd9fc727c0df9adb3b03bd510fa783db))
* **review:** the modules of a review plan are those of the head it reviews ([bb996b1](https://github.com/develar/branch-deck/commit/bb996b13ae2dd931e49c40da195da4f46b07d817))
* **review:** What Changes quotes the changed sentences, never front matter, tables as rows ([57baeef](https://github.com/develar/branch-deck/commit/57baeef5e7d3616168d0169ba48673e771ef7ae2))
* **settings:** the window closes again after its close request ([a8942a7](https://github.com/develar/branch-deck/commit/a8942a77189984331075e69086907681b218b29b))

## [1.4.0](https://github.com/develar/branch-deck/compare/v1.3.0...v1.4.0) (2026-11-08)


### Features

* **repository:** group linked repositories in project selector ([0b4ccfd](https://github.com/develar/branch-deck/commit/0b4ccfd623aeee23fdcfa62cb9a71e365995e954))
* **review:** filter review files by owner chip ([8ff67b3](https://github.com/develar/branch-deck/commit/8ff67b32971870e8f5a68b0408d7cdc8d62805cd))
* **symbols:** read Bazel files as Starlark ([905dec0](https://github.com/develar/branch-deck/commit/905dec0346888ee2c478d00b1236c8a3f44735e5))

## [1.3.0](https://github.com/develar/branch-deck/compare/v1.2.0...v1.3.0) (2026-11-08)


### Features

* **app:** declare what lands before a branch from its row, and the status of the companions ([1f4b7a9](https://github.com/develar/branch-deck/commit/1f4b7a958a5493f5f77aa0efaeef94f43378e97b))
* **bd:** a pick refuses a prefix whose parent is the baseline ([73bc8fd](https://github.com/develar/branch-deck/commit/73bc8fdf2a27723b888784cb6903135d1fb37782))
* **brd:** a need of a branch of a companion repository ([43b9c30](https://github.com/develar/branch-deck/commit/43b9c30da9d52ae43b2dcd6eea7c7c7a1b9bd72e))
* **brd:** declare what lands before a branch ([31705b6](https://github.com/develar/branch-deck/commit/31705b6c8f9abfd25383ba34c70347242a51d271))
* **brd:** name a declared need after the sync, on every route ([7c029c3](https://github.com/develar/branch-deck/commit/7c029c35c27e43ac87fbfc01a81dfeae17cdf10f))
* **brd:** refuse a start that lands out of the declared order ([1d7715c](https://github.com/develar/branch-deck/commit/1d7715ca55330f82c258f4b6eeb6bb3b02da6d5c))
* **host:** the keeper frees idle host slots below leaseMinFree ([e46debc](https://github.com/develar/branch-deck/commit/e46debc53ed2024f3fcd1edc068bde58de7f0518))
* **review:** a review opened again after a rewrite finds its plan read ahead ([f0ebb0a](https://github.com/develar/branch-deck/commit/f0ebb0ad1b238ca82c70031648d2f38211463cfe))
* **review:** read ahead only the 4 branches reviewed last in a repository ([dcaddc1](https://github.com/develar/branch-deck/commit/dcaddc13addde4981e7f62fef2c6d92c8416ece7))
* stream the disk report and measure only what changed ([c8b71a9](https://github.com/develar/branch-deck/commit/c8b71a93ddf576ab41a09db9a877eac0b39d7e3b))
* **symbols:** a declaration carries the column its name starts at ([b001bca](https://github.com/develar/branch-deck/commit/b001bca52511e1b454d0b17cea2a158497caccfb))
* **symbols:** Bazel's BUILD and .bzl files are highlighted as the Bazel plugin colours them ([b0b900a](https://github.com/develar/branch-deck/commit/b0b900a686d342c137c0ff7eff6eccdcf144ca06))


### Bug Fixes

* **e2e:** hold the blob texts of the review plan before its window opens ([2973f69](https://github.com/develar/branch-deck/commit/2973f695fb2da99d0fd640916ecf2187e85ee317))
* **e2e:** the divider of Split says it is dragged, and its test presses a point the rows have stopped moving ([dc9393e](https://github.com/develar/branch-deck/commit/dc9393eb6b9b839f15fcdf932cd2c7c680df7d3e))
* **landing:** serialize pushes into master ([a5ddaa7](https://github.com/develar/branch-deck/commit/a5ddaa70ef1260e7f18d5ebc2dd136c6ff0ecff9))
* **lease:** widen a read-only directory the delete walk goes into ([922456c](https://github.com/develar/branch-deck/commit/922456c956ff5c1708f03e56a24f3b2fcf32be6c))
* **operations:** let a Safe Push pressed during a sync start at once ([028cbe9](https://github.com/develar/branch-deck/commit/028cbe932ac2f38ed531eec203b960904757bfa1))
* **review:** add long title review fixture ([73eef98](https://github.com/develar/branch-deck/commit/73eef9829cadc1c5a6ac3fbad29dcf689540934c))
* **review:** dim conventional prefixes in step titles ([154fb83](https://github.com/develar/branch-deck/commit/154fb834e59b854d4c45df4595936f164f845c9f))
* **review:** let review history handle empty diff history ([19a0e7b](https://github.com/develar/branch-deck/commit/19a0e7bb5ac85c98d3526ab2cc169b54e686788b))
* **review:** show whole titles in the review tree ([766ee49](https://github.com/develar/branch-deck/commit/766ee490d173a851f44a3a3281612c3e7c22f60a))
* **symbol:** handle unknown accio kinds ([41a0aa5](https://github.com/develar/branch-deck/commit/41a0aa52094c1198dd2aa7cae84febc5a4e23a8c))
* **symbol:** query usages by declaration place ([500c1c1](https://github.com/develar/branch-deck/commit/500c1c1f85316b0146c9c16fd98ce1d1affbdd93))
* **symbols:** a jump inside the review lands on the name, not on the first word of its line ([02ba992](https://github.com/develar/branch-deck/commit/02ba992b30d282c89305095157db6908c85a690b))
* **symbol:** use the indexed declaration column ([d2d5df9](https://github.com/develar/branch-deck/commit/d2d5df97d1fd6f0188003ccec1287d0d4699b95c))


### Performance Improvements

* **symbol:** one accio process per declaration lookup ([a41ebfc](https://github.com/develar/branch-deck/commit/a41ebfcd135724059550f1b95fdcd477df79560e))

## [1.2.0](https://github.com/develar/branch-deck/compare/v1.1.0...v1.2.0) (2026-11-06)


### Features

* **bd:** present What Changes as a readable history ([8682a7f](https://github.com/develar/branch-deck/commit/8682a7fdb3b793c3d0cff11f31e4b49075c2ebfc))
* **bd:** search review story text ([393b278](https://github.com/develar/branch-deck/commit/393b278f1c97e586934601d3cde6c5115ac4f0da))
* **brd:** a pick refuses a message that the commit rules of the repository reject ([568bac2](https://github.com/develar/branch-deck/commit/568bac2dcc520f7a336733cc4bbdd6a6f74e4137))
* **brd:** brd reword changes the message of an unlanded commit in a lease ([41e4e0a](https://github.com/develar/branch-deck/commit/41e4e0a05370c8b4d7f10c4f3731138a724a5be8))
* **git:** honor commit.gpgsign for branch writes ([7ac4c29](https://github.com/develar/branch-deck/commit/7ac4c297629618f134f8067de908cc11f67180a1))
* **review:** a step is proven by the given tests of the change ([158ce9e](https://github.com/develar/branch-deck/commit/158ce9ee012e66a85e1e163f0b897c54c1a85c38)), closes [#179](https://github.com/develar/branch-deck/issues/179)


### Bug Fixes

* **bd:** the skill lands by the route of the repository, a pick is local ([4fc3d1c](https://github.com/develar/branch-deck/commit/4fc3d1ce2fc8ba5169ce6f6b56001218bc607e3b))
* **brd:** an unknown table of .branchdeck.toml leaves the lease rules in force ([6174533](https://github.com/develar/branch-deck/commit/6174533d46b1e13d2b1fd8429b1f14e9a5e1f199))
* **brd:** the conflict of a lease pick names the brd of the lease once, for both of its commands ([4451bc7](https://github.com/develar/branch-deck/commit/4451bc7683d2203843e8adf99b400503c79fe2f9))
* **ci:** format .branchdeck.toml, move the Patronus fixture to testdata ([3c652cd](https://github.com/develar/branch-deck/commit/3c652cda262e6635734bbb27c95274bf2ee439e5))
* **review:** a commit with a unit of its own starts its step, not a follow-up ([#166](https://github.com/develar/branch-deck/issues/166)) ([3ba220b](https://github.com/develar/branch-deck/commit/3ba220bbee64b2b2301084c91f16a5fcffeb4020))
* **review:** correct overview and file tree ([4cd79a3](https://github.com/develar/branch-deck/commit/4cd79a389e29d02fc75e65b679d37b8d9f6c3b41))
* **sync:** refuse a sync and Update Project on a checked out branch under the prefix ([32d8057](https://github.com/develar/branch-deck/commit/32d8057f0719f77bab1b4e2c36dbfe0f6d5b2f5a))

## [1.1.0](https://github.com/develar/branch-deck/compare/v1.0.0...v1.1.0) (2026-11-06)


### Features

* **bd:** brd lease return counts a picked fixup that brd fold folded as landed ([87ac0f4](https://github.com/develar/branch-deck/commit/87ac0f4ac463b9c372d1e7574c896bfca02b1342))
* **bd:** brd update resolves a rename/rename conflict in a round ([12d54c6](https://github.com/develar/branch-deck/commit/12d54c6d8f3e1d7d4c0fd0bcb3749cc77193e3ad))


### Bug Fixes

* **brd:** keep angle brackets literal ([bccf60d](https://github.com/develar/branch-deck/commit/bccf60dc27c6da1ecd3864e57c71c0cfccfc035c))
* **brd:** resolve autosquash markers after prefixes ([d8695fa](https://github.com/develar/branch-deck/commit/d8695fa879df61b4363459559d868c655e51cc91))
* **brd:** use brd in lease commands ([88fbddb](https://github.com/develar/branch-deck/commit/88fbddba77cbbfceb81033de4bb5115fa7686305))

## [1.0.0](https://github.com/develar/branch-deck/compare/v0.49.0...v1.0.0) (2026-11-06)


### ⚠ BREAKING CHANGES

* **bd:** the agent CLI is brd, the host binary brd-host; bd and bd-host are no longer installed or recognised.

### Features

* **bd:** bd unapply --dry-run, as bd reapply and bd drop have ([81f3b30](https://github.com/develar/branch-deck/commit/81f3b30ffe66566dd256499590fb89dc56b8517a))
* **bd:** one word per sense of a flag, and a flag of another command names that command ([d17a093](https://github.com/develar/branch-deck/commit/d17a093454f4e6277b8c3aaac33b0d18157e869d))
* **bd:** rename the agent CLI to brd and bd-host to brd-host ([5dedc60](https://github.com/develar/branch-deck/commit/5dedc606a7f2f6595d0a2c3ff49a8eff720aba02))
* **stack:** add Stack Together ([515535c](https://github.com/develar/branch-deck/commit/515535cca1ca07883cf9f43e9ec189ac589340b2))


### Bug Fixes

* **bd-host:** one relief per volume and tick, not one per repository ([97ad5f5](https://github.com/develar/branch-deck/commit/97ad5f58718cdd2a62951370c326a846636ceb52))
* **bd:** bd pick --from passes the check of pick_requires_check, as bd lease pick ([2ae6db6](https://github.com/develar/branch-deck/commit/2ae6db6e3642a2e151aca6b473c43285e4d5d0b3))
* **bd:** the skill keeps the agent's plan in the shared checkout ([263e237](https://github.com/develar/branch-deck/commit/263e23772d615f9efacb892458ca03eb4754e1df))

## [0.49.0](https://github.com/develar/branch-deck/compare/v0.48.0...v0.49.0) (2026-11-05)


### Features

* **bd-host:** a host keeps its disk without the app: the keeper frees space below the minimum, `bd-host trim` trims on request ([3e34339](https://github.com/develar/branch-deck/commit/3e34339419fd02ffaf2da6ce4ce128b50b9b0ea1))
* **cli-tools:** teamcity signs in through `auth login --web --json` on every OS, and a youtrack outside Homebrew updates itself ([e34ae1b](https://github.com/develar/branch-deck/commit/e34ae1b92d76ea02df9b94895952979700fdfc8d))
* **code-symbols:** C# on psi-syntax's csharp-syntax, Roslyn's own parser ([90bc04f](https://github.com/develar/branch-deck/commit/90bc04fd62e5da175756be03c2a6aa6bb2107453))
* **review:** a step names the test files of the change that reach it, not the declarations a walk reached ([659de89](https://github.com/develar/branch-deck/commit/659de89cd461183087fccfe7bb3ef3bcbf317b0b))

## [0.48.0](https://github.com/develar/branch-deck/compare/v0.47.0...v0.48.0) (2026-11-04)


### Features

* **lease:** a delete of a target dir keeps its except entries for the cargo rule ([ee5fdb5](https://github.com/develar/branch-deck/commit/ee5fdb5a878c0af449c9434532ed26fb63225d1a))
* **lease:** a return records its time, the order of the free slots of every pool ([948134c](https://github.com/develar/branch-deck/commit/948134c40be8b5b33d43862a53482b5d0a4fb45d))
* **lease:** after the shrink, still below the minimum, a get deletes free slots too ([85387e1](https://github.com/develar/branch-deck/commit/85387e1979bc282129c00e1d4d6a7db679b5177c))
* **lease:** below the minimum free space a get cleans the build output of free slots ([734e0bb](https://github.com/develar/branch-deck/commit/734e0bb444a09738a48886391cf201264e642fb9))


### Bug Fixes

* backend stays the script that formats. ([d859bfe](https://github.com/develar/branch-deck/commit/d859bfedaf80d601ddf902d3e0690b8840e13dec))
* **build:** the compact unwind note of macOS ld is no warning ([810ddec](https://github.com/develar/branch-deck/commit/810ddec066018f3a0979e7cd1bb17ffbb4f96fb4))
* **checks:** lint:backend fails on unformatted code instead of formatting it ([d859bfe](https://github.com/develar/branch-deck/commit/d859bfedaf80d601ddf902d3e0690b8840e13dec))
* **lease:** a minimum past the size of the volume shrinks and evicts no slot ([1fe0322](https://github.com/develar/branch-deck/commit/1fe0322284ad048ad94cd20c813d47db0418c283))
* **lease:** a second delete of a path is reported, never applied ([2b48ad1](https://github.com/develar/branch-deck/commit/2b48ad106eabaf8730bcdf81f0dd38f08df28b40))
* **lease:** on Windows the pool of the repository is one pool of the machine, not two ([54d6a96](https://github.com/develar/branch-deck/commit/54d6a967003154b725569af58a83a0c59390aafd))
* **lease:** the cargo rule of a profile dir with a whitelist prunes the units of its kept dirs ([36ab31b](https://github.com/develar/branch-deck/commit/36ab31b2794b3f62c058a91ad1bcb171a81f007b))
* **lease:** the cargo rule of a target dir finds its kept entries by their exact names ([e33b55b](https://github.com/develar/branch-deck/commit/e33b55b78e77e4335349ce40fba4d7d6ccb999c6))
* **lease:** the eviction keeps the get's next slot, dirty slots and slots never returned ([b031347](https://github.com/develar/branch-deck/commit/b0313470d9494f123d5f1cc48d699577ddb46acb))
* **lease:** the eviction of a get stops at the minimum, without the margin of the shrink ([06bd83e](https://github.com/develar/branch-deck/commit/06bd83e994dcebdfe310e34d80b501cef65da886))
* **lease:** the shrink and the eviction of the gets of a machine take turns under one lock ([1a6ced9](https://github.com/develar/branch-deck/commit/1a6ced90084cc9164fcf2d9891cb9dbb6593d567))
* **lease:** the shrink and the eviction take only the free slots on the volume of the get ([1a78ca2](https://github.com/develar/branch-deck/commit/1a78ca272d0a2f0042a393c3fa27167014d92a97))
* **lease:** the volume of Windows is no const fn for clippy there ([9d839c1](https://github.com/develar/branch-deck/commit/9d839c11b1e7d6c045b5be8758b777dde2e23270))

## [0.47.0](https://github.com/develar/branch-deck/compare/v0.46.0...v0.47.0) (2026-11-03)


### Features

* **review:** the tree shows its warning always, a muted mark only where the reader is ([1830b33](https://github.com/develar/branch-deck/commit/1830b33e78dad35297f2a7ba8139819e6b59365c))
* **review:** what the author left out shows always, a label of its own ([fddf7f1](https://github.com/develar/branch-deck/commit/fddf7f15469e0fd2ae73fa74da1166b395c71170))


### Bug Fixes

* **diff:** the name a reveal waits to select survives the caret of the search it clears ([b3e99de](https://github.com/develar/branch-deck/commit/b3e99deb799c7c9e44c7416e954dce66584d7226))
* **review:** a place accio finds no declaration at is no test and no use, but unknown ([bb216a7](https://github.com/develar/branch-deck/commit/bb216a75dd482b1654a4a481093c034cda80fa43))
* **review:** the menu of a commit's heading stays open as the diffs come, four races of the review tests ([8c13fdc](https://github.com/develar/branch-deck/commit/8c13fdc0c13cddfeab66c29d7d7457062c2ec034))
* **review:** the review of a pull request says its plan is being read, no overview that moves as it comes ([f24108f](https://github.com/develar/branch-deck/commit/f24108fe629852037ea7466a235dfb696b22ca3d))

## [0.46.0](https://github.com/develar/branch-deck/compare/v0.45.0...v0.46.0) (2026-11-03)


### Features

* **bd:** `bd drop` takes a commit and its files out of HEAD for good, instead of a revert that lands both ([5d61bac](https://github.com/develar/branch-deck/commit/5d61bac319994b05ea513467d1897f54959607e6))
* **commit:** Drop Commit… in the menu of commits, with a confirmation at the row and an Undo ([da7abcd](https://github.com/develar/branch-deck/commit/da7abcdd2747490f416b146686ad059ce8099357))
* **fold:** fixups that cancel their target take it out of the history ([0cc5791](https://github.com/develar/branch-deck/commit/0cc579132fd2e1188d5cfd455977adfcbf72dfcf))
* **ui:** one focus token, bd-focus, for every focusable element ([30c2a9b](https://github.com/develar/branch-deck/commit/30c2a9bb582c637838077c02dfaf95dee5815020)), closes [#168](https://github.com/develar/branch-deck/issues/168)


### Bug Fixes

* **code-symbols:** a Java member's reach and overriding by IntelliJ's implicit modifiers ([b849e32](https://github.com/develar/branch-deck/commit/b849e325075ff6441801c8c5edcd94b7454f5f8d))
* **code-symbols:** a Kotlin type past the annotations of a nullable one, an annotation name without backticks ([656b82f](https://github.com/develar/branch-deck/commit/656b82f739515091c51860d0bf9645c7e696c198))
* **operations:** a queued rewrite follows the newest chain of rewrites to HEAD, past one an undo took back ([271ab61](https://github.com/develar/branch-deck/commit/271ab61514fc1c554b3ceceaf46cfce850c65b46))
* **review:** a range whose commits cancel each other out says so and shows its first commit ([ce02cd4](https://github.com/develar/branch-deck/commit/ce02cd4103382f0e780ca6f5c2efaa972fa87c43))
* **review:** code breaks only at its dots and slashes, the punctuation after it stays on its line ([eb2d440](https://github.com/develar/branch-deck/commit/eb2d4407f071bdaf2d87d22a6b7aa56c03ebcba7))
* **review:** Possible Breakage reads as code, its name whole, every line inside the column ([a347bb1](https://github.com/develar/branch-deck/commit/a347bb12bfd0194a691875f803cdc05be94b0a46))
* **review:** the facts of a step a line each, every name its declaration in the code font ([c9aaf4f](https://github.com/develar/branch-deck/commit/c9aaf4fddf7990295b903d334dc7932fa58cbe37))
* **review:** the glue of code holds in WebKit, a name wider than its line breaks between words ([223a830](https://github.com/develar/branch-deck/commit/223a830baf3bfbf14bf86e2fc4e0b70ca08b3eda))
* **review:** the heading of a change in a diff sets its name in the code font, what changed in Inter ([ceed9e1](https://github.com/develar/branch-deck/commit/ceed9e168f604956aca23e2df5c51a1ea28cee53))
* **review:** the tree numbers every step the overview tells, a row of another step says "in step 2" ([b9a0040](https://github.com/develar/branch-deck/commit/b9a004071dd8247d41405f4aa9ee1c938cf5ddc9))
* **unapply:** the drop counts its commits and carries the mapping notes, one check builds every drop ([e8f823c](https://github.com/develar/branch-deck/commit/e8f823cb04a8c5e68302737e316e0d4aa36d6a9e))

## [0.45.0](https://github.com/develar/branch-deck/compare/v0.44.0...v0.45.0) (2026-11-03)


### Features

* **code-symbols:** Go to Declaration and Find Usages of Java from its PSI ([ae6d09b](https://github.com/develar/branch-deck/commit/ae6d09b89fa3c32c2244457d5329e0e368f2faf5))
* **code-symbols:** Java's highlighting from its PSI ([f0d42a6](https://github.com/develar/branch-deck/commit/f0d42a6dd5c1d4f26506b561e1ef1afcb802a1f2))
* **code-symbols:** the summary of a Java file from its PSI ([80b8ed4](https://github.com/develar/branch-deck/commit/80b8ed402ecc3351dcf3a12749464ad050042717))
* **code-symbols:** the summary of a Kotlin file from its PSI ([de056c2](https://github.com/develar/branch-deck/commit/de056c266d3a13abb7fd5b1d8169afb3d79f0d25))
* **review:** the document of a review is one reading column, What Changes in whole paragraphs by word ([3b1f4cb](https://github.com/develar/branch-deck/commit/3b1f4cb432073121763d38250d0b1628de81d7f6))


### Bug Fixes

* **code-symbols:** a Kotlin local outside a function is a local, a function type's parameter binds nothing ([d6a7cce](https://github.com/develar/branch-deck/commit/d6a7ccedf16e447e319180499a86ab8bd9efd8d1))
* **code-symbols:** bounded paths, vararg record components and C-style arrays of the Java summary ([61570cb](https://github.com/develar/branch-deck/commit/61570cbe188536f159e91c643f50808fcd194c5d))
* **code-symbols:** Java's pattern variables and anonymous class arguments by Java's scopes ([ac951db](https://github.com/develar/branch-deck/commit/ac951dbc06d45c76216f995e551ed573afc25ad1))
* **code-symbols:** the scopes of a Kotlin summary are the compiler's, `m!!` names `m` ([6f472c6](https://github.com/develar/branch-deck/commit/6f472c6e33d55ff674028f42959a13a03e8eabec))
* **review:** the contents name a long new API as every list, its first three and the count, the opening names it whole ([e4ec7d9](https://github.com/develar/branch-deck/commit/e4ec7d9edefd12a143814e09ffd744f835793151))


### Performance Improvements

* **code-symbols:** the usages of a Kotlin name answered in one pass over the text ([539a1d2](https://github.com/develar/branch-deck/commit/539a1d2e14911baab0d01cb5ff4b0ab81aa83a57))
* **code-symbols:** the usages of a name answered in one pass over the text ([da35db0](https://github.com/develar/branch-deck/commit/da35db0c59dc87e28e0987badcd1a927517af05c))

## [0.44.0](https://github.com/develar/branch-deck/compare/v0.43.0...v0.44.0) (2026-11-02)


### Features

* **review:** a commit alone is told by the paragraphs of its message that name its code ([fcff565](https://github.com/develar/branch-deck/commit/fcff565a1e0ca2354e935d30b0b12365f1bf34ca))
* **review:** a declaration without a block joins the stop of its block, marked with its step, and a step of no card keeps its opening ([11c2771](https://github.com/develar/branch-deck/commit/11c277181faf2f68987e84c7eaf9937ca9a71f10))
* **review:** Since Your Review shows how the message of a rewritten commit changed, and a commit reworded alone is unread ([fc56f60](https://github.com/develar/branch-deck/commit/fc56f604e7643308647e2da38d434abef4fcfb8b)), closes [#171](https://github.com/develar/branch-deck/issues/171)
* **review:** the heading of a commit reviewed alone carries the mark of its card, as its row would ([a47e969](https://github.com/develar/branch-deck/commit/a47e96934c9885bdb92c25a0f02ea61bd677d33f))


### Bug Fixes

* **branch-table:** the selection bar takes the place of the column heads, so selecting a branch moves no row ([d94997c](https://github.com/develar/branch-deck/commit/d94997cacb1040205f44b6f926a131e0bcdb9713))
* **commit-list:** the line of the selection's actions is always there, so selecting a commit moves no row ([bfb1523](https://github.com/develar/branch-deck/commit/bfb152359581e52a5969ff21702d8da8c7cd295a))
* **commit-list:** the selection's actions sit on the meta line of the lead commit and its form opens below it, so no line above the commits holds a hint ([346899c](https://github.com/develar/branch-deck/commit/346899c25313be702cf7dd2e5121e19a8c99fb15))
* **commit:** a run-in Look closely keeps the list or code written right under its question ([4889d82](https://github.com/develar/branch-deck/commit/4889d82e8d8e297e4d149ae67ab32649635ae1ef))
* **review:** a step of the contents counts the declarations tests reach, and its opening names them ([f5ef78a](https://github.com/develar/branch-deck/commit/f5ef78a3b3d315eb3488535bf99e1a052c6a98c2))
* **review:** the overview and each opening are cards on one canvas of the diffs, so the message never lies on the gap ([29aaf91](https://github.com/develar/branch-deck/commit/29aaf91d5dfbcd193301416f29d8b26beadc5a76))

## [0.43.0](https://github.com/develar/branch-deck/compare/v0.42.0...v0.43.0) (2026-11-02)


### Features

* **bd-host:** `bd-host disk` asks the agents what the lease pools of their hosts hold, the report of `bd lease disk` over the link ([9947626](https://github.com/develar/branch-deck/commit/9947626df5818bf70bae87a752318c917c7aa051))
* **bd:** a pool gives its space back: below the minimum free space a get deletes the free slots past branchdeck.leaseMaxSlots with their Bazel output bases; bd lease trim and bd lease disk ([e95ead3](https://github.com/develar/branch-deck/commit/e95ead35623f297bcdb5f8eec93d2f2c34105cbb))
* **commit:** one commit card for every place a commit is shown ([59bedc6](https://github.com/develar/branch-deck/commit/59bedc6724e7775257c7a6c056698675642733dd))
* **commit:** one commit row for every sidebar, whose subject opens its card on hover, and the "⋯" of a commit at the end of its meta line ([041ae2c](https://github.com/develar/branch-deck/commit/041ae2c071d8d844405b1634bee0bc6d7628c8db))
* **commit:** Rust finds the code of a line of prose, and a card, a preview and the story set one name alike ([d59527a](https://github.com/develar/branch-deck/commit/d59527ae1491f4c27a7c97e90ec1b2f279c91af4))
* **commit:** Rust owns the whole grammar of a commit body ([0dbf651](https://github.com/develar/branch-deck/commit/0dbf6513409c95f6e873ebc6802a95832b15a4e6))
* **commit:** the card of a commit folds its body as the review does, and fades while more is below ([916047a](https://github.com/develar/branch-deck/commit/916047a1c23f98dbc45f8c5e66ab1bab892532e7))
* **diff:** a story opening of measured height above the card of a step, and a prologue before the first ([dbab3ce](https://github.com/develar/branch-deck/commit/dbab3ceef71a83aca37e9f3c2d02ad13e34e5d72))
* **disk:** Disk Usage shows what the lease pools of this Mac and of the bd-host hosts hold, and trims this Mac's pools to their limit ([251b302](https://github.com/develar/branch-deck/commit/251b302f5b85b01c0001ab585d3852f9f4b348a7))
* **disk:** the disk report counts the private size of the worktree of a slot, what a delete of it frees beside the APFS clone it came from ([22d7e76](https://github.com/develar/branch-deck/commit/22d7e767369e08cda70322d47ab2bb08f7dc8c99))
* **review:** a code name of a story is a link to its section, and a section a body names links back ([8b6dc97](https://github.com/develar/branch-deck/commit/8b6dc97d8131dadf7acceedb8823717518685dc0))
* **review:** a commit with a story of its own starts its step, and a step that lands nothing names who took it out ([0fc963e](https://github.com/develar/branch-deck/commit/0fc963e341f3802b92fd912edc092e8fad516f43))
* **review:** a task of one commit takes the label its body gives it, and one task that covers the range tells no step ([bbe07bc](https://github.com/develar/branch-deck/commit/bbe07bcb8c6dcec56c73debbd55d403d35ef8ee3))
* **review:** the group of a step of the commits is its commit ([fe14f79](https://github.com/develar/branch-deck/commit/fe14f7961efdb8c91a72685d55c6684c34bdfbcb))
* **review:** the mark of the story on a section opens a card of the story, not a black tooltip ([48ca4dd](https://github.com/develar/branch-deck/commit/48ca4dd312b16041daee47f62932e8d23c622459))
* **review:** the overview of a pull request is the document of its changes, its body the lead ([56cf9cd](https://github.com/develar/branch-deck/commit/56cf9cd77b1cf022457699280671bd6312ded8f1))
* **review:** the review is one document: the overview, then each step's opening above its first card ([8ccbaec](https://github.com/develar/branch-deck/commit/8ccbaec236131030b34fe5accc10878a4219f83d))
* **review:** the story of each commit in the plan, its code names resolved to the units ([d291306](https://github.com/develar/branch-deck/commit/d291306b93098dbc03c5d524808c407cc1fd3476))


### Bug Fixes

* **air:** a stop of a watch ends it without an error on Windows too ([53449e8](https://github.com/develar/branch-deck/commit/53449e80f1ff45cb6f412ad1adc55949cd436f58))
* **commit:** a label right above its paragraph heads it, and a run-in Look closely holds its question alone ([66250b8](https://github.com/develar/branch-deck/commit/66250b8f8d3ab0e493e985c0afd32a35f1149381))
* **commit:** the author's Look closely shows wherever it is in a body, never behind the fold ([c2ba0d8](https://github.com/develar/branch-deck/commit/c2ba0d8b6477b75c35fd82a9c33c0d8dae686986))
* **commit:** the card a subject opened stays as the pointer moves onto its mark, and a comma follows its name in the line of folds ([fc4fd33](https://github.com/develar/branch-deck/commit/fc4fd33ac4101108dd828bfe4c14e7c8de7099fd))
* **commit:** the card of a commit opens under its whole row, never over the meta line ([1af76d3](https://github.com/develar/branch-deck/commit/1af76d391b2becbb603e7a2b5ca85d23b684d4fc))
* **disk:** the walk of Linux and Windows reads its entries in one function, which only the size and the link id of a file tell apart ([df74853](https://github.com/develar/branch-deck/commit/df748537555a81b736e123582414c58d47acf035))
* **domain-policy:** a pull request merged into another branch than the target lands nothing ([af78af0](https://github.com/develar/branch-deck/commit/af78af02f64fd934a0b8f2a86e78f4bf8446e0d3))
* **e2e:** the menu of a commit of the branch review is asked once the actions of the main window came ([fe7dc6c](https://github.com/develar/branch-deck/commit/fe7dc6cb0173c8d46d4e0195c6defa1570f6f2d8))
* **review:** a body of trailers alone tells no step ([5dc5cac](https://github.com/develar/branch-deck/commit/5dc5cacbac3b0f54efaf25eb127ad5d009230ff7))
* **review:** one commit is titled alike everywhere, in its author's case, and the overview names the branch as the title bar does ([e203527](https://github.com/develar/branch-deck/commit/e203527ddba8c3b82a3b361a78ea3f671977328e))
* **review:** the footer says Overview, a code name's hover says what it names, the cards keep their rows in view, and a form reads as code ([dc44f55](https://github.com/develar/branch-deck/commit/dc44f55b9f8f2dbbccb2d5ee87b5566e21b89f1e))
* **review:** the rows of the tree give their width to the titles: no role word, the hash in place of the counts, a directory whole or not at all ([fa00b56](https://github.com/develar/branch-deck/commit/fa00b56efed36b44e12aff748d257627723f5db2))
* **review:** the story shows a name once, folds in one line, nests a round at the size of its row, and keeps its notes beside what they tell ([6e8cb83](https://github.com/develar/branch-deck/commit/6e8cb8386a0e8fe23e5d5c6eedbcd30385ae2903))
* **review:** the titles of the tree wrap to a second line in a wider sidebar, and a row of a file says the step of its own row ([d94f140](https://github.com/develar/branch-deck/commit/d94f1406e0a9e76752845b13a42c0ab68a04302c))
* **sync-core:** a remote branch with old copies of landed commits needs a push ([a0feb72](https://github.com/develar/branch-deck/commit/a0feb72db99a820673f86064363626d63e118460))
* **sync-utils:** a caller of NextFlight that comes to the follow-up after it ended takes its answer ([3ad04d8](https://github.com/develar/branch-deck/commit/3ad04d8e45a56caf0a8acf9bb262b9a778082809))
* **tests:** a helper or import of a unix-only test is no dead code on Windows ([0daeb61](https://github.com/develar/branch-deck/commit/0daeb611f5ec0f3b0f408854dc567e8e433c51fc))
* **tests:** the tests over the trace directories of a measure skip on Windows ([ba034d0](https://github.com/develar/branch-deck/commit/ba034d028a7eba2c03115d1bd54f1ff2cac704db))

## [0.42.0](https://github.com/develar/branch-deck/compare/v0.41.0...v0.42.0) (2026-11-01)


### Features

* **actions:** Rust decides the actions of the unapplied and archived branches ([0d03a33](https://github.com/develar/branch-deck/commit/0d03a337347313fb67dcc52f5c784496d4475f4b))
* **air:** Start in Air picks the mode and Plan, and a toast follows the started session ([ab322d0](https://github.com/develar/branch-deck/commit/ab322d08e39f3df22ba8113157dc8387484a5169))
* **air:** Start in Air speaks the local peer handshake v2, and asks again while an agent still lists its models ([8fa0350](https://github.com/develar/branch-deck/commit/8fa03507d2b816726cfb1534888516c6e686ae2e))
* **air:** Start in Air starts the prompt of a failed robot as a session in Air ([f3594fe](https://github.com/develar/branch-deck/commit/f3594fe6f1211f63014f36d0559814392647da30))
* **app:** check for updates every 6 hours ([13c85fd](https://github.com/develar/branch-deck/commit/13c85fd5ea85c6a052696c325ba92cbb64422880))
* **app:** show a failed update check in the Setup dot ([a8486ef](https://github.com/develar/branch-deck/commit/a8486efb298ec429e8674c71b9871fc94e06cb1e))
* **code-symbols:** a function a test framework runs is a test ([8e4e951](https://github.com/develar/branch-deck/commit/8e4e95130ec117df16649ab7f5c426d3d33e88a7))
* **code-symbols:** entry points and unstable API marks ([f1a517b](https://github.com/develar/branch-deck/commit/f1a517b77731b6d677150d0541c0d0666feb08b2))
* **code-symbols:** Kotlin is parsed by the grammar fork that follows Kotlin's parser ([b775fe8](https://github.com/develar/branch-deck/commit/b775fe8b280cecc6249098de954e82a190b3f36e))
* **github:** the listing reads the stack of GitHub of each pull request ([c2535c8](https://github.com/develar/branch-deck/commit/c2535c8287f0eb89e1d6aada7e236efe8a590e43))
* **github:** the writes of a stack of GitHub and its asynchronous merge, and the fake that answers them ([058705f](https://github.com/develar/branch-deck/commit/058705f3b6863f90370a6745d8c7242a67da920c))
* **patronus:** Start in Air first for a failed robot, Copy Prompt for Agent second ([a4c9fb6](https://github.com/develar/branch-deck/commit/a4c9fb652c982f9341f1ac2025c76366bfa8145d))
* **review:** a block of the imports alone is pale in the review and N and P pass it ([f18adae](https://github.com/develar/branch-deck/commit/f18adae33b2aead236d7cd39abd53dc091b7be38))
* **review:** a consequence follows the concern of its cause, and the badge of a dependency shows on it ([4fc6c94](https://github.com/develar/branch-deck/commit/4fc6c945d0406c307f4575021ba901c037260013))
* **review:** a file card stands out from the canvas and its header from its rows ([925de14](https://github.com/develar/branch-deck/commit/925de140cafe7cb3707461ce8df2abdfad441a61))
* **review:** a link of the review plan shows its line in the diffs, the name selected ([d034f98](https://github.com/develar/branch-deck/commit/d034f98028ed90bc5e0dc363630dfd26aab9fc27))
* **review:** a long file card ends with a line naming the next file ([e34c607](https://github.com/develar/branch-deck/commit/e34c607425c8f817c1052774a88b26bd230e9ea1))
* **review:** a map of the files replaces the scrollbar of the review ([5b1286c](https://github.com/develar/branch-deck/commit/5b1286c916bcee94dedf5d16e8335fb168ae6bf2))
* **review:** a step names the tests that reach its code ([59ea949](https://github.com/develar/branch-deck/commit/59ea9496be2a47169ef0d71a1b8f3caf0d9dc0f4))
* **review:** a step of the plan opens with a divider between the cards ([0785f21](https://github.com/develar/branch-deck/commit/0785f211579233fdb31dfb3a52c77702211aab33))
* **review:** a use left outside breaks only by the arguments it passes ([1f447f2](https://github.com/develar/branch-deck/commit/1f447f2ff458a5a1f1083c9599335b2ec3390932))
* **review:** a use the change left outside opens its file over the review ([046016a](https://github.com/develar/branch-deck/commit/046016a7ee9c1ea01cc7fe80d4061b55e7e72773))
* **review:** an owner chip marks its steps and files and steers the keys, it hides no file ([580ed48](https://github.com/develar/branch-deck/commit/580ed48b1b08ed226e0624c939f18efaf1e8ab0a))
* **review:** I on a focused tree row opens the card of its mark, Escape gives the focus back to the row ([6323ea2](https://github.com/develar/branch-deck/commit/6323ea2f321f18cd58095eecfa02918e241cebca))
* **review:** one mark per row of the review tree, its facts in the card of its hover ([b94b512](https://github.com/develar/branch-deck/commit/b94b512431f5af5d2e2b753618169c21c0f4f892))
* **review:** owner chips mark the pull request window, and both windows open on the remembered chip ([9081dfd](https://github.com/develar/branch-deck/commit/9081dfde02c9567af479807a5041a6e3bed42b58))
* **review:** review an unapplied or archived branch, from its row, its menu and its commits ([d728913](https://github.com/develar/branch-deck/commit/d72891354b941bd98efc7037cd3ea90a9f6e9724))
* **review:** Since Your Review is the diff from the reviewed change carried onto the base ([4c0986e](https://github.com/develar/branch-deck/commit/4c0986ecb46f233e05cc2a7982eb88b15715402d))
* **review:** the badges of the files and the Mechanical group in the tree ([d61bd24](https://github.com/develar/branch-deck/commit/d61bd244608e1691b2d5b255999f506ac5a9c9cd))
* **review:** the commits of a range live in the steps of its tree, the column keeps the scopes ([b19eaea](https://github.com/develar/branch-deck/commit/b19eaea2fcc7993d0ac8bf2bdea1ae1044a98b9a))
* **review:** the concerns of a review, its units joined by evidence, in the plan and in bd ([ec45e6e](https://github.com/develar/branch-deck/commit/ec45e6ee4a54f55d536034ff909162f63d51bff3))
* **review:** the dependency changes of the build files in the plan ([116cbd1](https://github.com/develar/branch-deck/commit/116cbd179e35068ce96f5f5a6c1883190101e596))
* **review:** the diffs fold the mechanical files and a file that is a repeated edit alone ([70ace64](https://github.com/develar/branch-deck/commit/70ace647736a1f1fc9f06672ff4e5fdef81f411a))
* **review:** the diffs of a review are the story of its units, in every review window ([9734e00](https://github.com/develar/branch-deck/commit/9734e000bc3c2ef7f8ee08a7b26e8fa245126c2f))
* **review:** the footer counts the chosen owner's part, and Approve says what it counts for ([d0b0e76](https://github.com/develar/branch-deck/commit/d0b0e761c2d08020efe27860dbf1b09689fe3888))
* **review:** the links between the changed files, their mechanical kinds and repeated edits in the plan ([5760958](https://github.com/develar/branch-deck/commit/576095873ee4cd6ab712ad42f80a0577388c6b9c))
* **review:** the plan comes on a channel, first without the usages, and a plan read whole is kept ([a75281f](https://github.com/develar/branch-deck/commit/a75281f1d29d786d3fe7c1f301e7f5791380b5d8))
* **review:** the review lists its concerns, the tree and the story together ([752fa6d](https://github.com/develar/branch-deck/commit/752fa6dda2c7139372f0ec36d3eb6b0a6df62025))
* **review:** the review of a pull request is a subject of the one review window ([c0af77e](https://github.com/develar/branch-deck/commit/c0af77e08db5b1fa61341e45f05373d2171202c5))
* **review:** the review of every other list with changes: landed, dropped, a selection, the preview of a kept branch ([878adbc](https://github.com/develar/branch-deck/commit/878adbc863815c96d00c0b1df192a05b14d8bf81))
* **review:** the review plan is off until Settings turns it on ([45884cf](https://github.com/develar/branch-deck/commit/45884cfe0754c1f6a832056cd6f01dfa536c515c))
* **review:** the review plan knows the generated files, by their name, their attributes or the header a tool wrote ([b69a52c](https://github.com/develar/branch-deck/commit/b69a52cfff57777880a37411e8ecf3358a5c5cc7))
* **review:** the review plan on by default, its switch in Settings → Diffs & Merge → Review ([c9ddf2b](https://github.com/develar/branch-deck/commit/c9ddf2ba720b0a4537d8ac066c3b8548b915bf53))
* **review:** the review plan, Mark Reviewed, Since Your Review of local branches, the API & Risk card and the dependency order (experimental) ([1db3d3d](https://github.com/develar/branch-deck/commit/1db3d3d4f9cacf6dd59e418961879ae0f2dede6a))
* **review:** the Review Summary card leads with what can break ([bfe628d](https://github.com/develar/branch-deck/commit/bfe628d8d8709c8769c2c3d6adb4453cbaa476db))
* **review:** the review window opens on its story, the brief and the steps, then the files ([d8db56a](https://github.com/develar/branch-deck/commit/d8db56a3d79570bf8708d54abea2db38393cb69e))
* **review:** the session asks Patronus about a pull request a review window shows and derives its reviewer groups ([d454848](https://github.com/develar/branch-deck/commit/d4548482c270cf92ee76ec93330335df25368221))
* **review:** the steps of a review and its brief, the story a reviewer reads first, in the plan and in bd ([7defaba](https://github.com/develar/branch-deck/commit/7defaba64263833b22e28c51eaa93b84c04bcd3d))
* **review:** the units of a review, every block of its diff in one change a reviewer reads once ([7658a56](https://github.com/develar/branch-deck/commit/7658a56f7b39b93fbc638e437e1be23edaf2e2a5))
* **review:** the usages that the change left outside, and bd schema 3 ([8365b39](https://github.com/develar/branch-deck/commit/8365b3951d86a9687f32df7db0db0ceefc110d11))
* **stacks:** a straight chain is a stack of GitHub on the routes without Patronus ([e629ca4](https://github.com/develar/branch-deck/commit/e629ca4c47f7826dc423c25efbc1bf0a1083d622))
* **stacks:** Link GitHub Stack, the drafts of bd push, the words of Settings and the closes after a push ([b9ee6ac](https://github.com/develar/branch-deck/commit/b9ee6ac6be8f2eab25162bd11459a3109c70daed))


### Bug Fixes

* **activity:** the Undo of a rewrite's toast and Activity entry lasts while the session offers it, the last rewrite's on the head it left ([f20cd1b](https://github.com/develar/branch-deck/commit/f20cd1bdc641bd3bb7b715232cd85280e8f8e147))
* **app-api:** the error of the last update check is a read of the desktop in the command scan ([40dced5](https://github.com/develar/branch-deck/commit/40dced5d025f3abe608e402f1bc270891c5b1f96))
* **bd:** bd fold without --expect-head folds the fixups of HEAD as its core finds it and prints what the core folded ([f467fe6](https://github.com/develar/branch-deck/commit/f467fe66cdca81bc1d624bf6a3efaaeabc1f4347))
* **bd:** HEAD's branch does not outlive a network call before the lock ([89df01f](https://github.com/develar/branch-deck/commit/89df01fbb3f6497351221fdcb16b46c2b09c874e))
* **bd:** the fetch of the target counts only for the baseline the sync read ([7efc2c0](https://github.com/develar/branch-deck/commit/7efc2c03291fae944893e37de5a3f8fe48f4aaff))
* **branch-row:** a running Safe Push is said first, the block or the conflict of the row beside it ([918ac68](https://github.com/develar/branch-deck/commit/918ac6849e9b1df29396b960f7fb2d111c81e469))
* **cli-tools:** a window that asks while the statuses are read gets the read after it ([a8777b8](https://github.com/develar/branch-deck/commit/a8777b8c12cd73e6d1f5f01c8d753228f28b4c02))
* **code-symbols:** bump the rules version for the entry point fix ([3f161c1](https://github.com/develar/branch-deck/commit/3f161c13b40112bdad59a68a0723a6a46141239e))
* **code-symbols:** correct JVM entry point and record marks ([28e3ed0](https://github.com/develar/branch-deck/commit/28e3ed08b95156cdaaf51a4437a0ca5eb84f2ec3))
* **e2e:** a rest on a row waits for the facts of the steps, whose last answer moves "⋯" for a frame ([8103b22](https://github.com/develar/branch-deck/commit/8103b222a0b762e3f723533ed3e4bad7002d564f))
* **e2e:** no vacuous negative in the menus of a landed whole stack, the S of the island linked to its test ([d7d1134](https://github.com/develar/branch-deck/commit/d7d1134f1636ed22feadc8afbbf6b06001461072))
* **e2e:** the "⋯" focus race holds the exit of the menu, and expectPushedToRemote waits for the logged push ([3ce998f](https://github.com/develar/branch-deck/commit/3ce998f00737fa485a6fc7998c7db4f8356f8982))
* **e2e:** the held width of a column is read once the resize reports came; the doc comments of the step and robot slots ([763d47d](https://github.com/develar/branch-deck/commit/763d47dee5eb9b88face7831f61a91a4339bd46a))
* **e2e:** the mock counts a command as the page asks it, not once its event stream opened ([db04c1c](https://github.com/develar/branch-deck/commit/db04c1c842e48c0fa4874cd19c5d564ed022b8b5))
* **e2e:** the overview row lists Start in Air once, second, as the robot actions do ([452f73f](https://github.com/develar/branch-deck/commit/452f73fe65757091c09270bab2f7311915f3f06f))
* **e2e:** the Setup dot read after the startup update check is an app timer, and the overview row offers Start in Air ([90b162b](https://github.com/develar/branch-deck/commit/90b162b46f1212ad68fad86338337d231f1637af))
* **e2e:** the tests of many starts split by their surfaces, toasts in place from their first frame, polls every 50 ms ([abc5b20](https://github.com/develar/branch-deck/commit/abc5b20adc81d3376fbc7bef47ec0b02dd76a122))
* **e2e:** waitForBranchLayout takes the sync count read before the sync it waits for, and each right-click of the "⋯" focus race is asserted to land in the exit ([41e8614](https://github.com/develar/branch-deck/commit/41e861496194896725c96adedd0abbd2da7d610e))
* **github:** the fake checks a merge method by a match, not a table the safety scan reads as git ([99df768](https://github.com/develar/branch-deck/commit/99df7682d83c8d30a0d1d4280866a1cc74f05b5d))
* **lease:** a slot freed while a get waits for the clones lock ends the wait ([b03a9c0](https://github.com/develar/branch-deck/commit/b03a9c08cb939e2eeb802e8cdb2763a10b77fe08))
* **lease:** every discard of a slot removes an untracked .gitignore before the file it hid ([5907526](https://github.com/develar/branch-deck/commit/590752672369f4e1fd6f641ab0109bbe3207b4e1))
* **lease:** the fake Bazel server of the lease tests is ready only once its trap runs ([15e15ec](https://github.com/develar/branch-deck/commit/15e15ec4f6841cb20c54829a80e5febadd49652a))
* **lease:** the fill test lets either get reuse the free slot ([9bfa945](https://github.com/develar/branch-deck/commit/9bfa94530e014c4c4b38f928938752770870dda5))
* **lease:** the fsmonitor daemon of the give-back test holds none of the test's pipes ([eb03394](https://github.com/develar/branch-deck/commit/eb03394bbab2e32f9cd22a226fcf3357766f50c9))
* **operations:** a watch that lost events wakes the stamp and the journal, not only the registry ([1f37895](https://github.com/develar/branch-deck/commit/1f3789591ff403206b940622a256a5afc8fff708))
* **review-plan:** a test a repeated edit changes tests its file ([18837f6](https://github.com/develar/branch-deck/commit/18837f60800210fd902c1b7867620cb2ca328b17))
* **review-plan:** only declarations meant as API are API ([3eb32e4](https://github.com/develar/branch-deck/commit/3eb32e4dca9854cc2bcf0103603cdb8bdbcec743))
* **review:** a card entry selects its file while a filter hides every file ([933efe5](https://github.com/develar/branch-deck/commit/933efe545b780cfa3713e157b98f715a20f59941))
* **review:** a card of a row's mark opened by I gives the focus back to the row however it goes ([b64f1b5](https://github.com/develar/branch-deck/commit/b64f1b555b6b4b44fb49e0e58ebe25592debb894))
* **review:** a click on the line at the end of a card leaves the focus in the diffs ([fd80ad1](https://github.com/develar/branch-deck/commit/fd80ad16ec2b86ba415378f4fe64dc742851386a))
* **review:** a concern joins by evidence of the change, measured on four labelled corpora ([6134d17](https://github.com/develar/branch-deck/commit/6134d17085f774a7dcfc73de28ac17ed36155765))
* **review:** a concern of one file is named by it, and a block of a file of no language gets no heading ([c1801e2](https://github.com/develar/branch-deck/commit/c1801e2d460b2cb1b2ec3a7db98bb0ea01721883))
* **review:** a constructor-only change counts its calls and subtypes, as complete as accio's answer ([baa9530](https://github.com/develar/branch-deck/commit/baa953080727a53b757f40f60cdef7635064f4d4))
* **review:** a constructor-only change counts its calls as a lower bound ([bdf6606](https://github.com/develar/branch-deck/commit/bdf6606d6e5fb7034245e7f67622907792f663f7))
* **review:** a deleted file is real work, a deleted generated file stays generated ([46b5113](https://github.com/develar/branch-deck/commit/46b5113c173f3a17a80175186132a9053507fbb5))
* **review:** a group and an owner of one name are one chip, also for a chip held as the owner before the groups came ([1ff20d8](https://github.com/develar/branch-deck/commit/1ff20d8532379eb7d1484009dfc2b8de353af741))
* **review:** a late answer of an earlier head of a pull request never becomes its readiness ([389979b](https://github.com/develar/branch-deck/commit/389979b4ffcf42554588aed699ac10936b20eed5))
* **review:** a link to a file that a filter hides selects it ([c62cc81](https://github.com/develar/branch-deck/commit/c62cc813257547fd2d5f24ec70baafef9ba51284))
* **review:** a link to a hidden file selects it once ([7655e52](https://github.com/develar/branch-deck/commit/7655e522e652d015c43a52b493b69bdedd94e636))
* **review:** a new version hides no other change of a dependency entry ([1ad70d9](https://github.com/develar/branch-deck/commit/1ad70d9d5dd479565df4d4879a3e6b7f1f0998e5))
* **review:** a pull request that comes back to a review window is asked about again ([cf19489](https://github.com/develar/branch-deck/commit/cf1948964eb692b6df1011431d575934e0af00d0))
* **review:** a pull request whose head is not fetched yet has no reviewer groups ([8c3f5be](https://github.com/develar/branch-deck/commit/8c3f5be9a3db6f1135bd6aef233db2f5c7090f3e))
* **review:** a use is updated in this change only on a line the commits changed ([7ce3f14](https://github.com/develar/branch-deck/commit/7ce3f14abdab95d8a156bd046c29451bc3dd0ec2))
* **review:** a word of prose in a config or a string joins nothing, and a concern keeps the spelling of its token ([28b2aa0](https://github.com/develar/branch-deck/commit/28b2aa0802a2d5dfcda66717291abff36c4ea91b))
* **review:** Approve says nothing without a login, a branch-wide chip counts every file, and the window keeps the opened files of each request ([0fc0ffa](https://github.com/develar/branch-deck/commit/0fc0ffaa0ac8b5a6291d15cf3ecb173219b22a59))
* **review:** every accio query runs with --no-build, and the plan words accio's reason for no index ([3e4a63b](https://github.com/develar/branch-deck/commit/3e4a63b0e24b63302763a95d50e586721e1e98eb))
* **review:** Mark Reviewed keeps the plan's steps in the tree while it reads the plan again ([0bad369](https://github.com/develar/branch-deck/commit/0bad369e9190ec66c707b19fd8c544f4ff670361))
* **review:** no import from an unclosed bracket, no whitespace change where the indent has a meaning ([e93f1e9](https://github.com/develar/branch-deck/commit/e93f1e9542e26399dc18fd5f20a54ccfb74089c0))
* **review:** the bindings say the review plan is off by default ([d312ba5](https://github.com/develar/branch-deck/commit/d312ba5ac69bb5ecede0d484e0ad7ceaf23ecf69))
* **review:** the hover of the map of the files stands at the pointer, and the docs name its tick token ([f115ab3](https://github.com/develar/branch-deck/commit/f115ab3b17239a4e1a0f5267eb712ca99f321efb))
* **review:** the thumb of the map stands out, a stuck header shades in dark, the footer names the next file as its header does ([0fd89e3](https://github.com/develar/branch-deck/commit/0fd89e333e1ac53babaca762e02c25dcda3963a7))
* **review:** whitespace across line ends, import blocks, and the hunk text in the batch of the summaries ([739a18b](https://github.com/develar/branch-deck/commit/739a18b566f932b80d80fa9e2087acc6b8d5f825))
* **symbols:** a Rust path through a use of an item of the same name as its module ends ([ea8a503](https://github.com/develar/branch-deck/commit/ea8a503019eaa65f2e1aa0cfef716004a414eb74))
* **sync-core:** a push that went moves the tracking refs git's push left behind, by compare-and-swap ([ef26ec4](https://github.com/develar/branch-deck/commit/ef26ec474eb05848950dc9fdd6387a72a5eb3b53))
* **test:** a gone process on Windows, and the trash test asserts what Windows does ([5fcc6f8](https://github.com/develar/branch-deck/commit/5fcc6f8be5206a7e35d7fddc10335e6e8b2a30fe))
* **tests:** the races under load wait for their state, and the owners of an index lock are read without lsof ([eb9dd06](https://github.com/develar/branch-deck/commit/eb9dd06b5c48989dd2bd86ada10894fb0d580861))
* **test:** the plan of a range without an index gives accio's reason ([9d1a942](https://github.com/develar/branch-deck/commit/9d1a9428b2ea624f2f8cda214dea107ac9c6d8b5))
* **ui:** align the toast icon and close button with the title, not the middle ([41abce5](https://github.com/develar/branch-deck/commit/41abce53bd2a9b1c917a76463c7940929c9a4021))
* **view:** a closing menu of a "⋯" gives the focus back only from its own popups, so a right-click menu opened in its exit keeps the keys ([86acea6](https://github.com/develar/branch-deck/commit/86acea6673baf0ee8076a71a0f4e9624172adcf2))
* **view:** a width the column registry reads from the layout is confirmed by its observer, so no track keeps a "Checking…" that is gone ([846606b](https://github.com/develar/branch-deck/commit/846606b0420414060bd6725cb27afd40c0d271fe))


### Performance Improvements

* **bd:** bd fold lists the commits ahead once ([db6a066](https://github.com/develar/branch-deck/commit/db6a0665ac092dc9b79932de0ccab67b58e56313))
* **bd:** bd group with descriptions computes before the repository lock and describes after it ([68f4ffc](https://github.com/develar/branch-deck/commit/68f4ffcc87d7836890afd7ab08c51e2ffc642eb2))
* **bd:** bd push, safe-push, land and request-review sync without the repository lock ([ae4330d](https://github.com/develar/branch-deck/commit/ae4330d5218017c94b033d04f4bbe5cf040b859b))
* **bd:** the facts of a command are read once ([9aa34e4](https://github.com/develar/branch-deck/commit/9aa34e4edefe4fba67812c2d8c23e64e5c8114c4))
* **cache:** a test commits to the object cache without a flush of the drive ([20666b8](https://github.com/develar/branch-deck/commit/20666b83b00de601d9baabfdc46e7bb2194e8f54))
* **cli-tools:** the tools are read while their releases are asked, both releases at once, one read for every window ([6ba1e06](https://github.com/develar/branch-deck/commit/6ba1e06849944f784daa2b1099e897f860cb3977))
* **clients:** a read that timed out is not asked again ([d58d785](https://github.com/develar/branch-deck/commit/d58d785774fedbee9f8a5ffc2fc4e2000aab1a8f))
* **git-ops:** a move of HEAD reads it under git's locks only and refreshes the index once ([03ec146](https://github.com/develar/branch-deck/commit/03ec1463de19a2789e9d1cc29d339d0f5dc43875))
* **git-ops:** a move whose files follow waits for the index lock before the repository lock ([9b2b761](https://github.com/develar/branch-deck/commit/9b2b7616a55e95daf8dcb94edad28af11007bcff))
* **git-ops:** a rewrite writes its carried notes and runs its index preflight before the repository lock ([0304c8f](https://github.com/develar/branch-deck/commit/0304c8f6748cf208fe54c593ee6feb6abeddc817))
* **git-ops:** the app's Update Project reads the stat data of the worktree once under the repository lock ([6bc34e3](https://github.com/develar/branch-deck/commit/6bc34e3708b72bbf3aa33f934f6c2aeec2c22528))
* **history-rewrite:** a witness that missed computes once more without the repository lock ([10cd3e3](https://github.com/develar/branch-deck/commit/10cd3e3d3a2ef510fe3986424ffe5db9cb147f79))
* **lease:** a dirty slot is skipped without a status only while one dirty path proves it ([d25e0e8](https://github.com/develar/branch-deck/commit/d25e0e84aee7223fce30b5bb98e8049f520071cb))
* **lease:** a get deletes the trash without the clones lock ([a5452ea](https://github.com/develar/branch-deck/commit/a5452eabb33f3078de3505548550b78a7b647fe5))
* **lease:** a get seeds its new slot without the clones lock ([bd35025](https://github.com/develar/branch-deck/commit/bd3502545374d1b7796abcf4ccbc2a095c46f910))
* **lease:** a get skips a dirty slot that did not move without another status ([3eafbb8](https://github.com/develar/branch-deck/commit/3eafbb8176c883ff2c8ada0e14947e9efec16bd0))
* **lease:** a get waits for a slot being returned or cleaned rather than clone one ([ab877bb](https://github.com/develar/branch-deck/commit/ab877bb27fc91c34b54a010b3334ed3060b04881))
* **lease:** a host slot is idle before the walk of its measure and the delete of its trash ([effbc7a](https://github.com/develar/branch-deck/commit/effbc7ae99bcf767246579884dcb861bd2a66e99))
* **lease:** a shrink runs one status per host slot and deletes the trash once at the end ([16aef47](https://github.com/develar/branch-deck/commit/16aef4727b8a561b5c154e3979eb954ed924e70f))
* **lease:** a waiting lend gives back a host slot that a gone run left itself ([d5c1721](https://github.com/develar/branch-deck/commit/d5c172153799a9a42c70e4761876ccaed3747aad))
* **lease:** adopt --move holds no pool lock across git worktree move ([088ccf6](https://github.com/develar/branch-deck/commit/088ccf6c80b849b63a5e5fd3e264d8915dfa68b9))
* **lease:** bd lease reclaim deletes the trash once every reclaimed slot is free ([610595b](https://github.com/develar/branch-deck/commit/610595b0c3e80a49b669e97e4f891e0480c7a6a4))
* **lease:** the bazel shutdowns of a slot run side by side on Windows ([ff5ee1a](https://github.com/develar/branch-deck/commit/ff5ee1ae1c42538a0f1dc646e567a8fe2d1182a4))
* **lease:** the gets of a host slot fill and the steps of reclaim run side by side ([9df1aa9](https://github.com/develar/branch-deck/commit/9df1aa97de89d451bd726979d4f2401da6d9fa74))
* **loading:** the pages of the eight windows by pathname, react-router removed (-93,590 eager bytes) ([1758758](https://github.com/develar/branch-deck/commit/1758758dfb01413b02d3f34dc8ae7c2cab734b0f))
* **loading:** the root of a window loads no store of the main window; the review reads start only in a review window (B13) ([18046f9](https://github.com/develar/branch-deck/commit/18046f968c21479b3a0d123bd683be7a9f06d0ba))
* **model:** the whole first patch of the view of 141 rows within 2 ms in release, the view keeps the parts it derived ([6c7f988](https://github.com/develar/branch-deck/commit/6c7f988ea7329d077333812e109d25e26bc3614d))
* **operations:** a test writes the operations registry without a flush of the drive ([bb481bd](https://github.com/develar/branch-deck/commit/bb481bd418abd47fc91d412e3f9d6c2ef458a825))
* **patronus-view:** the memo of the content walks is locked only to look up and keep, never across git ([70a1ebd](https://github.com/develar/branch-deck/commit/70a1ebdd509c28f069bf6e95d7afd091fe9bb326))
* **pull-requests:** the issues of a new pull request are asked of YouTrack at once ([3baf7a3](https://github.com/develar/branch-deck/commit/3baf7a363c24ae91446da456f0766fa27698cc0d))
* **push:** the robots of the checks are asked while the push waits for the rewrites before it and the sync ([b574af8](https://github.com/develar/branch-deck/commit/b574af8e9daadecdbc624526a7175ea1de4aea02))
* **reviews:** a link and its removal show at once and wait for no read of Reviews ([bdcd802](https://github.com/develar/branch-deck/commit/bdcd8023f9ff6e1dcd2421af11765673cf32a86c))
* **robot-stats:** a waiting read shows the progress of the one it waits for, and lists nothing that one listed ([7b09734](https://github.com/develar/branch-deck/commit/7b097346472f9d9ef1ab1a115104a67905e3faa6))
* **row:** a row reads only what it shows, its status a leaf of its own ([a6d30d3](https://github.com/develar/branch-deck/commit/a6d30d3cce0dbccf1d9787fb11b1a3e5f2881015))
* **row:** the review is read ahead as its window opens, never on a hover or a focus of a row ([234718c](https://github.com/develar/branch-deck/commit/234718c499debfe54649dafa384a01d86beab913))
* **scheduler:** a refresh of the rules or the profiles waits only for the reads of what it asked ([df9a9dd](https://github.com/develar/branch-deck/commit/df9a9dd80dc4e04b3014f9d1a6cc645a56da3cef))
* **sync-core:** a fetch joins the fetch it waited for once that one ended well, and the app can stop the wait ([60d98ae](https://github.com/develar/branch-deck/commit/60d98ae9ed909861cd4b5c440fa9f383589975a2))
* **sync-core:** a fetch of remote branches moves their tracking refs by compare-and-swap, so a push waits for none ([49c7b02](https://github.com/develar/branch-deck/commit/49c7b02df166c747681efb0346a04c3402d3aea0))
* **sync-core:** one drop of store lines per sync, an abort removes its copies after the lock, a cache opens per directory ([d91faec](https://github.com/develar/branch-deck/commit/d91faec895613ef6e69685851974590a03581dc3))
* **tests:** the time of a test in its git processes and beside them ([2e3654e](https://github.com/develar/branch-deck/commit/2e3654e013bca4aac9b1890f91c1a2e4996b9321))
* **tests:** the waits of the host agent's tests are values of their environment ([c9bed7f](https://github.com/develar/branch-deck/commit/c9bed7feffd07a3b36d0bcf52dd3603f38484f1d))
* **tests:** the waits of the host client's tests are values of their timing ([92603ad](https://github.com/develar/branch-deck/commit/92603ad33ba39804690f8266882b90c04d4e3bb7))
* **updates:** Check for Updates during the download of the silent check says so at once ([8f52836](https://github.com/develar/branch-deck/commit/8f52836d4b144b8b09142ea22c16cfcc560154ec))
* **view:** the branch view contains its layout and its inline size, a wider text of a row lays out the view alone ([54e6c56](https://github.com/develar/branch-deck/commit/54e6c5676e751bcc9415125689fcda3c4de1a775))
* **view:** the task of the first sync back to the tree of s0a (a running sync moves no column) ([6a73935](https://github.com/develar/branch-deck/commit/6a73935431a3988ee2616a451a8c1bbf5680581c))
* **view:** the words 'with children' by a width flag of the column registry, not a container query ([4d53f8f](https://github.com/develar/branch-deck/commit/4d53f8f6d16296d85d7f094c7986700693266178))

## [0.41.0](https://github.com/develar/branch-deck/compare/v0.40.0...v0.41.0) (2026-10-29)


### Features

* **settings:** a theme picker in Appearance: System, Light or Dark ([c9fcdc1](https://github.com/develar/branch-deck/commit/c9fcdc1d8c558006f0b2e675d045734571964a39))

## [0.40.0](https://github.com/develar/branch-deck/compare/v0.39.0...v0.40.0) (2026-10-29)


### Features

* **lease:** a get takes over an idle lease whose work landed ([1c668e3](https://github.com/develar/branch-deck/commit/1c668e31c7feffda643a1eb1cec973e235c4e533)), closes [#154](https://github.com/develar/branch-deck/issues/154)


### Bug Fixes

* **lease:** a commit made anew lands by its author and subject when its lines are on the home branch ([6a0abfa](https://github.com/develar/branch-deck/commit/6a0abfa457fdfcb8c4d7b18213aef17384e1f0d5)), closes [#154](https://github.com/develar/branch-deck/issues/154)
* **lease:** a return finds work that landed with a conflict resolution or under another subject ([a6012d5](https://github.com/develar/branch-deck/commit/a6012d50cdc49325f89b6887885b813d0d0724cb)), closes [#154](https://github.com/develar/branch-deck/issues/154)
* **lease:** a twin that lacks only removals its parent no longer had proves the commit landed ([6146dd9](https://github.com/develar/branch-deck/commit/6146dd90e4ee1e61e1688eb4bfda5ca230362937)), closes [#154](https://github.com/develar/branch-deck/issues/154)
* **presenters:** a presenter imports a store for its types only, the operations a surface words are selected only while one of its items names one ([a88bd45](https://github.com/develar/branch-deck/commit/a88bd45c128967e168dfd3c5be91d6ef632212d1))
* **presenters:** an item that runs as an operation says the busy state of its row, the wait for the sync too ([e22082d](https://github.com/develar/branch-deck/commit/e22082dbd34a68684f89c58eec4aae4f1540cdeb))
* **presenters:** one rule names an operation on every surface, the unused getSessionOperations and operationLabelOf deleted ([c628811](https://github.com/develar/branch-deck/commit/c6288116cf545826207f3d44d9797b6c41937daa))
* **update:** the same patch of its author under another key is left out before the replay too ([d7497f6](https://github.com/develar/branch-deck/commit/d7497f682cb36b161c31fd4de467ba33fca91d6a)), closes [#153](https://github.com/develar/branch-deck/issues/153)

## [0.39.0](https://github.com/develar/branch-deck/compare/v0.38.0...v0.39.0) (2026-10-29)


### Features

* **bd:** coding agents name the branch in each commit subject by default ([dd5b940](https://github.com/develar/branch-deck/commit/dd5b9401202a8bd03a373f5e6245a1cc7d2eb8c2))


### Bug Fixes

* **update:** a twin the baseline proves it has is left out before the replay, so a clean merge never adds its lines again ([757d959](https://github.com/develar/branch-deck/commit/757d9598a78a9596f0dbe8a65c021f9e03c69a3d))

## [0.38.0](https://github.com/develar/branch-deck/compare/v0.37.0...v0.38.0) (2026-10-29)


### Features

* **patronus:** restart a failing Safe Push, cancel first; the robot details in two rows ([f5bf513](https://github.com/develar/branch-deck/commit/f5bf513a21301cd40064b2973a9308f7a9204d2d))


### Bug Fixes

* **e2e:** a window that closes as it says a stage fails no test: the observer of its stages measures nothing then ([f466f2e](https://github.com/develar/branch-deck/commit/f466f2ec061ae9f3bf4a8d7c5e1c3a3f8ee9deb7))
* **e2e:** Find Usages from the menu of the code waits for the list that Escape closed ([5f8e0a2](https://github.com/develar/branch-deck/commit/5f8e0a29c0a64929a6e75ea5834c9e41511e4dca))
* **focus:** the "⋯" of a row is one element through the action it shows, and an item of its menu gives the focus back to it ([8407e83](https://github.com/develar/branch-deck/commit/8407e83ea5776dd1272a4c98b2eb60ff844aef23))
* **header:** "Checked" only where it reads apart from "Last synced": a check in the minute of the sync, as the one after the sync of the start, leaves "Last synced just now" ([cf302a1](https://github.com/develar/branch-deck/commit/cf302a1ac84567dfa54d334009bd6f915ee88422))
* **header:** the Activity button is there while the log is empty, so the first entry moves nothing in the header ([77c6810](https://github.com/develar/branch-deck/commit/77c6810a22801e48efe2680914927ac68e24c95d))
* **header:** the repository selector cuts its path at a separator behind one "…", in a width the aging of the last sync keeps ([83d7b9b](https://github.com/develar/branch-deck/commit/83d7b9bea10919edf175e8388b30f2ecdbe616f3))
* **hover:** a control keeps its hover by its key from one place: every root of the ui names its trigger, a component that renders its root anew names it by its action and subject ([4d200d7](https://github.com/develar/branch-deck/commit/4d200d751b1c4acce882c88ad2779f00feb61bce))
* **hover:** a hover opens a popup only once the pointer moved over its trigger, never for content that moved under a still pointer ([813aab8](https://github.com/develar/branch-deck/commit/813aab849204dad96aaa36735d1f3007534ed244))
* **hover:** another element keeps the hover of a control only by its key, never by its place, and a submenu that came under a still pointer stays closed ([434124a](https://github.com/develar/branch-deck/commit/434124ac9e03e4a39667fe0bdaab0650c5679f1e))
* **palette:** Check for Updates… where the system title bar stays too, as its Help menu has it ([7a77c3a](https://github.com/develar/branch-deck/commit/7a77c3a1a3a4758c12751da1295a0528cb6a1445))
* **palette:** the list shows every command of the app when it opens, and the palette offers Open Repository…, the help, and Check for Updates… on macOS ([4f32c89](https://github.com/develar/branch-deck/commit/4f32c89682cff39ae919bac278d4c96914468790))
* **palette:** the name of a branch typed goes to it before an action of the branch at hand that names it, and Go to focuses a row a collapsed stack hid ([20728a8](https://github.com/develar/branch-deck/commit/20728a8b303748916b721a11db0ef607b7d54f60))
* **review:** a disabled decision keeps the focus its form gives back, and the tests press a decision's key once its button is enabled ([bc537b1](https://github.com/develar/branch-deck/commit/bc537b138a62e95eb7a56f0112bb1ad471ac1178))
* **sync:** the branches come newest first by where each begins in the history, so no rewrite of their commits moves a row ([f492bf5](https://github.com/develar/branch-deck/commit/f492bf592092b779410d93fda83141f772a865d1))
* **test:** the journal on a disk that hangs keeps its writer until the read took a part of what it writes ([675043e](https://github.com/develar/branch-deck/commit/675043e6538e5ace22e4db275dd50c98ecc7c98c))
* **title-bar:** the names of the views and the branch count show by the room of the repository, so ☰ and the window buttons never lay them over the selector ([516eb5d](https://github.com/develar/branch-deck/commit/516eb5d47ece7cc568b0ef61f602d0eb9372b414))
* **ui:** a move back that only removed prefixes says it once, in its title, and the squash of one fixup reads as one ([8b3ab17](https://github.com/develar/branch-deck/commit/8b3ab172ec8208ff755e4cabc2b618e5b37af6e8))
* **views:** a view that hides closes its popups, one that shows again opens none and takes no focus, and a hidden control keeps no focus ([355bca6](https://github.com/develar/branch-deck/commit/355bca66f5261b81a9582f22a7575c4fadb03a15))

## [0.37.0](https://github.com/develar/branch-deck/compare/v0.36.0...v0.37.0) (2026-10-29)


### Features

* **app-api:** AppContext, the operation frame and the api_commands! registry; the repository reads as its first family ([4a6ce29](https://github.com/develar/branch-deck/commit/4a6ce29bc40d286b5a1177ae66ca2caa3761b709))
* **app-api:** the app's events come from Rust in both hosts; the writers of the app (config, settings, activity, sign-in) as commands of app-api ([4553037](https://github.com/develar/branch-deck/commit/4553037600780d3dbe27bab864cee93137251c06))
* **app-api:** the remote family on the registry — pull requests, robots, reviews, YouTrack, suggestions and the auth status over ServiceHost ([8a8c94b](https://github.com/develar/branch-deck/commit/8a8c94b11bc894ada2e6c9e6215d38e583d05f43))
* **app-api:** the session family on the registry; the frame resolves the SessionKey of every session command ([b5d0b61](https://github.com/develar/branch-deck/commit/b5d0b61e6b7c864ce2867d144027f6d2e96c632f))
* **app-api:** the window-scoped reads with channels on the registry; commands.json names every channel for the page mock ([26c1a3b](https://github.com/develar/branch-deck/commit/26c1a3bcdd48a59656ce1dcdf2f5cf6d06dcf756))
* **app-api:** the windows and the app as commands over host traits (windows, dialog, menu, updater, agent CLI, tools); PAGE_MOCKED gone ([cffe571](https://github.com/develar/branch-deck/commit/cffe571ab8f206942c201aa6fd752474fd06f5bf))
* **app:** grouping preview, name validation and commit body from Rust ([a54ead1](https://github.com/develar/branch-deck/commit/a54ead196dcfeba6d2b18a5bbe7f9c769e1fa47f))
* **app:** reword, squash, fixups, amend, issue reference and the conflict fix through execute(Rewrite) ([f234307](https://github.com/develar/branch-deck/commit/f234307ea44a754af0f9619083e8d991cd6a203f))
* **app:** sign-in as commands of the app on remote_facts::sign_in, the auth fact of the session, GitHub on the new path ([404d174](https://github.com/develar/branch-deck/commit/404d1747e2dfcf25c5595c5ca94f7e4cab5a5eba))
* **app:** the regroups, park and unpark run through execute(Rewrite), their undo a token ([bb4610b](https://github.com/develar/branch-deck/commit/bb4610b894e2382f6f99d2ba07100735bd69b367))
* **app:** unapply, reapply, pick remote and the deletes through execute(Rewrite); the page's rewrite runner goes ([4fcfe73](https://github.com/develar/branch-deck/commit/4fcfe73bf138817b3b30b703a27e7a218fd9d1d5))
* **app:** YouTrack and the youtrack CLI sign in through sign_in, every write of the app is the engine's or a command of the app ([d22a5d9](https://github.com/develar/branch-deck/commit/d22a5d9cb69d32bc222d5a241d6ac4694721fe89))
* **bd:** bd squash squashes the commits the user asked to squash into the oldest, the replayed commits whose trees stay keep their mapping notes, and a conflict or an empty result is squash_conflict or squash_empty ([741b66d](https://github.com/develar/branch-deck/commit/741b66d703ec9ceceb1878cd08a174c9b193a9d8))
* **bd:** the rewrites, the update and the pick of bd are records of the operations registry, on the app's rows and in the journal ([8734fa2](https://github.com/develar/branch-deck/commit/8734fa25f7a79c0746adb6f11c298011abd1df7f))
* **host:** bd-host has the command line of the remote runs, the report on a descriptor, its schema and its skill ([ca99ef4](https://github.com/develar/branch-deck/commit/ca99ef438b01a4a8d6cfc5f5f828c7f39577d464))
* **host:** host-agent serves the runs of bd-host and lends the host slots in process, with no bd child ([2d0a915](https://github.com/develar/branch-deck/commit/2d0a9155390e73fa439ecac05469de6e82533c39))
* **host:** host-client runs a command on a host, ships the commit by a thin pack and brings back the files ([b59a4c2](https://github.com/develar/branch-deck/commit/b59a4c24ebfad54628a8fa9b43dfe6cdb5c75955))
* **host:** host-link has the identity, the pinned TLS channel, the frames, the protocol and the relay of yonder ([26f65a1](https://github.com/develar/branch-deck/commit/26f65a138cd73c3644b4131bee5886bad1cda3e6))
* **host:** host-link, host-client, host-agent and bd-host start as crates, with their direction in the architecture test ([48243b7](https://github.com/develar/branch-deck/commit/48243b7ee9cedc18a9ac1e3b83e0c7e3264f8c75))
* **host:** the macOS app bundle carries bd-host, and bd install links ~/.local/bin/bd-host to it ([a1a04dd](https://github.com/develar/branch-deck/commit/a1a04ddd7f0703429898e2d9bb9588922bf3094f))
* **landing:** bd status decides by the route, a push into the target carries its remote, the view and Settings know the route, and the update after a push speaks on the start's channel ([f57150a](https://github.com/develar/branch-deck/commit/f57150a20f56b3c53ab9c3aacd5768aaa04123f4))
* **landing:** branchdeck.landing names the route of a repository into master, and the rule of the route reads the write access and the rules of the baseline ([b152e6d](https://github.com/develar/branch-deck/commit/b152e6dc62a790acb26d991a5065752c71a9ba40))
* **landing:** Merge [#7](https://github.com/develar/branch-deck/issues/7) and Auto-Merge [#7](https://github.com/develar/branch-deck/issues/7) on the row, its popover and menus, one toast of the merge and its update, and the fake GitHub merges into its remote ([7e29d0a](https://github.com/develar/branch-deck/commit/7e29d0a0a9476997d950249edade542fc9c68d74))
* **landing:** Merge [#7](https://github.com/develar/branch-deck/issues/7) merges an approved green pull request into master on GitHub by rebase, and Auto-Merge waits for its checks ([6f063e3](https://github.com/develar/branch-deck/commit/6f063e3574db9c7e0c1fdfa13e289e312880273b))
* **landing:** Push to master lands a piece into master with one fast-forward push of its copy, by the push URL, and the update follows as an operation of its own ([63da9fd](https://github.com/develar/branch-deck/commit/63da9fd654f4aba26c6615dbbf43999e4645d5e0))
* **landing:** the review window asks the main window for Merge [#7](https://github.com/develar/branch-deck/issues/7) as the row runs it, and tests cover the stack starts off the robot ([5d6dba6](https://github.com/develar/branch-deck/commit/5d6dba6ea96d02ce9461ac8b94807b897202fe93))
* **landing:** the row offers Push to master with its popover and one toast of the push and its update on every surface, and Settings → Landing names the route ([d762dc2](https://github.com/develar/branch-deck/commit/d762dc210a54868eae2a1747812807e10159552a))
* **lease:** bd lease host git --ensure brings the git of a host to its floor with Homebrew, the lend table as the lock ([9f8e799](https://github.com/develar/branch-deck/commit/9f8e799a56627ef689d10afd1b9a4f4a3952222f))
* **operations:** the review fetch as an intent of the session, its refs pruned by the review windows ([6f5780c](https://github.com/develar/branch-deck/commit/6f5780c704e32489c07e75f6370d3ea6ad00edd2))
* **operations:** the Rewrite family of the engine with its witness, lock step and sync ([08fde95](https://github.com/develar/branch-deck/commit/08fde9516b301ab8d23bbfb93755caf3fbdec27c))
* **operations:** Update Project, Fetch and Dismiss Landed as intents; the outcome drives the toast; the lock wait of the page goes ([36f5a60](https://github.com/develar/branch-deck/commit/36f5a60d2554dc2e393b2e913c5844f5f72e0836))
* **policy:** Running, Waits and Queued in the actions of the view; the page registry becomes indicators ([2b0d396](https://github.com/develar/branch-deck/commit/2b0d3964a83ea150777ac6ebd612526e8398e090))
* **push:** the push of a virtual branch is Push Branch on every surface, beside Push to master ([5e06c07](https://github.com/develar/branch-deck/commit/5e06c07b1d663a1921abf77b32fde8b9f0a7d0a3))
* **settings:** the answers of the repository config carry seq and the page keeps the newest; perf:bd-rebuild measures app-api ([1e317b3](https://github.com/develar/branch-deck/commit/1e317b3fcfb0900fba39ae01bb43cd8398501b01))
* **warm-start:** a rewrite pressed on the seeded table waits for the first sync, then finds what it named by the keys the frame kept ([dcb2fb6](https://github.com/develar/branch-deck/commit/dcb2fb61ac26642c1844195556c9af664c386b9b))
* **warm-start:** the app starts on the frame of the last project: its session seeded before the window, the rows on the first frame, one subscription that catches up ([c95e140](https://github.com/develar/branch-deck/commit/c95e140e986c70d2a675f0b513d484942e147125))
* **warm-start:** the frame of a session: saved in the object cache, seeded when the session opens, caught up by one patch ([bfd75c2](https://github.com/develar/branch-deck/commit/bfd75c2c3176ce8f66a954fb56fa743e641b7667))
* **warm-start:** the page reads no prefix and no git setup of its own: the view of the session names the prefix, and git and the identity are the codes of what failed ([9ee0a79](https://github.com/develar/branch-deck/commit/9ee0a7915105b3a95d351f1d0601240df88f43f5))
* **warm-start:** the types and the rules of a cached frame: its steps show, its remote actions wait for the first sync, no attention and no news ([25caff4](https://github.com/develar/branch-deck/commit/25caff439a5ddf46c18380a82632000ddf30f4a7))


### Bug Fixes

* **app-api:** one rule of a changed account, the windows and the desktop as commands of the app, span fields of a session entry ([1c299c7](https://github.com/develar/branch-deck/commit/1c299c7aa6fe9c126a8fa27ee9237e5cf1c966d7))
* **app-api:** the scan of the session key strips the workspace on Windows too ([2f1879d](https://github.com/develar/branch-deck/commit/2f1879d18bc3601b769ad3578f3731c6d8865e9d))
* **app-api:** the window of subscribe_view and the target of get_robot_stats in their spans again; one test of the route's refusal ([5933752](https://github.com/develar/branch-deck/commit/5933752139617f2c3bea7573457984a74e4bbcf5))
* **ci:** clippy and the tests pass on Linux, Windows and the macOS runner again; bd-host is of Unix only ([5879479](https://github.com/develar/branch-deck/commit/5879479e5460a3b3ae511ef80fbba95755470a68))
* **e2e:** the park of an update test finds its tooltip by its words, beside the Update tooltip still closing ([1f5613f](https://github.com/develar/branch-deck/commit/1f5613fa85446a52960fe1611568c5615b417531))
* **e2e:** the warm start names the push Push Branch and holds the first sync of its second start; the issue links of a row are lazy roots ([a70c8c7](https://github.com/develar/branch-deck/commit/a70c8c7fe74ec9c5d8edf96af9d033464e04a52e))
* **e2e:** the YouTrack page snapshot has the row of Sign In to YouTrack that Cancel Sign-In joins while it starts ([569ee5d](https://github.com/develar/branch-deck/commit/569ee5d7326efbdf88f9d426d528ab90362c4607))
* **git-ops:** the mapping notes a rewrite carries go once more after another writer moved the notes ref ([c414b4a](https://github.com/develar/branch-deck/commit/c414b4a0c5c17b938b732d92dbbae2ab38a4f88b))
* **host:** a follow that loses the host after the start exits 255, never the 75 of unreachable ([a311e13](https://github.com/develar/branch-deck/commit/a311e136775d5f74f6b15dd84e85ae398a527523))
* **host:** bd-host and yonderd share the prepare fingerprints of a slot while yonderd has its cache ([795520b](https://github.com/develar/branch-deck/commit/795520bb3a9fd52ebdf8d6f5b67c50b3ce84e12e))
* **host:** host-agent checks the commits and shows the files of a host through host_refs, so an upgrade of git waits for them ([d8391c0](https://github.com/develar/branch-deck/commit/d8391c0bc4db311ca4b7ed6f792413d1c62ab583))
* **host:** launchd runs only ~/.local/bin/bd-host, and --retire-yonderd boots yonderd out before the wait ([2657c2d](https://github.com/develar/branch-deck/commit/2657c2df03ebd9c49a373d9b06827323f1cba892))
* **host:** setup --import-yonder gives the cached addresses of a host file the port of bd-host ([cd5f9ef](https://github.com/develar/branch-deck/commit/cd5f9ef21388db0f70574f7bf1b0d86fdec475f7))
* **host:** setup --retire-yonderd removes the LaunchAgent plist of yonderd ([d4b00d9](https://github.com/develar/branch-deck/commit/d4b00d9bb3999a8cddbba994b63befd72b414639))
* **host:** the spec names the full command line of bt, with --nice 0 and --no-outputs ([1d2fea1](https://github.com/develar/branch-deck/commit/1d2fea18e08badc6ff382e4af93cc5f847627b7d))
* **host:** the unsafe expectation of report_fd holds only on Unix, where the module has unsafe code ([95b066c](https://github.com/develar/branch-deck/commit/95b066ca1d9761b60777c60024e1a858d0f49d7f))
* **lease:** bd lease host git --ensure waits for the host slots without a limit and records its upgrade only when no live process upgrades ([4de7e1c](https://github.com/develar/branch-deck/commit/4de7e1c0a10368787da2ece55c8158ea90b1ff83))
* **lease:** every git user of a host takes its turn behind a recorded upgrade of git ([96e9b0c](https://github.com/develar/branch-deck/commit/96e9b0ca2d33060a61f0474e3847777503411719))
* **lease:** the clean rules and the pick check read past the [host] table of .branchdeck.toml ([a2b4a11](https://github.com/develar/branch-deck/commit/a2b4a11aeebe166d7bade9f91eb954f31048d5e3))
* **operations:** a rewrite runs again only after a refusal of a moved ref, and a Stop Waiting that came as the wait took the lock runs no core after it ([7ebf207](https://github.com/develar/branch-deck/commit/7ebf20783cfdab6727272d42edab805b839ee0f2))
* **operations:** a rewrite whose core refused a HEAD another process moved while it waited for the lock runs again on that HEAD, a queued unapply names its commits through the rewrite before it ([dbbd5b4](https://github.com/develar/branch-deck/commit/dbbd5b4fec60346d068a9e85886fcb95a9fa620d))
* **operations:** an amend refuses a moved HEAD before it looks for its commit, and a stopped rewrite is not resolved again ([561a79b](https://github.com/develar/branch-deck/commit/561a79b1ae95bed3c1616d193193328d87c3a5e4))
* **policy:** the facts of a whole stack take their four flags as the facts of a branch do, the doc of each above its own field ([f6b8925](https://github.com/develar/branch-deck/commit/f6b89251e53659d40fc76c4328f5dbb30bf7c3cc))
* **rewrite:** HEAD that moved between two reads before the lock computes every rewrite once more under it, and a CopyCommitError keeps its typed error through ? ([a3c6e43](https://github.com/develar/branch-deck/commit/a3c6e4350902863478730ec49d771a6f196939fe))
* **safe-push:** a click asks its plan again when the fact it waits for came while the plan was asked ([5e3c439](https://github.com/develar/branch-deck/commit/5e3c43902381352d13212e03061d37ebd6495b92))
* **sign-in:** a sign-in of another request ends the one that runs instead of joining it, Save Token waits for the browser sign-in's start ([3ec1b90](https://github.com/develar/branch-deck/commit/3ec1b90a9f1c98e80407388262a72586312ef315))
* **sign-in:** Cancel Sign-In beside the starting browser sign-in of YouTrack, the cancel the hover of Save Token names ([cdf3db8](https://github.com/develar/branch-deck/commit/cdf3db8d45315cf08821bc660c35fc3226d2d0d3))
* **sign-in:** Save Token says why it waits while the browser sign-in of YouTrack starts, and an e2e step holds that start ([f87128d](https://github.com/develar/branch-deck/commit/f87128d013c00a5b8427669c16883bba88a92d52))
* **warm-start:** a push after a failed first sync is tested, a reload ends no run, the close of a stack pull request waits for the first sync ([f127681](https://github.com/develar/branch-deck/commit/f12768104de9c9febcd82e9a45564371fc25bc48))
* **warm-start:** a reload ends the first sync it never saw, a failed first sync names its error, the close of a stack pull request is Rust's ([0541736](https://github.com/develar/branch-deck/commit/054173684c3ab77eaf3a51681e8beae9e96e8c26))
* **warm-start:** the merge waits for the first sync, the engine refuses a remote intent on the frame, an unseen first sync ends in the window, the identity alert comes back, the start seeds only the prefix of now ([ceae0fa](https://github.com/develar/branch-deck/commit/ceae0fa5fbc4433854b10dd1958f6dfd1b143d40))


### Performance Improvements

* **lock:** amend, issue reference, unapply, reapply, the undos, move-hunk and the start of a resolve session compute before the repository lock ([c17310e](https://github.com/develar/branch-deck/commit/c17310e83b8c53d53907b6110bc8e03cb56fb15b))
* **lock:** the regroup, park, squash and fold cores compute before the repository lock, which holds only their witness and their write ([22af2b5](https://github.com/develar/branch-deck/commit/22af2b5919ceb5278a55da574ba11f6b15352eb3))
* **row:** the tooltips, popovers and the "⋯" menu of a row mount at their first hover or focus, and a table has one context menu for its rows ([f262b09](https://github.com/develar/branch-deck/commit/f262b090bd5f8cf1bd52f954817f49ad0f12b4c2))
* **session:** the end of a sync goes with the view of its robots, and a frame keeps the landing needs with their inputs ([116b0e9](https://github.com/develar/branch-deck/commit/116b0e9dfb26db812afd29c4852567bb4cccdf3c))
* **warm-start:** the quit of the E2E server waits for the frames, and perf:table measures the whole warm start ([60d1091](https://github.com/develar/branch-deck/commit/60d109165d70b7035a6a7622c6bc595e570fec09))

## [0.36.0](https://github.com/develar/branch-deck/compare/v0.35.0...v0.36.0) (2026-10-28)


### Features

* **lease:** bd host snapshot, pack and apply are the git of a client of a remote run, and the scans build the commit of a worktree from its files, without an index copy ([8d4b379](https://github.com/develar/branch-deck/commit/8d4b3790bc027e8fc51798737c97ec3eb7eedb91))
* **lease:** bd lease host have, ingest, show and git answer the git of the runs of a host, so yonderd starts no git ([b7d721d](https://github.com/develar/branch-deck/commit/b7d721dfffd39c344a77a66c2460c26d611c7a48))
* **lease:** bd lease host lend --wait waits for a host slot in one call, and a give-back starts the maintenance of branchdeck.leaseMaintenance ([7ab4b33](https://github.com/develar/branch-deck/commit/7ab4b3380af6e083759f76b4342fa0b2bafaadae))
* **lease:** bd lease host snapshot and changes scan the slot of a run in a copy of its index, in the untracked mode of the repository, and stream the patch into a file ([10f4939](https://github.com/develar/branch-deck/commit/10f49392e2d6611eb3cf166ee98bc2bf2947f8a8))

## [0.35.0](https://github.com/develar/branch-deck/compare/v0.34.0...v0.35.0) (2026-10-28)


### Features

* **activity:** Activity reads the journals: the operations of the app and of bd from the journal of their repository, what only the page knows from the journal of the app data directory, no window keeps a log ([e55efb1](https://github.com/develar/branch-deck/commit/e55efb15370a23267aaf3306b11d7085ce2cb9d5))
* **activity:** the Activity window reads the journals itself, the operations of agents show behind their chip, and a journal that can't be read is marked ([c2ff878](https://github.com/develar/branch-deck/commit/c2ff878a2cbbf332193b0236b6bdeaae6d1fd0dc))
* **bd:** `bd lease pick` refuses a tree that no green build or test recorded, where `.branchdeck.toml` sets `pick_requires_check` ([3aad103](https://github.com/develar/branch-deck/commit/3aad103df1dd66623c0d28aa4dd675e53fac9f9f))
* **fetch:** a fetch of the baseline waits for another fetch of its tracking ref, of any process, and takes its result ([5086252](https://github.com/develar/branch-deck/commit/508625254143d391131be4a00fcd02f0a804857d))
* **lock:** the operations of one process wait for each other in its line before the repository lock, never locked; the step of a wait for the lock names its holder ([466de52](https://github.com/develar/branch-deck/commit/466de52ecacf7467fe4895243c00879206c8dd13))
* **operations:** a start whose answer was lost is never sent again and holds its subject for every process until Patronus settles it or the user forgets it ([e43e134](https://github.com/develar/branch-deck/commit/e43e13428baa945e3b02af0ea7f88dcab4ed7d24))
* **operations:** a window watches the operations registry of its repository, shows what bd runs on its rows, and syncs after a mutation of bd ([1a05a48](https://github.com/develar/branch-deck/commit/1a05a480b679de60458113ec16a01e60579c4156))
* **operations:** every operation of the remote that ended goes into the journal of its repository, the app's and bd's alike, with what it cost, and bd prints the operation_id of its run ([7f77ffd](https://github.com/develar/branch-deck/commit/7f77ffdf312d94f3d0f492cc2ecb83fa0b2b0a67))
* **operations:** the operations of the remote are recorded in the operations registry of their repository, and one that another process runs makes the same one of bd or the app busy ([e3c2cce](https://github.com/develar/branch-deck/commit/e3c2cce10011a106496b6fc104324bf08a031337))
* **operations:** the record of an operation counts the requests that joined it, so a test waits for the second click instead of ordering the clicks by a step ([b7d9b3a](https://github.com/develar/branch-deck/commit/b7d9b3a77796ec3278440c56f1c7226d91d678fd))
* **reviews:** one field filters every section of Reviews by the words typed and adds a pull request by its link ([f0edb30](https://github.com/develar/branch-deck/commit/f0edb30f5a783788162627baffb4499d7fff95e1))
* **reviews:** only the user's moves stand out in Reviews, the rest muted behind Show N More, the title before the meta ([ea3a582](https://github.com/develar/branch-deck/commit/ea3a582bbebad7fd2b0243c7a6e0a6feeee465e5))
* **reviews:** the Reviews view shows every pull request the user takes part in on GitHub and one added by its link, the actions of a pull request to review decided in Rust ([244b09c](https://github.com/develar/branch-deck/commit/244b09cbd310443329160779f5ce4031dd22ced8))


### Bug Fixes

* **bd:** in Claude Code the skill enters a lease with a cd, since EnterWorktree asks the user on every lease ([abb8795](https://github.com/develar/branch-deck/commit/abb8795da51fb08ca9ed832877ea7a9a7353720a))
* **e2e:** the branch review test compares the view versions of the two windows in one poll, as either window may hear a patch first ([7194272](https://github.com/develar/branch-deck/commit/71942721140ec158049d5aa6a7f239cd4a773cfd))
* **e2e:** the starts of a stacked branch from its seven surfaces are two tests, so neither nears the timeout under load ([1226609](https://github.com/develar/branch-deck/commit/1226609aae3ea77316d14bf55333d04c38619c66))
* **e2e:** the test of the approvals of a small stack's whole stack checks its ask after the release, as it may wait in the queue behind the held asks of the branches ([c436e4a](https://github.com/develar/branch-deck/commit/c436e4a279df4f1e76c1ce522614580771ff1b14))
* **e2e:** the update progress test measures the width of the button once its transition ended ([e4dd111](https://github.com/develar/branch-deck/commit/e4dd11193068c4786f8771dbed6c9e8b9b26de56))
* **lease:** git's fsmonitor daemon is no process of a run, so a give-back leaves it and the next status costs what the run changed ([2ff3120](https://github.com/develar/branch-deck/commit/2ff3120996646e1c1c1e2af1d41b6efc0f0816dc))
* **operations:** a lost start is proven absent only by a list the reconcile asks itself once it settled, a read of Activity asked while one runs waits for the next ([44c53c4](https://github.com/develar/branch-deck/commit/44c53c48893c31647b5c2d6277d08d0bc92f3101))
* **operations:** the heartbeat keeps the records admitted while it waited, a lost start settles only by a list asked once it settled, an error of an operation shows where it ran, a slow journal shows once it answered ([d76b918](https://github.com/develar/branch-deck/commit/d76b918a4858e23fb696ce3bf10c55bb43f87342))
* **operations:** the robot a reconcile finds goes into the sessions and no kept list hides it, the lost starts of a prefix settle by one list since the oldest ([86b6979](https://github.com/develar/branch-deck/commit/86b69795d182773710fc09672142e22de4813eb0))
* **patronus:** the failure of a robot a start replaced, told after the start, leaves the toast of the start ([d03930e](https://github.com/develar/branch-deck/commit/d03930eec3fdbc65f423cc6112a94f74c6261e98))


### Performance Improvements

* **lease:** a clean slot moves to its commit by the diff, and `bd lease host checkout` moves the slot of a run, so no move stats every file ([835375a](https://github.com/develar/branch-deck/commit/835375a51a83c6d7c54c0b9c09ffde840e850c1e))

## [0.34.0](https://github.com/develar/branch-deck/compare/v0.33.1...v0.34.0) (2026-10-27)


### Features

* **app:** a Safe Push starts through execute(Land); safe-push-start, landing-gate, target-conflict and their IPC removed ([37a73f3](https://github.com/develar/branch-deck/commit/37a73f36b8f64c719c10d7996179e0f3465d7769))
* **app:** the push of a branch is execute(Push); git/push.ts, unapplied-push.ts, new-pull-request.ts, usePushButton.ts and push_branch removed ([462e081](https://github.com/develar/branch-deck/commit/462e08127460584835a9cf106b7892d8cdcd133e))
* **app:** the pushes of a stack are execute(Push) by push_plan; stack-push.ts, push-up-to.ts and push_branches removed; operations.md rewritten ([09cbe18](https://github.com/develar/branch-deck/commit/09cbe1880330c26bc424d1130883805e6d6f20be))
* **bd:** a conflict of `bd lease pick` comes back to the lease as a resolve session ([6f6edfc](https://github.com/develar/branch-deck/commit/6f6edfcb1a689b5c4863c7bd46a5c46ae6c4e7bc))
* **bd:** a lease names where its commits land, and `bd lease pick` lands them there ([cb71e01](https://github.com/develar/branch-deck/commit/cb71e01ef5cb402d65bfa1d0515da521590f9808))
* **diff:** an added or a deleted file shows its one side, as the one-sided viewer of IntelliJ ([a9602c4](https://github.com/develar/branch-deck/commit/a9602c406622c45a05eb5758b9cfe5f9e403fded))
* **lease:** bd lease host lends, gives back, fills, reclaims and shrinks the host slots for the remote-run agent of a host ([25709c0](https://github.com/develar/branch-deck/commit/25709c0a33a1901767d00d702884659205f666b4))
* **operations:** ClosePullRequest and CloseLandedPullRequests as intents; close_pull_request and landed-stack.ts removed ([9756a52](https://github.com/develar/branch-deck/commit/9756a5210481ad118f32fd1bb77f63f030485035))
* **operations:** CreatePullRequest and RequestReview as intents with their push step; create_pull_request, wait_for_github_branch and request_pull_request_reviewers removed ([63e4382](https://github.com/develar/branch-deck/commit/63e4382e175fb8565c37580341e298f3248e4dd5))
* **operations:** execute(Land) runs a Safe Push or a Dry Run by its plan: witness, freeze, retarget, cancel, push, start ([e6761d6](https://github.com/develar/branch-deck/commit/e6761d6777f8af75e830879cdfdd4899a9f077d8))
* **operations:** prepare(Land) answers the plan of a start; the popover reads plan.confirmations; decide_land removed ([590967c](https://github.com/develar/branch-deck/commit/590967cf5d8636d36cc645737e0cf28a5da54835))
* **operations:** RestartRobot, CancelRobot and Retarget as intents; patronus-actions.ts, restart/cancel/status/retarget IPC removed ([5dc1702](https://github.com/develar/branch-deck/commit/5dc1702d0ab069870b77bac2899e887062188d24))
* **operations:** SetIssueState as an intent, its undo the same intent; set_youtrack_issue_state removed ([3594f2e](https://github.com/develar/branch-deck/commit/3594f2ed48f3f3858ae814ffc2bf1e80df60e945))
* **operations:** SubmitReview as an intent with its Safe Push; review, head and /patronus comment IPC removed ([ed610f3](https://github.com/develar/branch-deck/commit/ed610f39c60fa6d3d3ed450b81968c61f0345d28))
* **operations:** the operations crate, the intents and plans, domain_policy::admission and the in-process registry ([16a4d46](https://github.com/develar/branch-deck/commit/16a4d46221bf26378e8af4f26a76d1a946f629d9))
* **operations:** the pushes of a stack are planned by push_plan: Push Stack, the button, Push with Children, Push Up to Here and the stack branch of a whole stack ([4cb9e04](https://github.com/develar/branch-deck/commit/4cb9e0427e5b21ecc36dd023430819df91ec4a3c))
* **pick:** Pick Remote Commits takes the commits of others on a remote branch into the branch ([23cb5d0](https://github.com/develar/branch-deck/commit/23cb5d0a7c5b2bd5ecf1f97f878926562874b67f))
* **review:** the scopes of the stack bar are a toggle group, and the sidebar gives the commit subject the width ([2eb9ade](https://github.com/develar/branch-deck/commit/2eb9ade2d2a1f0650297135408679b90e5ca9131))
* **sync:** a pull request whose head moved past its remote branch fetches it, and the status names the commits of others ([de84cc4](https://github.com/develar/branch-deck/commit/de84cc43654798b94f054741200f17466443e1d1))
* **ui:** an up to date branch offers Push with Children in its row while branches stacked on it have work, and the overview names what its count counts ([4e15a2c](https://github.com/develar/branch-deck/commit/4e15a2c518ac5a2b8c6ad1813e5384e3deeb9050))
* **ui:** the normal state of a branch row is quiet, so the rows that need the user stand out ([336eda3](https://github.com/develar/branch-deck/commit/336eda3b33ecdf5fa0e41eb648ac25b0d15cf766))
* **ui:** the views of the main window, the chips of a filter and the layouts of a diff are the stock toggle group ([692c4a5](https://github.com/develar/branch-deck/commit/692c4a519b75627abc75d384b5f1e7762f59d2b2))


### Bug Fixes

* **bd:** the error code table of the exit-code test names needs_push ([fb8b909](https://github.com/develar/branch-deck/commit/fb8b909bcb717d62c269027ccdca77a2637702b0))
* **lease:** a give-back never stops a process that started in the millisecond of the lend, before it ([7e72de1](https://github.com/develar/branch-deck/commit/7e72de1045f40e20ffeaabd1f5f8006fa1968001))
* **lease:** a host slot counts the generations of its files, and a lend of a pid whose start a sandbox hides passes ([11a5c2c](https://github.com/develar/branch-deck/commit/11a5c2c21d994a55fc1907ddc480a0b38d83e07a))
* **lease:** a host slot moves its generation before a give-back discards or a clean deletes, and a gone pid refuses a lend on Windows too ([55232ef](https://github.com/develar/branch-deck/commit/55232efa59901ff63e1aa99ff61440c7ca349157))
* **operations:** a queued operation runs on the plan its wait left; pushes count the user's commits, a stack push asks first, bd push reads the remote before its lock ([79dc2af](https://github.com/develar/branch-deck/commit/79dc2af45335eaacbd3fe5aa9591ee8062b9963d))
* **push:** the Force Push of a stack push that asked leases its branch on the remote head the row shows at the click ([d3ead71](https://github.com/develar/branch-deck/commit/d3ead71691cd33de0c179d963f0965aca647146f))
* **push:** the Force Push of a stack push that asked runs it again on that drop, never forced; a stack branch's push counts its members' author ([58efbd0](https://github.com/develar/branch-deck/commit/58efbd004381e74f3800403097706cbc0f395deb))
* **test:** the atomics of the process group test are imported only where it compiles, so Windows clippy passes ([ed992b1](https://github.com/develar/branch-deck/commit/ed992b1cb3bf36f79674302158c9c61f922e3eff))
* **test:** the bare origin of the stack push fixture commits as someone else of its own, so a runner without a global identity makes their commits too ([bc3b62f](https://github.com/develar/branch-deck/commit/bc3b62f0f7482d401f47fa86a15c37f94d213f7f))
* **test:** the forced push of the queued push test is clicked once the push runs, so the registry admits them in the order the test means ([64bba3b](https://github.com/develar/branch-deck/commit/64bba3baf5ca3ffac6f7d9e1a675367d950c71b0))
* **test:** the lease pick tests compare the lease and its home as paths, so the forward slashes of git on Windows pass ([6ddf346](https://github.com/develar/branch-deck/commit/6ddf3464adf5b8066f24904facd1fd8c27bceef0))
* **test:** the lease pick that conflicts gives its two commits subjects of their own, so the update never pairs them by the second they fall into ([48fbf59](https://github.com/develar/branch-deck/commit/48fbf599ecc9e7c9950a47c55afddc1e049ae474))
* **test:** the session tests find the patch of an answer by its version, not as the last one ([112cda4](https://github.com/develar/branch-deck/commit/112cda406e907b8f21d40aa86d84f3ea40426474))
* **test:** the tests of a Safe Push by comment move the clock only while the start waits on it, never while GitHub answers ([f9b4cbb](https://github.com/develar/branch-deck/commit/f9b4cbb199233b0382673d9ad643d46b2b34e8ff))
* **test:** the tests of git, the child processes and the sync give their commits dates and wait for the event they mean, not for a pause ([5135ad0](https://github.com/develar/branch-deck/commit/5135ad0190b90a9b8d735b4aa1d0ab4e80a63d4b))
* **test:** the tests of GitHub, YouTrack and Patronus wait for the event they mean, not for a pause ([6736589](https://github.com/develar/branch-deck/commit/673658994adc48eeb81d492334506d1c96627a93))
* **test:** the tests of the diffs compare without the wall-time limits of the views, so a loaded machine gives them the same blocks ([6ab0e16](https://github.com/develar/branch-deck/commit/6ab0e165155e63780be85c71b11240f7c5e2a937))
* **ui:** the pressed item of an option set has the selection tint of the app, not the faint stock muted ([f77ed04](https://github.com/develar/branch-deck/commit/f77ed04c70774b69695a2c7bdc89123628cf33ed))


### Performance Improvements

* **page:** the hooks of a row wake only for their own part; the CPU profile of the first sync of perf:table ([c10fb78](https://github.com/develar/branch-deck/commit/c10fb78713e356c2da052599e0b5b708f5b67720))

## [0.33.1](https://github.com/develar/branch-deck/compare/v0.33.0...v0.33.1) (2026-10-26)


### Bug Fixes

* **bd:** the push over a moved remote checks its output against the whole schema, as bd schema --all prints it since the index ([50ee1a9](https://github.com/develar/branch-deck/commit/50ee1a9fefff7b5a96f36b1d433b2487cea3ee5a))
* **e2e:** the create pull request test that GitHub refuses fills the title once the dialog has the text of the branch ([69f62f4](https://github.com/develar/branch-deck/commit/69f62f4ea3dab9f0cc2780920ffd34f70eda52a9))
* **policy:** a start pushes what its decision pushes, one rule for the app, the guard and bd (s8-15) ([35ac987](https://github.com/develar/branch-deck/commit/35ac987089b90d4df054caea6730d7e792a4ee46))
* **policy:** a start that skips the approvals waits for the reasons of the subject, its gate passes what the baseline landed (s8-15 review) ([74ece17](https://github.com/develar/branch-deck/commit/74ece1714aab89c25442dc6b7d34e0ab5afc7da9))
* **policy:** the pushes of the rows read what the table of the sync has in the baseline, as a start's decision and its gate (s8-15 review) ([8f85968](https://github.com/develar/branch-deck/commit/8f85968f9607026e9b410b94a9823941822f9b5e))
* **session:** the view sends the order once, the page splits it into the rows of each section by the structure ([e1f2b98](https://github.com/develar/branch-deck/commit/e1f2b98939214cb24063b67277741563c63a75ee))
* **test:** a view derived again after its failure is waited for with its landing needs, which give each branch its entry ([f856a0e](https://github.com/develar/branch-deck/commit/f856a0e95e21a32951d84ac8ff108e3bdc3112b7))
* **ui:** a field draws the IDE control border as the button joined to it, only a toggle keeps the 3:1 edge ([21e7e18](https://github.com/develar/branch-deck/commit/21e7e1835040e3dd708c88741cf21b595d95fb85))
* **ui:** without Patronus a running push is the push made, the node of its row waits from the click ([4b0e5f4](https://github.com/develar/branch-deck/commit/4b0e5f465dd064758da3ee83da2690f9bae80103))


### Reverts

* **ui:** the look goes back to 0.32.0, before the six theme commits of October 25 ([3ae0eae](https://github.com/develar/branch-deck/commit/3ae0eae1830b2ca470e221bf2347979724d7a83d))

## [0.33.0](https://github.com/develar/branch-deck/compare/v0.32.0...v0.33.0) (2026-10-25)


### Features

* **bd:** bd help agent is a 10 KB core, the outputs and refusals of a command in its --help ([173c206](https://github.com/develar/branch-deck/commit/173c20603ae7766d179d876a48f8ac4359c4bd61))
* **bd:** bd schema without a name is the index of the commands, bd schema &lt;command&gt; their schemas ([6c55202](https://github.com/develar/branch-deck/commit/6c552027f642e512a40c1384dbec096249a09468))
* **bd:** every refusal names the condition of its bypass, and the error names its next steps ([6197f2b](https://github.com/develar/branch-deck/commit/6197f2b106dab6d4c96b0ef4c131bceef2ec7a95))
* **bd:** the round of a twin drops its commit with --landed, and bd says when to ask the user ([d67df12](https://github.com/develar/branch-deck/commit/d67df129e448c68a9348e4c797f6ad3c055a376c))
* **bd:** the skill carries the isolation rules a repository repeated: a lease is the only worktree, also when bd fails, and a sandbox writes only its path ([01e8461](https://github.com/develar/branch-deck/commit/01e846197cc47b15307081e15b719d523a759b82))
* **onboarding:** no empty window while a sync runs, a failed sync not repeated on every focus, agents on the way to the first branches ([17ae011](https://github.com/develar/branch-deck/commit/17ae011fa0ee844797998a417f8b8099a2dbab95))
* **prompt:** the conflict prompt asks the user only where bd says ask_user ([8dcf0ca](https://github.com/develar/branch-deck/commit/8dcf0ca8f48a9d2d8ccbdfe72d1c32327c4be59a))
* **ui:** an unchecked checkbox and switch have a 3:1 edge, the control-edge token; text fields stay filled ([bef6b60](https://github.com/develar/branch-deck/commit/bef6b607658c7e88a61d370b2e6be016b47036a5))
* **ui:** the theme tokens map the Islands variables that the IntelliJ monorepo generates, with a contrast test ([482f31a](https://github.com/develar/branch-deck/commit/482f31a35155bbad343c64a3cbe6f3933707b199))
* **ui:** the ui primitives move to the base-mira style: 28px controls and bordered fields as in the IDE ([e2b689d](https://github.com/develar/branch-deck/commit/e2b689d4ee6e09a7f78132a95643b0f4fe31e2a1))
* **update:** a ladder of proofs leaves out the landed twins, and the check keeps one replay plan ([04cdc8b](https://github.com/develar/branch-deck/commit/04cdc8bc46de4ada82bb52f684c0cec3d7343fab))
* **update:** the check names the first conflicting commit, and the session opens its round there ([b1c2323](https://github.com/develar/branch-deck/commit/b1c23236c2b09dace80b4f4ad4726cb8301f0362))


### Bug Fixes

* **e2e:** the mock script polls for no mockIPC, which starved the Playwright clock of a window just opened ([f63ddb9](https://github.com/develar/branch-deck/commit/f63ddb9f373e9b693936304b55a909c1a6e09906))
* **e2e:** the press of a start or a restart goes into its answer wait, and a restart waits for each step of its chain ([8bd354a](https://github.com/develar/branch-deck/commit/8bd354a31276534926bf7fea119fa3598858e6b6))
* **e2e:** the push toast journey pushes through the test server, so no page answer is added to the pin ([f3d0fa0](https://github.com/develar/branch-deck/commit/f3d0fa0eca1523023727275abf841acfc7b24dea))
* **push:** a click on a push leaves its hover open, also a click half a second after the hover opened it ([6b48b11](https://github.com/develar/branch-deck/commit/6b48b113c30ea655a6324b800ab9bffb08ddc42e))
* **review:** an answer with the requests prunes the review refs once per refs kept, not once per poll ([b769890](https://github.com/develar/branch-deck/commit/b7698906bfd89764e6006b387b0191e833a14380))
* **scan:** the output table of `bd schema` is no push of a git ([bf3db0b](https://github.com/develar/branch-deck/commit/bf3db0beabe46f2438bd8ab359f29b7d21af0328))
* **screenshots:** the pull requests of the README are of the signed-in user, the only ones the fake GitHub answers ([1e4b371](https://github.com/develar/branch-deck/commit/1e4b371593fd4f3b0097e78c4ec4ed49c579edad))
* **ui:** a hover description follows the pointer: the click of its trigger does its action, never pins or closes it ([dd9c73b](https://github.com/develar/branch-deck/commit/dd9c73bfc097a8076675165bc74ef369d4a65ca7))
* **ui:** outline buttons draw the IDE button border, xs controls are 24px, menu labels are text-xs, the Settings sidebar selects as an IDE list ([383fbcb](https://github.com/develar/branch-deck/commit/383fbcbe916a491d7b1a5e4aedccc0aa12755263))
* **ui:** the shortcut of a menu item is text-xs muted, as its group label ([dbdfb28](https://github.com/develar/branch-deck/commit/dbdfb28d6cb9041ed05540a73d5419ce9284f6af))

## [0.32.0](https://github.com/develar/branch-deck/compare/v0.31.1...v0.32.0) (2026-10-25)


### Features

* **lease:** the host slots of bd host: plain leases of bd-host/&lt;n&gt; that a lend table lends to one run at a time, gives back, cleans and shrinks ([e4c704c](https://github.com/develar/branch-deck/commit/e4c704c048856b3e080132f538d6d7d5974dcb04))
* **push:** a push that adds more than the push size limit is refused before it is sent, naming the files ([1f1c522](https://github.com/develar/branch-deck/commit/1f1c5226ae2e21ed7e9f2dcb9bbdb44cca7076f1))


### Bug Fixes

* **test-server:** the session route tests wait for the landing needs before they count the patches ([be80637](https://github.com/develar/branch-deck/commit/be806374941ae30d6cad3eed4a4fac16a47decd3))
* **toast:** one toast per event of an object, updated in place by its later states ([d3bd79c](https://github.com/develar/branch-deck/commit/d3bd79c5d04987ccb26d7fd0de6f73f79ba2e34b))
* **windows:** the app's git and other CLIs open no console window ([a371a50](https://github.com/develar/branch-deck/commit/a371a50a06e753d04cd375b19a1d070af786f360))

## [0.31.1](https://github.com/develar/branch-deck/compare/v0.31.0...v0.31.1) (2026-10-25)


### Bug Fixes

* **push:** a push the remote refuses says why, as the remote said it ([7d058fc](https://github.com/develar/branch-deck/commit/7d058fc0bc70c6459d3a2fa222f8acd5d8b74692))
* **remote-status:** the push times of a push read only the remote branches that exist ([2226ee8](https://github.com/develar/branch-deck/commit/2226ee8ca64db86608a225e14608e8f9cd0ab005))
* **settings:** a failed save reports its error before the pass ends, so a flush returns after the report ([4d9ee9b](https://github.com/develar/branch-deck/commit/4d9ee9b9e4552f87374276aa0eba38adcefac2cc))

## [0.31.0](https://github.com/develar/branch-deck/compare/v0.30.0...v0.31.0) (2026-10-25)


### Features

* **dev:** heavy checks run on the Mac Studio through yonder, on the exact working tree of a lease ([80bdfe5](https://github.com/develar/branch-deck/commit/80bdfe5387d69043817e642e44059aa01db4664c))
* **facts:** the details of a robot a window shows are a fact of the session, read while it demands them; each test repository's sessions age on a clock of their own ([f0f6c02](https://github.com/develar/branch-deck/commit/f0f6c021fa3a93c2505c6a135d0176825c55c3c2))
* **facts:** the pull requests, the rules of their bases and the merge profiles are facts of the session, ordered by seq against the app's own writes ([fc91cc0](https://github.com/develar/branch-deck/commit/fc91cc0fae5e8e97f3abc73774bb31ada705a632))
* **facts:** the review readiness is a fact of the session: the page applies its answers and tells what it needs and shows; get_branch_review_readiness is gone ([6747075](https://github.com/develar/branch-deck/commit/6747075ca91de5f7d4430ccb54cf6a4fb4d6f64a))
* **facts:** the review requests of others are a fact of the session, with the news of the new ones; no store or hook polls on a timer of its own ([148abc5](https://github.com/develar/branch-deck/commit/148abc5ad0360ac4b12ab377e1df5e5701219938))
* **facts:** the session asks the review readiness of the subjects its windows need, a queue by demand with the kept answers first ([06f0478](https://github.com/develar/branch-deck/commit/06f0478de9b2be88e182112727f14397eef572ca))
* **facts:** the session asks which running robots will fail and why the failed ones failed, and tells their merges and failures as news ([014b7f0](https://github.com/develar/branch-deck/commit/014b7f03692bece8c7dfc054d2c3598ebfb74b81))
* **facts:** the session lists and polls the robots of Patronus on its clock, the page applies them from the view ([c503292](https://github.com/develar/branch-deck/commit/c503292ff49f960816189bc087edd09643a7cf90))
* **policy:** domain-policy holds the matching of a robot to a branch and the refresh rules of the remote facts ([bb26876](https://github.com/develar/branch-deck/commit/bb268769979b083dc890eb98b100fec88a9d22f4))
* **review:** the review window subscribes to the session of its repository for the tips, the baseline and the stack commits ([9351beb](https://github.com/develar/branch-deck/commit/9351bebbb7171c39db90684b6540309fe0d4b4ef))
* **session:** a push outcome and the deletion of an archived or unapplied branch reach the session as a patch ([c59be10](https://github.com/develar/branch-deck/commit/c59be10ab0a9bf74a6e949611225f41a0a7ed541))
* **session:** the app and the E2E server host the sessions: open, snapshot, subscribe on a channel, focus and sync ([0ed5917](https://github.com/develar/branch-deck/commit/0ed59174129a00768e4451c9fb89956a572ad842))
* **session:** the facts of a session carry a seq and a state, the session keeps the table of its last sync, and a focus after its own push syncs nothing ([c4d9a0d](https://github.com/develar/branch-deck/commit/c4d9a0d10d5611f71f0fc0daeecb378e8ed12e72))
* **session:** the page applies the view and the patches of its session; sync_branches and the SyncEvent channel are gone ([a964287](https://github.com/develar/branch-deck/commit/a964287fda2d8e00ccb713c4a4c6ff13ab29bf59))
* **session:** the session matches the robots and derives what they land, landed and hold, with the landing needs as a fact; get_repository_view, the repository views and the page's matching are gone ([58127a7](https://github.com/develar/branch-deck/commit/58127a7df76f6f1305d8e30af3b54d2bf91beaf6))
* **session:** the sessions of the process own the table of a worktree: the actor, the sync schedule, tickets and their life ([4697929](https://github.com/develar/branch-deck/commit/4697929f0eabf321a30a761a269eac6a6368fb89))
* **session:** the table state folds the sync events into the parts of a view, patches by part, SyncReport.retry, Clock ([0d10438](https://github.com/develar/branch-deck/commit/0d10438354cb996bf1d0f7e62a93bd31f445ad63))
* **session:** the window tells its session what it shows, and the clock of the sessions can be advanced ([69ebafd](https://github.com/develar/branch-deck/commit/69ebafd5b94bef5a3b6302b61090098711420bf4))
* **session:** the window's focus goes to the session, which syncs by the setting Rust reads ([5651589](https://github.com/develar/branch-deck/commit/5651589e561668bf3c6e52de92dc94b138635eb5))
* **test-server:** a test holds the answers of the fakes, so it sees the page before them ([d27cfe3](https://github.com/develar/branch-deck/commit/d27cfe3ba9be8afec664470551b35805c5078a43))


### Bug Fixes

* **branch:** a late answer moves no column on a quick machine: the widths as laid out, the floors dropped on what is laid out, no first push before its landing is known ([c468ef1](https://github.com/develar/branch-deck/commit/c468ef1da93173e1d381c326a11c43d706d57182))
* **branch:** a refresh GitHub failed for a while keeps the last listing, and Patronus's starts wait in the preview and the review window ([4111aae](https://github.com/develar/branch-deck/commit/4111aaed6e7cdca595fe5e0dd02ef1c68a7b3c9d))
* **branch:** late facts move nothing under the pointer: the header holds its width, the view the layout of its last start ([3616adf](https://github.com/develar/branch-deck/commit/3616adf01c6f8d89bc7ea3957e94823eb1165c00))
* **branch:** the next step waits with Checking… for a fact no answer told yet, never offers the step a later answer turns ([b7d5a25](https://github.com/develar/branch-deck/commit/b7d5a25c36e51b8c648b8434a12344651df2ef41))
* **e2e:** a popup is in place from its first frame: the zoom and slide in are off in the tests ([c22bb56](https://github.com/develar/branch-deck/commit/c22bb56b7ea1a5146d89ded8a45e37ca4ada1477))
* **e2e:** a push the page answers after its test ended asks the session of a deleted repository nothing ([aebdcac](https://github.com/develar/branch-deck/commit/aebdcac28926893d82f8bea70dabd3675997f019))
* **e2e:** a start waits for the answer of its start, and a next step for each fact it waits for in turn ([c0b0331](https://github.com/develar/branch-deck/commit/c0b0331003d3a662f0b9b31896946a9ec3219483))
* **e2e:** a test acts on a Safe Push once its step is known, as the user can ([faea125](https://github.com/develar/branch-deck/commit/faea12524b039d6168ae7dedae9b5b0461fa92f7))
* **e2e:** the gap between the push and "⋯" of a row is read once the columns are laid out ([2adfca4](https://github.com/develar/branch-deck/commit/2adfca407e7d8a23cf6caa2b2810474bcf8cdea4))
* **e2e:** the late facts and the facts without an answer set the pushed remote status by the sync overrides ([89c30e7](https://github.com/develar/branch-deck/commit/89c30e7675cd5119333bee21f948f7fcad6b61b7))
* **e2e:** the revision fixture resolves the ref with the span of its request ([d5525f0](https://github.com/develar/branch-deck/commit/d5525f06c4d24a39a7a838f99d7254d07069ed53))
* **e2e:** the robots of a test are hovered once their steps are in: a step that answers late moves the chips under the pointer ([04c69e7](https://github.com/develar/branch-deck/commit/04c69e777544fa4935e8a87e371f4dfc49d01c6c))
* **e2e:** the S of the branch filter test and the preview layout test wait for what they act on ([9be79a7](https://github.com/develar/branch-deck/commit/9be79a7277b055fd50e2470bb7b2452dfd312aae))
* **e2e:** the starts of stack-island, whole-stack, stacked-branches and the landing overview wait for their answer ([13c1535](https://github.com/develar/branch-deck/commit/13c153505ac1d310da252371a6e7215d33849c4c))
* **e2e:** Update Project and a rewrite of the Activity tests wait for each step of their chain, not for all within 5 s ([9340e3b](https://github.com/develar/branch-deck/commit/9340e3bf912d8847bc071c976062c1759897ac97))
* **git:** a write of the index waits for another process's index lock and removes an ownerless one ([9ef8908](https://github.com/develar/branch-deck/commit/9ef8908d74aaa4100a8eface597f1e3a7e09a195))
* **next-step:** a failed read decides no start, the landing needs are waited for, and late answers move no line ([b35ca10](https://github.com/develar/branch-deck/commit/b35ca10256189bd8de6432c7ed91331398129b4c))
* **next-step:** the surfaces beside the rows wait for the same facts, and a failed view, list or sign-in read decides nothing ([f9243d9](https://github.com/develar/branch-deck/commit/f9243d937243f4501b114aceec82f3afde58da97))
* **session:** a late answer of the session of a prefix the window left keeps its subscription, and one made again keeps Sync busy ([259ca45](https://github.com/develar/branch-deck/commit/259ca45ff7435da14b2627f96560acbe66c8216c))
* **session:** a sync asked before the window subscribed opens the session itself; a deferral and a switch back show as the session has them ([eb0983d](https://github.com/develar/branch-deck/commit/eb0983de8a6e652b7278e382f87bc5754d65c42d))
* **session:** a Sync refused for the prefix is asked again of the new session, and an answer of another epoch subscribes the window again ([10d4986](https://github.com/develar/branch-deck/commit/10d4986a357fff0072022b83a5e92573ca9cca8b))
* **session:** a sync that reads the notes of its copies resends no commit; the view of the robots is asked again only for another table ([9d7ed00](https://github.com/develar/branch-deck/commit/9d7ed008a54b29cf1ff3523e78c89c096ef865e4))
* **session:** the session actor logs in a root span of its own, and the checks and syncs it starts carry it ([41bd74d](https://github.com/develar/branch-deck/commit/41bd74dc1d6a6e5819677affd67786821cdd66be))
* **session:** the session of a changed prefix syncs, no run builds under a prefix the config left ([02f9792](https://github.com/develar/branch-deck/commit/02f9792a7849463e6f0acf5a4731b271d5ecf6f6))
* **session:** the timer that sweeps the idle sessions logs in a root span of its own ([d27d486](https://github.com/develar/branch-deck/commit/d27d486aeaa974c1585acc51673d1240f9dd584c))
* **settings:** a save of the settings never fails while bd or another reader has the file open on Windows ([ca344a6](https://github.com/develar/branch-deck/commit/ca344a6a09f8bdbcb76a68bc62eba51eeff8be07))
* **stack:** a collapsed row of a stack island hides its commits, as every branch row does ([a0effe1](https://github.com/develar/branch-deck/commit/a0effe1b1442b12ec1b8f7a59ddcf78aec1367e4))
* **startup:** a window shows on the frame its webview presented of its content, its budget counts from its shell, and the deadline of its load never shows a loaded page ([31a7f85](https://github.com/develar/branch-deck/commit/31a7f8546747ba905ac0547d13bcec6bfae5c169))
* **test-server:** a deleted repository goes once the command its release let through ended, and a removal waits out a holder on Windows ([1228e12](https://github.com/develar/branch-deck/commit/1228e12ae68bdca80853e77b04c3637affbdfdf7))
* **test-server:** every command of a route test names its repository, so none runs across its deletion ([f4086e2](https://github.com/develar/branch-deck/commit/f4086e2772852ff63f47556652fdd5d2da77377d))
* **test-server:** every E2E template builds again, and a test builds them all ([0c91643](https://github.com/develar/branch-deck/commit/0c91643010e5c4b74f20cc162978487992226ce7))
* **test-server:** the template builds that the server starts in the background log in its span ([64e42d6](https://github.com/develar/branch-deck/commit/64e42d6c1771818e023353a66f5906868056a094))
* **test:** the update tests import HistoryCommit only on unix, where its one user compiles ([94af333](https://github.com/develar/branch-deck/commit/94af333a5c2ddfdcc75a672785dcb5347be3bc83))
* **toast:** an action that opens a dialog closes its toast, which would cover the footer of that dialog ([836fa08](https://github.com/develar/branch-deck/commit/836fa08842f25094d7efb54e794aae80fb61f610))
* **ui:** reduced motion stops the zoom of the menus, popovers, tooltips and dialogs too ([2d523f9](https://github.com/develar/branch-deck/commit/2d523f9e8e1abfa8b34110845cd08bb868973b60))
* **windows:** a lock record, a lease and a trash directory of a gone process are told apart on Windows too ([b629afa](https://github.com/develar/branch-deck/commit/b629afaf5089745888291038d18c0c0a95aa9842))
* **windows:** a read-only attribute is cleared, not waited for and taken for a process that holds the path ([a0d4664](https://github.com/develar/branch-deck/commit/a0d4664c280a35554cef15a4f41ebdd56489eda8))
* **windows:** the process scan keeps one set of the answers a platform without a scan gives, so lint:cpd passes ([9b48b1f](https://github.com/develar/branch-deck/commit/9b48b1ffda6c9e7b875e52d6933810ca80051bcd))
* **windows:** what a process holds is waited for, named, and never half deleted by a lease ([86528e6](https://github.com/develar/branch-deck/commit/86528e67bc6c1d75bfbc5bf9e20c0c24ed7223e6))
* **youtrack:** the issue popover stays when one move takes the pointer from its link into it ([2d00cc5](https://github.com/develar/branch-deck/commit/2d00cc5f839c32704e9a2046c1a35a32de79550a))


### Performance Improvements

* **bd:** bd commits takes the symbol setting from the config its context read ([20d2b93](https://github.com/develar/branch-deck/commit/20d2b9384c1028893639fa97e3982de12a26cb6e))
* **check:** a check session reads the baseline, its commit and the branch tips from one listing ([3f4f919](https://github.com/develar/branch-deck/commit/3f4f91991da9678240ee640891fe38078ecf3c97))
* **e2e:** a test closes the toast it has read before it clicks what the toast covers ([c40af23](https://github.com/develar/branch-deck/commit/c40af236d15830872d85550b139089e5354a527e))
* **e2e:** the test server serves at once from templates cached per build, a test clones its repository, and global setup builds only a changed frontend ([e179536](https://github.com/develar/branch-deck/commit/e179536d6f6ad6a8dd9636d590907ad7549d595d))
* **facts:** the readiness of a session builds no ask for a subject nothing asks for and it has no answer of ([60f04bb](https://github.com/develar/branch-deck/commit/60f04bb0d4cd70ef1219607574890357a255ae47))
* **git:** an operation reads the directories of its repository once ([e25830b](https://github.com/develar/branch-deck/commit/e25830b7ff3198ebe03f262a0eaaad130d6843f9))
* **patronus:** the start of a Safe Push reuses the landing check of its popover while the refs and the config are the same ([923745e](https://github.com/develar/branch-deck/commit/923745ecb78961db8fa5eb2a5008c574bcd8e011))
* **sync:** a fetch and an update read the baseline and its upstream once ([b4d9928](https://github.com/develar/branch-deck/commit/b4d99285624f861b749958ef7f29671b77fd2244))
* **sync:** a sync reads its directories once, HEAD and the baseline from its listing, and the trial after it takes both from its report ([d636eb8](https://github.com/develar/branch-deck/commit/d636eb83d28f662080a09619e0b08c3b03ac5b9d))
* **test-server:** a route test builds only the templates it asks for, and the CI run of Windows gets an hour ([2e503b0](https://github.com/develar/branch-deck/commit/2e503b03294062873beef97966db8dff348ac7b7))
* **test:** a fixture history is one fast-import ([d73c6ac](https://github.com/develar/branch-deck/commit/d73c6ac7d05b7c95f2027d9d379b9767c020d88e))
* **test:** a fixture repository costs one git process per step ([2727534](https://github.com/develar/branch-deck/commit/2727534a11482740ea34a74641a9ff9d88833167))
* **test:** a test of a failing GitHub or Patronus asks again at once ([66e589b](https://github.com/develar/branch-deck/commit/66e589bb685f143677bbd9f95a20d6c7fc8b0e77))
* **test:** the binaries of the longest tests start first ([e70cb84](https://github.com/develar/branch-deck/commit/e70cb8493a734d188780927f93178af24e2e314c))
* **update:** Update Project takes HEAD's branch from its baseline read ([10cc2ad](https://github.com/develar/branch-deck/commit/10cc2ad658e36c5e218c3b3477306101999101e3))


### Reverts

* **windows:** no process scan on Windows; a held path that refuses its move is named, and the next clean takes it ([854ef80](https://github.com/develar/branch-deck/commit/854ef808c931929635a7cb3ec833386ffb1df797))

## [0.30.0](https://github.com/develar/branch-deck/compare/v0.29.1...v0.30.0) (2026-10-24)


### Features

* **app-api:** the crate app-api with api_error, the one conversion of a core error to ApiError ([f00ce57](https://github.com/develar/branch-deck/commit/f00ce576d29776d7d43bf7929ed55c4a23eed469))
* **bd:** a lease get checks the free space and clones no build output, a return stops only for the processes of other sessions ([b812646](https://github.com/develar/branch-deck/commit/b812646e1cf62ead97ebe57b700cdb17ff6cc6c4))
* **bd:** bd reads the settings of the app through app-settings, and bd status names the source of its prefix ([69762cd](https://github.com/develar/branch-deck/commit/69762cd9e1beb43463dae44d618440a4a88f3d64))
* **bd:** with branchdeck.leaseMaintenance a return starts git's maintenance once the slot is free ([4ecaf1b](https://github.com/develar/branch-deck/commit/4ecaf1bd17845120c1e5e88c10f39c0b8ea6f548))
* **errors:** the page branches by code: canceled, locked with its holder, Retry Without Fetch; lint:arch ([361def7](https://github.com/develar/branch-deck/commit/361def73b91ac51515540c2c625ec6ecb6b164c8))
* **settings:** a sub-window that loads takes the changes of the settings made meanwhile from its load, before it shows ([2ade9cc](https://github.com/develar/branch-deck/commit/2ade9cc1252de72d93f9195c290b066b810a98ac))
* **settings:** every window writes the settings through the one writer in Rust, and applies its changes by version ([78c7180](https://github.com/develar/branch-deck/commit/78c7180141c53f1ecfc7afe100eefed8eaed6966))
* **settings:** SettingsService is the one writer of a settings file, with versions, field patches, a debounced save and flush ([cf9218f](https://github.com/develar/branch-deck/commit/cf9218f5e741501e9f1258b5d90674a16cbf4d64))
* **settings:** the remote family names the repository only; Rust resolves the prefix and reads the new Patronus API ([7327bed](https://github.com/develar/branch-deck/commit/7327bed1d3681942f9155c4d1952302eb2dfd119))
* **settings:** the sync family resolves the branch prefix in Rust; the page shows it and sends none ([b36a2c1](https://github.com/develar/branch-deck/commit/b36a2c10f33c6195f4a01b9990443992bcdba839))
* **settings:** what a sync records of a repository leaves settings.json for repository-state.json ([6c96053](https://github.com/develar/branch-deck/commit/6c96053333498b9c0bf64c87c56a64f966c44655))
* **types:** ApiError, retry classes and the codes internal and canceled; a typed error knows its code ([0983fe0](https://github.com/develar/branch-deck/commit/0983fe043a0c03569f1e0933c090a0bda4773adf))


### Bug Fixes

* **bd:** a clone applies the delete rule below a kept entry, so a whitelist of out/ is cloned as the return leaves it ([fa8e2af](https://github.com/develar/branch-deck/commit/fa8e2af4fb2a19c3fa30d1695e1a4bbae71d25c1))
* **e2e:** a submenu opens by a hover once the menu ended its zoom-in ([0c66d52](https://github.com/develar/branch-deck/commit/0c66d527a27161391e4330b188e2f36e313d7e9a))
* **e2e:** each step of a Safe Push started across a switch of the repository waits for its own command ([70dcaf6](https://github.com/develar/branch-deck/commit/70dcaf62f6b02e8d2e1d22e4a52c03d6985018f4))
* **e2e:** the divider test measures a row in one step of the page, and the AI test waits for the main window to hear the change ([cb24b4e](https://github.com/develar/branch-deck/commit/cb24b4e6c62f4ecfd593f2851b08cd48bc1a75e9))
* **e2e:** the dragged row keeps its place in the content of the list, which the drag may scroll ([7f2fc39](https://github.com/develar/branch-deck/commit/7f2fc39e950d7ba4407b40382297e98f90d94624))
* **e2e:** the empty part of the title bar is measured once Patronus answered; no fixed wait in a test, Oxlint refuses one ([a415b88](https://github.com/develar/branch-deck/commit/a415b88e0c8a4859eb915a9a52adb0069be9ac8f))
* **e2e:** the refused undo of a squash presses Ctrl+Enter only once the dialog focused its message ([f133b85](https://github.com/develar/branch-deck/commit/f133b85632873ff55af37ceb4a2d08c0bc41a5b2))
* **e2e:** the server leaves out the GitHub warnings of the answers a fixture of the fake scripted ([16e6a4a](https://github.com/develar/branch-deck/commit/16e6a4a0117d92beb500ce92c2e90bfda9fb0fa5))
* **errors:** a failed command thrown by the page keeps its operation_id up to Activity and the log line ([7f09c09](https://github.com/develar/branch-deck/commit/7f09c094896790b2a4ece2c4ff02f3740dd9af40))
* **errors:** a stale undo says it can't be undone any more instead of advising a retry; the window of the squash undo is tested ([5f50e04](https://github.com/develar/branch-deck/commit/5f50e043aaf7ce17c734903fae1505ddc644d40c))
* **errors:** one code table for bd and the app, undo_stale for a stale undo in the app, a git lock file keeps its words ([4c45161](https://github.com/develar/branch-deck/commit/4c4516197e66cd14afe59b619158dade0b3e2776))
* **errors:** the undo of a squash and of squash fixups answers undo_stale when the branch moved on, as every undo ([43d4460](https://github.com/develar/branch-deck/commit/43d4460c1d9bc52dcfcf052ffe305c620fb449c9))
* **lease:** a cloned slot is registered locked, so the prune of a parallel get keeps it ([0962495](https://github.com/develar/branch-deck/commit/0962495b195b82222365ed47479cc3b6c53dde10))
* **lease:** a repeated return of a lease joins the running one, and a return that a retry overtook answers joined ([924d000](https://github.com/develar/branch-deck/commit/924d00099a72770d99034c17c286785e7397cc06))
* **lease:** a return and a clean reserve the slot under the pool lock before they act on it ([c742ada](https://github.com/develar/branch-deck/commit/c742adab96e40e10b3ca68bdbc7a96dd323cb44f))
* **lease:** bd lease return --lease-id finds the slot of the lease from any checkout ([75e3519](https://github.com/develar/branch-deck/commit/75e3519611d26bf9b7996506800ecaa83d675723))
* **lease:** the free space check passes the clippy of Linux and Windows ([7b243ac](https://github.com/develar/branch-deck/commit/7b243acd42893205a548d165cb528256e9c7413a))
* **lease:** the worktree commands of the pool run one at a time, and a get runs no worktree prune ([97b8b5c](https://github.com/develar/branch-deck/commit/97b8b5cc4f99b2f5bb9e035b6b74dc49e9cba429))
* **operations:** the app's rewrites wait for a live holder of the repository lock, say whom for, and Stop Waiting ends any wait ([1d7ef57](https://github.com/develar/branch-deck/commit/1d7ef573661f7d717e683021b8c12889264ac268))
* **operations:** the wait for the repository lock names its holder where a sandbox denies the process info ([029e8e6](https://github.com/develar/branch-deck/commit/029e8e680532804fc72e1dfff1c4d8acb01a19dc))
* **pick:** a move that bd rolled back or undid is no fork point, so a pick never drops the commits of a worktree ([fe6785b](https://github.com/develar/branch-deck/commit/fe6785b5b272039d69c2a69e3419fdaf3cf52224))
* **push:** a push that waits for a sync gets the remote status the sync brings and pushes once ([b1192f2](https://github.com/develar/branch-deck/commit/b1192f2a56d23ef32531ff622f3ae18b6d0679cd))
* **push:** the app's push waits for another holder of the repository lock as long as it lives, and says whom for ([c388139](https://github.com/develar/branch-deck/commit/c3881391536170fbfda0a7fd7f0e579e024c8515))
* **settings:** the flush test bounds the save by a minute, not 100 ms that a loaded machine overruns ([b49f610](https://github.com/develar/branch-deck/commit/b49f6105019c09e1f0aa45d51f738e5e1e9bcaa7))
* **settings:** the page takes Rust's defaults, a failed save is retried by itself, a reloaded main window holds its changes until it caught up ([38ed2dd](https://github.com/develar/branch-deck/commit/38ed2dd251b8273dde2e6de054d54fb730678b73))
* **settings:** the writer thread of SettingsService carries the span of the service's opener ([520dcb5](https://github.com/develar/branch-deck/commit/520dcb57447a1c9b6099837f0f5de44eaf659b5b))
* **startup:** the budget of the main window is proven on the backend's clock, and the backend logs what showed the window ([4df821e](https://github.com/develar/branch-deck/commit/4df821e84e057b7116545b469a1e5be40ce8ebc2))
* **startup:** the main window shows on its first rows, as a sub-window does, past a 1 s budget on the loading table ([f4f5e05](https://github.com/develar/branch-deck/commit/f4f5e058bbbada21d3d14d2e91ac4161449c3e6c))
* **symbols:** a name that a private import of another commit binds is an edge, also through use super::* ([329a459](https://github.com/develar/branch-deck/commit/329a459222cfb009b73af042ae4d800c14139591))
* **symbols:** accio has no deadline and Escape or Cancel stops it; a revealed name is selected once its row has its text ([729d30f](https://github.com/develar/branch-deck/commit/729d30fdde60980b95b9fd532c5ef2d78db0bc06))
* **sync:** a lost write of the cache notes runs once more and never fails the sync ([e206350](https://github.com/develar/branch-deck/commit/e206350af4e304009cb4edc46db7a03fe109c1ed))
* **sync:** the drop of store lines takes the repository lock only while it is free, never under a regroup ([7b84c8b](https://github.com/develar/branch-deck/commit/7b84c8b22a75aa05cf2e696283e7d836dad9f5f0))
* **sync:** the first rows wait for no commit of an archived or remote branch; the listing of a sync reads refs only ([f8573b4](https://github.com/develar/branch-deck/commit/f8573b40030d002ec43c695838fa0a3c7763fc8a))
* **sync:** the focus fingerprint takes every remote branch of the prefix, the stack and unapplied ones too ([b71e27f](https://github.com/develar/branch-deck/commit/b71e27fcd26854b1f5250182940b637282fe9e9e))
* **sync:** the sync walks the commits between the ids its facts froze, not baseline..HEAD by name ([1c661da](https://github.com/develar/branch-deck/commit/1c661da67278eb13c775947abef632573152762f))
* **test-server:** a deleted repository keeps its files until its running commands ended, without holding up its test ([1eb9e47](https://github.com/develar/branch-deck/commit/1eb9e476e8329d9f3ea1fceab3579cd783ea1a5d))
* **test-server:** a deleted repository releases the lock its test held before the directory goes ([9f44ccf](https://github.com/develar/branch-deck/commit/9f44ccf718cfe093407407f1ca7007c147c35cb1))
* **test-server:** a deleted repository waits for the landing needs its views compute in the background ([0de40b5](https://github.com/develar/branch-deck/commit/0de40b5375466272ab68caf2a4b2f14d15a790cf))
* **test-server:** a fixture of the CLIs drops the kept statuses once it is written ([e3ed94d](https://github.com/develar/branch-deck/commit/e3ed94d76a6138acf15140a4efe8db24a20018c4))
* **test:** bd tests read an empty global git config, never the developer's; the robot-stats tests pass --prefix ([2549a3e](https://github.com/develar/branch-deck/commit/2549a3e16500ac274a005c6b9a0b7496a79a29a4))
* **test:** the lock release test of a deleted repository captures the warnings after the server started ([ed05c09](https://github.com/develar/branch-deck/commit/ed05c099149d925d3dbcae841b3ee36693acbea5))
* **tools:** the Setup dot keeps the statuses of the read that started last, not of the one that ended last ([786c0b7](https://github.com/develar/branch-deck/commit/786c0b7648b35b02d09a54a85848bf127735eaa8))
* **windows:** the helper of the unix-only pick lock tests is unix-only too ([75172f5](https://github.com/develar/branch-deck/commit/75172f5f19b88150bde64d3e708f87b8572d4504))
* **windows:** the test of an abandoned lease asserts what Windows does, where no process scan frees it ([3cf34c4](https://github.com/develar/branch-deck/commit/3cf34c4908fbaf56062186fb7284a475bbca2255))
* **youtrack:** a renewal at a slow Hub holds no lock that the status, a sign-in or a sign-out waits for ([56a60dd](https://github.com/develar/branch-deck/commit/56a60dd13ad139648a8cc3b3dde6a2e86ede281e))
* **youtrack:** a sign-in or a sign-out puts the token into the state before the file, so no renewal writes the old one back ([2d794b6](https://github.com/develar/branch-deck/commit/2d794b64e866e168f29847cae99b3693f9503d9e))
* **youtrack:** the lookups that wait for a renewal the Hub refused or failed share its answer and ask the Hub no more ([7936d18](https://github.com/develar/branch-deck/commit/7936d18d2852f7a34d676730490f201341504329))

## [0.29.1](https://github.com/develar/branch-deck/compare/v0.29.0...v0.29.1) (2026-10-23)


### Bug Fixes

* **bd:** bd reads the app's branch prefix while the app rewrites settings.json, and a cut file starts the app with its defaults ([b22a9b7](https://github.com/develar/branch-deck/commit/b22a9b7d4c41c34857a879aaea735324c079e6b6))
* **bd:** bd sync and the --sync of a bd rewrite take no repository lock ([8f5b42f](https://github.com/develar/branch-deck/commit/8f5b42f70edd19825f1d4031deb6cbc08ef72e89))
* **diff:** the highlighting sends the text of a merge result once, not with every page ([4b9b8e5](https://github.com/develar/branch-deck/commit/4b9b8e52013311bccd1ceea4790f739c55bed4a4))
* **e2e:** each test starts with an empty clipboard, so a poll of it never reads the prompt the test before copied ([01d18e5](https://github.com/develar/branch-deck/commit/01d18e54bc1dd938f0ba9269d24a9c34b0ff84ff))
* **e2e:** the doc comment of tokenColor sits on tokenColor again, not on AppSettings ([60090e3](https://github.com/develar/branch-deck/commit/60090e3485c693cccbb94fd08579349b082cc420))
* **e2e:** the switch of the repository during a Safe Push's checks waits until the target check is held ([1f1d5ca](https://github.com/develar/branch-deck/commit/1f1d5ca691841e24a55a093137a73de98c950015))
* **e2e:** the test of the Activity panel beside a review's sidebar runs on the issue_links repository, outside the describe whose beforeEach replaces it with commit_tree ([230882e](https://github.com/develar/branch-deck/commit/230882e3546663cd6573216073e14aee86dac506))
* **github:** a token without read:org asks one search per pull request refresh ([3e1f431](https://github.com/develar/branch-deck/commit/3e1f4319beab9c8b5fa4458bfc135a4cf324a561))
* **github:** no listing asks GitHub with a rate-limited token before its reset ([23e6768](https://github.com/develar/branch-deck/commit/23e676897c13ce316f4ef66b9370334b46e813ba))
* **github:** the token chain runs a source once for every caller and holds no lock across it ([a268a82](https://github.com/develar/branch-deck/commit/a268a820d0f949c3fa9952e52743e3381f60e972))
* **operations:** a queued Amend and Add Issue Reference run in the repository of their start, a queued rewrite takes the ids the rewrite before it gave the commits ([f88c166](https://github.com/develar/branch-deck/commit/f88c166e5aa7aca011735a73dab2ba98e0800d55))
* **operations:** a rewrite started while another one runs waits for it in the queue, a retarget and a review request of one pull request run side by side ([84bb504](https://github.com/develar/branch-deck/commit/84bb504f07f43814ee4bd02c8e95e482cfeea459))
* **operations:** a start joins only the same commits and message, and a queued rewrite finds a commit whose subject the rewrite before it changed ([671fcef](https://github.com/develar/branch-deck/commit/671fcef9110a8a2172aac4ba31acce28d325149c))
* **patronus:** get_robot_stats opens the object cache off the async workers ([3de6c91](https://github.com/develar/branch-deck/commit/3de6c91a5f5c1c1bb877872685ecc436030b18b0))
* **pick:** bd pick reads how its commits land after the lock ([6d8a92d](https://github.com/develar/branch-deck/commit/6d8a92db2144a5c8c975d465bdfae6ab2d68b62e))
* **pick:** the check of a pick runs before the repository lock, under it only the witness and the moves of both worktrees ([661cde9](https://github.com/develar/branch-deck/commit/661cde9979dd70bd71d2a199093d87235c439929))
* **pull-requests:** a refresh in flight does not overwrite the app's retarget, close or reviewers ([9597eb7](https://github.com/develar/branch-deck/commit/9597eb762a3e5a915d4bd62677165b14d62a4675))
* **pull-requests:** creating a pull request that already exists finds it by its head ([09ad947](https://github.com/develar/branch-deck/commit/09ad947d80ada42f603ef655a940ad9486aee955))
* **push:** a push waits for the running rewrite and its sync, and a repeated push joins the running one instead of failing silently ([3a4b42c](https://github.com/develar/branch-deck/commit/3a4b42c9224e0bc07d9648601a5766ce2481dfc5))
* **push:** the pushes hold the repository lock only while they decide, pushes of different branches run side by side ([8b6ea18](https://github.com/develar/branch-deck/commit/8b6ea1899d9704f250681ca2e5864ee7a3ea95f1))
* **readiness:** a demanded branch is asked at once beside the batch in flight, one batch per repository ([866898b](https://github.com/develar/branch-deck/commit/866898b533fd35ce86c752fa759754de4b18451c))
* **readiness:** Check Approvals Again keeps its answer when the batch asked before it answers later ([7daf004](https://github.com/develar/branch-deck/commit/7daf00479f21974ef018ff7ef227749941ef847b))
* **review:** Find reads the blob texts with one get_blob_texts in flight ([b94dff2](https://github.com/develar/branch-deck/commit/b94dff234c6ff358c7d969a41a9354cb27e1224a))
* **review:** one Go to Declaration or Find Usages in flight per view, a late answer for another commit does nothing ([06a38f0](https://github.com/develar/branch-deck/commit/06a38f012430aa6ef34ff664947f3ba61d9df11b))
* **review:** the list and the diffs of a range review run one diff-tree ([aba87f0](https://github.com/develar/branch-deck/commit/aba87f09b5da090988e548294f89293f226c616d))
* **review:** the neighbours of a review are read after the shown commit's diffs, not at its first headers ([03c09d2](https://github.com/develar/branch-deck/commit/03c09d2c03fdd124f551fbecd5abbe8d19330727))
* **review:** the texts on screen are read at once, beside the queue of a Find ([78fea46](https://github.com/develar/branch-deck/commit/78fea463b8198dd817d1f89a7922739c9f16a4ac))
* **settings:** a sub-window records no echo of an object store's write, so a later change of the main window equal to that write is applied ([094a68e](https://github.com/develar/branch-deck/commit/094a68ebde74f9fc4c1fe8f12fa345fa4faa4e16))
* **settings:** a sub-window's write takes only the fields it changed, and a sub-window that loads takes the changes made meanwhile ([d02b294](https://github.com/develar/branch-deck/commit/d02b294186b14d84748b170c41b16176340e5313))
* **settings:** two writes of Settings at once both land, and an older answer never takes a newer write back ([f6d4cab](https://github.com/develar/branch-deck/commit/f6d4cab55476b378fc077d5613d26c1e4bd9af1d))
* **sync:** a sync waits for the load of the branch prefix as long as it takes, not 5 s ([d0d7618](https://github.com/develar/branch-deck/commit/d0d76183e491a7949754b750f01bf01570093d50))
* **sync:** the app keeps the issue links of .idea/vcs.xml by the file's stamp, so the sync an edit of the links starts reads the new ones ([d667e01](https://github.com/develar/branch-deck/commit/d667e017610cb4b737186bdc40ee59dfdcb8a847))
* **undo:** an Undo closes its toast and marks its Activity entry undone only once it undid the rewrite ([cf242cc](https://github.com/develar/branch-deck/commit/cf242cc9dc4b9288ed5570c00e0298337585f773))
* **update:** a baseline fetch beside another fetch of the tracking ref runs once more ([8c2f522](https://github.com/develar/branch-deck/commit/8c2f522a2e7d561445011478b3ac9d68d9fa167c))
* **update:** an update that moves nothing answers without the repository lock, and a finished session reports what landed after it ([2de2cda](https://github.com/develar/branch-deck/commit/2de2cda164e0c8df96cdf314fba00d43853899ff))
* **update:** bd update --continue --dry-run takes no repository lock ([45e9d7f](https://github.com/develar/branch-deck/commit/45e9d7fa78fa9fc161fadb2c1077a1a8d9690f7b))
* **update:** the fetch of Update Project runs outside the slot of the page's rewrites, and ⌘T during a Fetch goes on from it ([8c13492](https://github.com/develar/branch-deck/commit/8c134925951313134f4a956d17aa87fcb2519a29))
* **update:** the locked error of Update Project names the holder of the lock ([4e93901](https://github.com/develar/branch-deck/commit/4e93901b5fcf5e0d5c10a1fef3e933b18c015216))
* **update:** the report of an update runs after the lock, its landed record in order, and the check again says so ([a3c2ec0](https://github.com/develar/branch-deck/commit/a3c2ec0f59d294f7b930c7b3a9d4b096fa4d020d))
* **update:** Update Project checks before the repository lock and records what landed after it ([78437ad](https://github.com/develar/branch-deck/commit/78437ad07213dd7135b9f0acc5f18e86ab324ac9))

## [0.29.0](https://github.com/develar/branch-deck/compare/v0.28.1...v0.29.0) (2026-10-23)


### Features

* **activity:** the side panel of the main window, beside the branch tables, where the window has room for it ([4bae533](https://github.com/develar/branch-deck/commit/4bae53330464fc6bb2f343ab993592fb7cc6b652))
* **bd:** a profile that skips the review starts without the approvals on the API route (D2) ([90b5c62](https://github.com/develar/branch-deck/commit/90b5c626c47003c3417911b2d418b79bb1904656))
* **bd:** safe-push reads the branch rules: push_dismisses_approvals, rules_unknown and --allow-unknown-rules (D1, D9 bd side) ([2f06430](https://github.com/develar/branch-deck/commit/2f0643005073a1349d6e1fa8bdf22644ccd9a21d))
* **bindings:** regenerate bindings.ts headless through the bindings test ([5e06eda](https://github.com/develar/branch-deck/commit/5e06eda98e2eb3914182794f4ecba239a693dfa3))
* **landing:** the charts say whose week was slow, what the week of now holds, when to start and which robot failed ([75adaca](https://github.com/develar/branch-deck/commit/75adacae04eff88902ec94d3fa5df00d35121396))
* **landing:** the islands by their question, each as tall as its content, and the charts say the one number they are for ([8613074](https://github.com/develar/branch-deck/commit/861307461fede401ae0eb1b87ad2b5ba72791cac))
* **landing:** the Landing view of the main window, Branches · Landing, with the Safe Push statistics ([ebbd30a](https://github.com/develar/branch-deck/commit/ebbd30a235a08f71787676b5625d95cfdc0e40cd))
* **landing:** the period of the Safe Push statistics, 30 days by default ([fb66dc8](https://github.com/develar/branch-deck/commit/fb66dc8a9c0e17080f3b9d694ab49e7c3bb32d43))
* **landing:** the Safe Push statistics on shadcn Charts, in a chart palette that passes the colour-blind checks ([4deba26](https://github.com/develar/branch-deck/commit/4deba26d9e34f3c17c74ee776cb8c9aa6bce216c))
* **observability:** an operation id on every bd and Tauri command, carried into Activity ([c248fb3](https://github.com/develar/branch-deck/commit/c248fb36b674b295f3a1e2b1b753c30b7dbbcfbd))
* **palette:** the command palette of the main window, ⌘K, over the views, Activity, the commands of the app and the branches ([f7d9011](https://github.com/develar/branch-deck/commit/f7d90113bd0d68b88ba2e67c0507f6b6a82e5abb))
* **patronus:** start, restart and cancel check parked, landed, not built and overlap from the table and the robots Rust reads (D10 robots) ([bfbb322](https://github.com/develar/branch-deck/commit/bfbb3226d611f461c650c01819f1f2d7a330f011))
* **push:** the app's push_branch(es) take the repository lock and refuse parked, landed and held branches in Rust (D10 push) ([ec18b10](https://github.com/develar/branch-deck/commit/ec18b108526822261c5ae547e3e74cfbf9fdd19c))
* **safe-push:** the row says which branch its Safe Push needs before any press ([2bbb709](https://github.com/develar/branch-deck/commit/2bbb7090efd8b6414bfa5c5bc2b370ec57f29f6b))
* **setup:** the Setup dot on Settings: a downloaded update, newer CLIs and expiring sign-ins ([74787e0](https://github.com/develar/branch-deck/commit/74787e05c7f2cc7cf1a22a99e06578429af2dd2c))
* **stats:** Safe Push statistics in Rust and bd robot-stats ([a813b92](https://github.com/develar/branch-deck/commit/a813b92c9c34c99fd189b28250a9c12c35f9d6d3))
* **teamcity:** sign teamcity in through its own browser sign-in from Settings → Tools ([fff9d52](https://github.com/develar/branch-deck/commit/fff9d52cb800c7131ff467c5bdbe8345e1553b0c))
* **tools:** install and update the CLIs through winget and scoop on Windows ([af3d0c5](https://github.com/develar/branch-deck/commit/af3d0c5d674cac7498edd0c87372fb08c8a5e5c2))
* **tools:** the agent skill of each CLI on a line of its own, installed with the CLI by default ([16182ad](https://github.com/develar/branch-deck/commit/16182add133c6e48493e5bd99db72501e3b39351))
* **tools:** the teamcity and youtrack CLIs in Settings → Tools, installed and updated through Homebrew ([45a990b](https://github.com/develar/branch-deck/commit/45a990bde707ec5de9a46b88a3ec8cf62b2a557b))
* **youtrack:** sign the youtrack CLI in with a permanent token of the Branch Deck sign-in ([277f9d6](https://github.com/develar/branch-deck/commit/277f9d6f49e6750106d18ae69d781613eb31c959))


### Bug Fixes

* **architecture:** the reach follows a test feature a normal edge enables; one wording and one rule of the whole stack ([d40837f](https://github.com/develar/branch-deck/commit/d40837ff91557fb8db754b4e6ae0a35c74af8ff7))
* **cache:** a semaphore set of its own for each environment, and one environment that cannot open misses only its stores ([7862037](https://github.com/develar/branch-deck/commit/7862037717f3066f290272903184c90cfd8865f5))
* **diff:** a refresh of the uncommitted diffs during a read reads once more, keyed by repository ([cf090e1](https://github.com/develar/branch-deck/commit/cf090e172490736eac076874c5ec06e4efb5b2f0))
* **e2e:** Continue on GitHub of the stack's pull request waits for the text of its commits ([a58f5e5](https://github.com/develar/branch-deck/commit/a58f5e55fed7ca38b3729d68bf07ea13e31d01ee))
* **e2e:** the Activity side panel tests push for real, to the template's own origin, not through a page answer ([c3798a6](https://github.com/develar/branch-deck/commit/c3798a6fa12ce8c6c073e4d6a8afbafafc1bfd33))
* **e2e:** the held comment start lists its robot through the fake Patronus, pushes nothing in the page ([564ba00](https://github.com/develar/branch-deck/commit/564ba00bf8797efe4334e744d6685b912cbe2963))
* **e2e:** the hooks of the fake Patronus run in the span of their request ([877627a](https://github.com/develar/branch-deck/commit/877627af81bebef1be055b3afbb6d0314847babc))
* **e2e:** the listed weeks of the period test sort with a comparator ([5739dd4](https://github.com/develar/branch-deck/commit/5739dd4ce4518b4289602b0fdf1425cbeba4755d))
* **e2e:** the page answer scan refuses a fixture's answer, reads a formatted overload and a regex after an arrow ([fe80146](https://github.com/develar/branch-deck/commit/fe80146a661635252b73a3d173016d7007fb4bbd))
* **e2e:** the ratchet counts page answers per helper call, the fakes' hooks leave the runtime free ([fb91d26](https://github.com/develar/branch-deck/commit/fb91d26b1f7809f9d0ecc00bfd4aa1b96a6384da))
* **e2e:** the ratchet reads every declaration of a helper, a rewrite only by the fetched response, every answer inside a test ([65301c3](https://github.com/develar/branch-deck/commit/65301c36df0f32064868646cf487f2ac12ab9818))
* **e2e:** the rules-unknown tests push through the test server, not in the page ([48d8dd4](https://github.com/develar/branch-deck/commit/48d8dd4ffbd1681e25bb1719ccd77b4753c43d86))
* **observability:** every fallible command an operation, the span carried into every thread, no collection in a span ([4ebefbc](https://github.com/develar/branch-deck/commit/4ebefbcf694986c8e53e1a412e44c4aa253603d8))
* **patronus:** a Safe Push start keeps the repository it was asked in ([52119d8](https://github.com/develar/branch-deck/commit/52119d8da0ff99d836082ea727417268615ce3ac))
* **patronus:** a start Patronus accepted holds until its robot is listed, a repeat posts no second comment ([299c9d7](https://github.com/develar/branch-deck/commit/299c9d7a006116ac30c1196cc6aa2899e881fe92))
* **patronus:** a start that replaces a robot which finished meanwhile goes on instead of failing its cancel ([7be3fb1](https://github.com/develar/branch-deck/commit/7be3fb1e0a5dc706e50660f23a5fcb4f671c09e7))
* **patronus:** Close Landed closes only the pull requests of the merged robot's repository ([143a98c](https://github.com/develar/branch-deck/commit/143a98cf78c9d2ec1a58caf319e9be88b691b2b2))
* **patronus:** the checks of the app's actions ask Patronus every time, one RemoteActions of both hosts, the landing check covered on the landed robots ([4f0808e](https://github.com/develar/branch-deck/commit/4f0808ef707c5fdfd17b506ce17dbf728da87c43))
* **patronus:** the landing check of the popover fails without the robots instead of counting nothing landed, the lists of a start pinned ([6bad27e](https://github.com/develar/branch-deck/commit/6bad27e8ceedd6a5da13574ff4adaca28a562468))
* **patronus:** the minute of the bot counts from the comment, and a held start keeps its slot through a switch of the repository ([7067d83](https://github.com/develar/branch-deck/commit/7067d8365e3496b95d2e7a62e97f3f6c52b11359))
* **patronus:** the robot of a /patronus comment is never an earlier robot of its pull request ([ea20640](https://github.com/develar/branch-deck/commit/ea20640d307017f7a2960caca3cc6c43823e26f0))
* **patronus:** the running robots are asked whether they will fail only after an answer of Patronus ([3405712](https://github.com/develar/branch-deck/commit/3405712e13c8048eecfa5a543968184c1f4572b7))
* **patronus:** the start from a pull request runs the checks of a start before its /patronus comment ([bd66eab](https://github.com/develar/branch-deck/commit/bd66eabc9a097b59d000f9a579950b643d8effa7))
* **perf:** bd-rebuild declares BD_LIBRARIES before the dispatch runs the command ([4e426fb](https://github.com/develar/branch-deck/commit/4e426fb5ca8350bc0d21ced984d89f4262ced5a5))
* **pull-requests:** Create Pull Request and Request Review keep the repository they were asked in ([8759843](https://github.com/develar/branch-deck/commit/87598438a6853cf021bd60fce587268da34b6a70))
* **pull-requests:** the discrepancy register names the pushFirst call of Request Review with its repository ([14212f2](https://github.com/develar/branch-deck/commit/14212f21bd205014473ef757f9badc9d0a9b2a83))
* **push:** a push cancels the robot it restarts right before it sends, and restarts it in its own repository ([fe12b35](https://github.com/develar/branch-deck/commit/fe12b35b123853c32d29bb43447fa977502b8f7e))
* **push:** a push keeps the repository it started in ([8d5205d](https://github.com/develar/branch-deck/commit/8d5205d63d7aa732aee1ee6ec91a1a54def9c753))
* **push:** a stack push retargets only while its repository is shown, and a late push toast offers no pull request of another one ([a1d37dd](https://github.com/develar/branch-deck/commit/a1d37dd3bac9e271309954dd958714fca5e05247))
* **push:** the robots of the app's checks stay current, the push refuses an unknown branch and a stack branch not built, one PushActions for both hosts ([63cae6a](https://github.com/develar/branch-deck/commit/63cae6a3e8549bf4aa298ff77cf4115507263e35))
* **safe-push:** a failed read of the branch rules is a confirmation, never "keeps the approvals" (D9 app side) ([2e57b03](https://github.com/develar/branch-deck/commit/2e57b034947e26ef6dfeada8e20486d262fe75e3))
* **safe-push:** a name a branch outside what lands adds refuses the start, in bd and the app ([77b1241](https://github.com/develar/branch-deck/commit/77b12419a292f7cb44257dcd44fe6a5704f533e8))
* **symbols:** an item macro declares its pub items, a Rust field links through its struct ([b639e42](https://github.com/develar/branch-deck/commit/b639e423ecf22332bafd14346d276b6448617d3d))
* **undo:** the Undo of a park and of a regroup acts on the repository of its rewrite ([b2e3660](https://github.com/develar/branch-deck/commit/b2e36605b602656fbcd5f0a091f75d9532105668))
* **update-project:** the Update Project of a toast acts on the toast's repository ([09f2b03](https://github.com/develar/branch-deck/commit/09f2b03500c8e861b6e130915915712f961a1e05))


### Performance Improvements

* **table:** IPC counters of the mock page in perf:table ([a54bfe8](https://github.com/develar/branch-deck/commit/a54bfe8bffa70c8861c9036f2eff6134b8311121))

## [0.28.1](https://github.com/develar/branch-deck/compare/v0.28.0...v0.28.1) (2026-10-21)


### Bug Fixes

* **bd:** a lease names its shared checkout in the form of its top level, with backslashes on Windows ([531c178](https://github.com/develar/branch-deck/commit/531c17844e3c85583a2f0f6566ad948e260bf651))
* **stacks:** a stack problem names itself and offers its fix, one rule in Rust for the row, the menu and bd ([c29eff7](https://github.com/develar/branch-deck/commit/c29eff77dceac501497b21a21847350a73fd777b))

## [0.28.0](https://github.com/develar/branch-deck/compare/v0.27.0...v0.28.0) (2026-10-21)


### Features

* **app:** get_repository_view answers from the branch table of the last sync ([e2272ed](https://github.com/develar/branch-deck/commit/e2272ed474bae6fe11ee75cfe326eb6c231517f3))
* **app:** the Unapplied card, the push of an unapplied branch, and bd status, bd push --unapplied ([8b5fe07](https://github.com/develar/branch-deck/commit/8b5fe072734c272bbbb9821a690248489e7653f2))
* **unapply:** Reapply an unapplied branch, its prefix restored, with Undo, in the app and as bd reapply ([4a625ac](https://github.com/develar/branch-deck/commit/4a625ac88aca78aa880aec693d2a34d1f3211cf7))
* **unapply:** Undo of an unapply, in the toast and as bd unapply with bd undo unapply: ([7c5880d](https://github.com/develar/branch-deck/commit/7c5880de23ffd332948f80ef3570d29281783f7e))


### Bug Fixes

* **bd:** the robots of the remote fixtures start relative to now, not on 2026-10-14 ([ee6f698](https://github.com/develar/branch-deck/commit/ee6f69801f23911ed5424e32ff05a3e5d6b5b3cf))
* **landing:** a robot of a piece below suspends the failure of the earlier piece, and a parent's new commit outdates it ([48f5dc4](https://github.com/develar/branch-deck/commit/48f5dc454f30c62e630144d6eda38e39eae3f964))
* **patronus:** a running Safe Push holds only the branches its commit lands, not the stack as it is now ([33c0724](https://github.com/develar/branch-deck/commit/33c0724207e5c2bb27555d7f9dc322f17cfcee69))
* **perf:** the rows benchmark runs each first sync in a page of its own, as the sync benchmark does ([de4372f](https://github.com/develar/branch-deck/commit/de4372fc9a9d19c98ce3e696fa0901aeeb53a7a6))
* **push:** a branch the last sync did not build is never pushed: the report names it, the core push refuses it ([6f7fcc1](https://github.com/develar/branch-deck/commit/6f7fcc1e01dc830e2c3d6a3594d673c731ef94fb))
* **sync:** a commit in the branch of an issue lands with its key: a (KEY) prefix stays as the key in the copy ([f0e95af](https://github.com/develar/branch-deck/commit/f0e95af47d53df79fc0dd309546a1ec2346dc79a))
* **unapply:** the files follow the drop, and the app's unapply takes the branch by its group name ([676c824](https://github.com/develar/branch-deck/commit/676c824ad673b198481efb8f36930d959c7f6255))

## [0.27.0](https://github.com/develar/branch-deck/compare/v0.26.0...v0.27.0) (2026-10-21)


### Features

* **bd:** bd workspace and Settings → Agents: agents work in a lease, the branch in the subject on request ([ea7d408](https://github.com/develar/branch-deck/commit/ea7d40864679ac653f7a9a9b153acaf5febee18d))
* **branch:** drag a branch to park, unpark, stack on or unstack it ([5309a0c](https://github.com/develar/branch-deck/commit/5309a0c74b5dee02350f617138a3d751325e127e))
* **patronus:** the new Patronus API behind Settings → Patronus: the progress of a robot in one request, the merge profile in the list ([eb7c4a0](https://github.com/develar/branch-deck/commit/eb7c4a01f1fbb2d9f7e79a626683ab03481403ed))
* **pull-requests:** the text of a new pull request keeps the issue key and the bodies of its commits ([37477ab](https://github.com/develar/branch-deck/commit/37477ab54fa350d26a7829798fb0effe43bb06d4))


### Bug Fixes

* **branch:** the targets of a drag in one bar in view, no row moves when it starts ([03c52b6](https://github.com/develar/branch-deck/commit/03c52b6f370a0cebb5e43ad85a4faa6e95e8a1ac))

## [0.26.0](https://github.com/develar/branch-deck/compare/v0.25.0...v0.26.0) (2026-10-20)


### Features

* **app:** the message edit gets an Undo and runs on the core of bd reword ([d90d861](https://github.com/develar/branch-deck/commit/d90d861e0d13cf72da08af5eeca01b6e92e80105))
* **branch:** the branch menu by frequency, Patronus › and Copy › submenus ([dfc4d98](https://github.com/develar/branch-deck/commit/dfc4d986ae70bbb4f04856b94254d618e9ce1e96))
* **branch:** the Parked card, kept out of Your Move and of every push ([c8ceef8](https://github.com/develar/branch-deck/commit/c8ceef84e92699e7f067ad5d43f288f953e4edab))
* **history-rewrite:** parked branches, kept local and never pushed ([8385d63](https://github.com/develar/branch-deck/commit/8385d63954b1401c8417344189ac23b006cb43a3))


### Performance Improvements

* **bd:** pnpm perf:bd-rebuild measures the rebuild of the bd crates after a one-line change ([d6c6963](https://github.com/develar/branch-deck/commit/d6c6963f1c7f18fdbdc477eb3393264010654c3b))

## [0.25.0](https://github.com/develar/branch-deck/compare/v0.24.0...v0.25.0) (2026-10-20)


### Features

* **bd:** bd reword changes the messages of commits under the lock, with undo ([fcce57d](https://github.com/develar/branch-deck/commit/fcce57dac78c359b774082cda957ad1b7c948c86))


### Bug Fixes

* **bd:** a stacked child whose parent was reworded needs a push ([f314504](https://github.com/develar/branch-deck/commit/f314504ba5069c9aa86685d1da48c1ea12b9eb8f))
* **landing:** a branch leaves Your Move once its Safe Push starts ([902ecd0](https://github.com/develar/branch-deck/commit/902ecd0ffc1e883733e9ec6d7b07519524594cd7))
* **spec:** every [[@test](https://github.com/test)] link names a test that exists, and pnpm lint:specs checks it ([a4a81a9](https://github.com/develar/branch-deck/commit/a4a81a983d21cf0a23938cc095d0885a3c70f052))

## [0.24.0](https://github.com/develar/branch-deck/compare/v0.23.0...v0.24.0) (2026-10-20)


### Features

* **auth:** the GitHub and YouTrack tokens of the sign-ins live in the login keychain on macOS, through /usr/bin/security ([2e00893](https://github.com/develar/branch-deck/commit/2e008938f3d0b4ab88132291698173d8153ad492))
* **branch-row:** the columns of the table and its islands line up at the width of their content ([234e168](https://github.com/develar/branch-deck/commit/234e16828fbeeddcb6b13986ac9e1dd31190ccca))
* **landing:** the overview tells the present and fits the window; Activity in a window of its own ([e94d4be](https://github.com/develar/branch-deck/commit/e94d4be7096e5998546da0011d36019ff6416e22))
* **landing:** the steps of the overview line up in a grid of its own, without a reserved width ([8a1d85c](https://github.com/develar/branch-deck/commit/8a1d85c3a4ca8ae3e8f64c6bce4c51e0d1cc2535))
* **next-step:** a step says it short in its column, and a start is no wider than at rest ([d6d6db4](https://github.com/develar/branch-deck/commit/d6d6db4b8365592b5ae801446a7867a6354741a6))
* **patronus:** the rail of a branch shows which commits its running Safe Push covers ([55589d6](https://github.com/develar/branch-deck/commit/55589d6dc36cd168623ccafcb275c85700082d43))
* **review:** ⌥F7 lists the usages of a name in a review and outside it, found by accio ([3daac0c](https://github.com/develar/branch-deck/commit/3daac0cec21d3ab06c59b7c58d67cf315a2c244b))
* **row:** a robot's time is "47m · ~58m", and a Safe Push that starts keeps its width at rest ([59bba07](https://github.com/develar/branch-deck/commit/59bba074b659ef74d9ee967196e15a0045d8c49e))
* **youtrack:** an issue key of the YouTrack signed in to shows the issue on hover, and Mark Fixed sets it Fixed with Undo ([ba4eb63](https://github.com/develar/branch-deck/commit/ba4eb635b12daa1ac12a0f757d13cdcf7c68f4b3))
* **youtrack:** sign in to the YouTrack of the issue links in the browser, through its Hub, with a refresh token ([5cad5cd](https://github.com/develar/branch-deck/commit/5cad5cdabd38668bf3a9a9d604f836943f62c8a9))
* **youtrack:** the YouTrack page says what the sign-in is for, that it opens the browser, and links the page that lists its token ([86207d2](https://github.com/develar/branch-deck/commit/86207d2343750f9a76df55c1ad8b55806e55c4c7))


### Bug Fixes

* **bd:** every status of the lease pool lists untracked files in the mode of status.showUntrackedFiles ([9e9cacf](https://github.com/develar/branch-deck/commit/9e9cacf6a53886a42d8da01757adf795364bc092))
* **bd:** the status of a lease slot writes its index, and a get takes the free slot returned last first ([f1c8ee0](https://github.com/develar/branch-deck/commit/f1c8ee0372e489a54c47760dc2f5c28ceb89618c))
* **diff:** the colours of Islands Light and Islands Dark as IntelliJ resolves them, and JavaScript names by their declaration ([d6559e8](https://github.com/develar/branch-deck/commit/d6559e8988db9216ec25f737a9c0fa5e65c5cf93))
* **test:** the errors mock of the YouTrack store test has logError ([ef2021a](https://github.com/develar/branch-deck/commit/ef2021a3fde16db99875b2293231d916c8e532b9))

## [0.23.0](https://github.com/develar/branch-deck/compare/v0.22.0...v0.23.0) (2026-10-19)


### Features

* **bd:** the return of a lease cleans its slot by the rules of a committed .branchdeck.toml, and bd lease clean applies them on demand ([77d1e23](https://github.com/develar/branch-deck/commit/77d1e238d28c321112e3f89815529e051914d2df))
* **diff:** get_blob_syntax answers the tree-sitter highlighting of a blob's lines as raw bytes, made once per blob ([513e476](https://github.com/develar/branch-deck/commit/513e476dda9cbf98e5c2a4e5237ffe51071d88b2))
* **diff:** Kotlin, Java, Rust, TypeScript and JavaScript are coloured by tree-sitter in the backend, as IntelliJ does ([ed595fa](https://github.com/develar/branch-deck/commit/ed595fa2a7606ba0370ab42fc90b9ba2e64fb467))
* **filter:** the state chips of the branch table are the sections of the landing overview, by the node of each row ([2912f98](https://github.com/develar/branch-deck/commit/2912f98bbf08364ab3d210aee3eaaab93870e86d))
* **push:** the first push of a branch is a step of its landing, in the menu only, and every push is named "Push" ([d31dba5](https://github.com/develar/branch-deck/commit/d31dba5c299573eac5ae395f373d947ea23fb220))
* **review:** a ⌘-click, ⌘B or Go to Declaration on a name in a review shows its declaration, Back returns ([ecf6699](https://github.com/develar/branch-deck/commit/ecf6699b886b8756b182800088d71791c9ebaafc))
* **review:** a declaration outside the review opens its file at the commit of the side, found by accio ([bb59ef4](https://github.com/develar/branch-deck/commit/bb59ef43540ead3f2f5c55f3e033c7b3c57feaa5))
* **review:** the decisions on a pull request are in the title bar of its review window, its diff view at the end of the tabs ([1cad66a](https://github.com/develar/branch-deck/commit/1cad66a5818c94fc8708d145267cd5d4fb900e9f))
* **safe-push:** a start refuses a branch that Patronus can't rebase onto the newest target ([c688f5c](https://github.com/develar/branch-deck/commit/c688f5ce1b9cd250c5ac109098324b5ca5ac397b))
* **stack:** the chip of a collapsed stack and the states of an island header count the rows by their nodes ([171afed](https://github.com/develar/branch-deck/commit/171afed47aae392ed0c60da6e94896f76c0a4756))
* **symbols:** code_symbols::highlight colours Kotlin, Java, Rust and TypeScript as IntelliJ does without resolving names ([c084262](https://github.com/develar/branch-deck/commit/c084262e691c154d6ef59a09a095473a2a1b38cc))
* **toast:** the issue keys of a toast's title and description link to the tracker ([bf3326f](https://github.com/develar/branch-deck/commit/bf3326fd9cc7b7a8cef8b856d2a5b80265979269))


### Bug Fixes

* **bd:** bd check without --plan checks the current grouping and never reads stdin ([61b9286](https://github.com/develar/branch-deck/commit/61b9286b13154bd445679e8543d7f3444833b0ba))
* **bd:** bd lease return waits up to 60 s for git's background maintenance in the slot instead of refusing at once ([dda2b37](https://github.com/develar/branch-deck/commit/dda2b3785ae05485d1198283a0aba0ebae8f043d))
* **bd:** process_scan_test builds on Windows: ProcessScan is imported on every platform ([30bf6f5](https://github.com/develar/branch-deck/commit/30bf6f566a8cce75742def8f0fa0c500b4e56cad))
* **bd:** the cargo clean rule also prunes the classic target layout, a unit by its name and hash across deps, .fingerprint and build ([6c99301](https://github.com/develar/branch-deck/commit/6c99301fbfde204f81a5f82776bfd0ccab1d817f))
* **diff:** a Java or Rust call, a Java package, import or class type are plain text, a Rust attribute an annotation ([8247993](https://github.com/develar/branch-deck/commit/8247993391877fc8abcf26c3e036a49747c2f661))
* **diff:** a Markdown file reads its front matter as YAML and its fenced blocks by their language ([c153486](https://github.com/develar/branch-deck/commit/c153486a7e54eceae9e498c47ae1a716f2cb77c6))
* **diff:** a stuck file header keeps the gap of the cards below the top of the view ([e2809f2](https://github.com/develar/branch-deck/commit/e2809f2e2b0799427892c11d2fcd638538584f1d))
* **push:** a push replaces remote commits the baseline landed or that were reworded here, without --force ([e207296](https://github.com/develar/branch-deck/commit/e2072960450ca8396113f74b3311ba3905c04b8d))
* **review:** a request the user answered with a comment leaves Your Turn until the other side moves ([0bea635](https://github.com/develar/branch-deck/commit/0bea6358c1c8fe6291c7ad57317b6a218c4fa915))
* **symbols:** a name that is also a soft keyword is coloured as a name ([304029c](https://github.com/develar/branch-deck/commit/304029c7ea681d1ab46daa19ca1235bb7ef7be02))
* **update:** the tooltip of a running update lists every step from its start ([f06efc0](https://github.com/develar/branch-deck/commit/f06efc03223476315b89d7b832ac2f05dcde7fa9))

## [0.22.0](https://github.com/develar/branch-deck/compare/v0.21.0...v0.22.0) (2026-10-19)


### Features

* **actions:** the robot, the pull request and the review writes run as operations: once, the other one waits ([1df098e](https://github.com/develar/branch-deck/commit/1df098e371598074d1afa8d933650aeeeb4ea157))
* **bd:** bd lease adopt --move moves the adopted worktrees into the pool directory with git worktree move ([c2a305b](https://github.com/develar/branch-deck/commit/c2a305b2f1e62ed176a96a365a1e1c6cac24caed))
* **bd:** bd lease checks out a slot with one worker per core, unless the repository sets checkout.workers ([43a428e](https://github.com/develar/branch-deck/commit/43a428e71fb2b2b205c39815bd9cabdea3824466))
* **bd:** bd lease keeps a pool of worktrees whose state is the authority, so a get reuses a free slot whatever master did ([64e0f9c](https://github.com/develar/branch-deck/commit/64e0f9c2aa4198db5985b789c345d406e3772c1e))
* **bd:** bd lease return stops the Bazel servers of the slot, which serve only it, and keeps their output bases ([9f242da](https://github.com/develar/branch-deck/commit/9f242da7b41b3a696b42ee70d378b2cd50ce66f5))
* **bd:** bd sync, bd status and bd commits say which commits resolved a conflict of git by words ([90cf21c](https://github.com/develar/branch-deck/commit/90cf21c6d0bce7f134d5bbd3f1ef20587eb83925))
* **bd:** bd update names the commits that resolved by words, and every round names the rounds that resolved themselves ([2bb64a4](https://github.com/develar/branch-deck/commit/2bb64a46eec4a1d1b9806304363fe1c1f8cb2f8a))
* **bd:** on macOS bd lease adds a new slot as an APFS clone of a free slot or of the source, then checks out the diff ([d1922ec](https://github.com/develar/branch-deck/commit/d1922ec2184601122d8dfdd42a41e9a7500fa707))
* **diff:** each inner range of a 2-way block has the kind of its change and marks its empty side, as IntelliJ types a fragment ([a109564](https://github.com/develar/branch-deck/commit/a1095648d97e8316dc50cf669e5188a5f9d1e45f))
* **diff:** git-ops resolves a conflicting cherry-pick by its words, all or nothing, and gives the files and the tree ([27d0139](https://github.com/develar/branch-deck/commit/27d0139004dfcd799dd22c2d156b81f12556f6e3))
* **diff:** Inline strikes its deleted parts through, so they read as deleted without their colour ([c0ea327](https://github.com/develar/branch-deck/commit/c0ea327d31f8371c48d6640e30d0453f8811099e))
* **diff:** text-diff composes the result of a merge on the bytes of its texts, with the line ends kept ([68aab7e](https://github.com/develar/branch-deck/commit/68aab7ece0f686b20d58bcea3ed67f12b3a539e0))
* **diff:** the commit row says "Resolved N conflicts by words" and shows what the sync committed ([4d9e108](https://github.com/develar/branch-deck/commit/4d9e108c461087efe7c9f86328c501aa30855b34))
* **diff:** the diff looks as IntelliJ's in Islands Light and Islands Dark, with ligatures on by default ([628c74b](https://github.com/develar/branch-deck/commit/628c74b2918aca43a1b2b2cebf2315c85252ff9f))
* **diff:** the divider of Split drags, as IntelliJ's DiffSplitter, and a double click makes the sides equal ([693f908](https://github.com/develar/branch-deck/commit/693f908785ed867e5d7514e8ca9923f3407b56e2))
* **diff:** the merges of a resolved copy name the blob that the sync committed for each file ([bf6afdc](https://github.com/develar/branch-deck/commit/bf6afdc6e47f88403c5da0c22d521b7017a62ba6))
* **diff:** the setting branchdeck.resolveByWords, the word_resolution store, and the resolve mode in the conflict keys ([5a1a60c](https://github.com/develar/branch-deck/commit/5a1a60c066bd6a9f141dee37d6ee967675c5f518))
* **diff:** the sync commits a conflict of git that its words resolve, and the note and the event say so ([8897d50](https://github.com/develar/branch-deck/commit/8897d50c367a0da453dc0d2a684ff10945e6040b))
* **diff:** Update Project and the rounds of bd update resolve a conflict of git by words, as the sync does ([3c7e7b7](https://github.com/develar/branch-deck/commit/3c7e7b725aac4051f3030c02373756199f582679))
* **diff:** Update Project applies an update whose conflicts resolve by words and says so in the tooltip and the toast ([3386854](https://github.com/develar/branch-deck/commit/3386854a9ac924ea54cb31456f03a8c69be03a6b))
* **keys:** P, D, O and M run the item of the branch menu they are the hints of, a disabled one says why ([b0a1f6d](https://github.com/develar/branch-deck/commit/b0a1f6dcb44a38d8784fafbb0cf032fc44aedb34))
* **review:** each file of a review is a card, as in IntelliJ's combined diff, its sticky header the top of the card ([01b6c9a](https://github.com/develar/branch-deck/commit/01b6c9a986a21a1f4278337618bf04c7c1967ba5))
* **review:** the sidebar of a review starts at 19rem, and F or its button hides it so the diffs take the window ([c372bbd](https://github.com/develar/branch-deck/commit/c372bbd44b780aea6bfa41409e5019b5cedc00c6))
* **settings:** Diffs & Merge turns the resolve by words on and off for every repository, in the global git config ([449da7f](https://github.com/develar/branch-deck/commit/449da7f8c149a79f139bdd118d41f0c5bea1eb54))
* **settings:** set_repository_config writes a key to the global git config too, for the Diffs & Merge page ([5afdde8](https://github.com/develar/branch-deck/commit/5afdde86e8a9fc53b4f44eeab792426fc571c9ea))
* **settings:** the diffs get a page of their own, Diffs & Merge, with a row and a description for each setting ([28b3ebf](https://github.com/develar/branch-deck/commit/28b3ebf9c830ebfcac3a4776c2ba4b03e84c4a38))
* **update:** Update Project is a rewrite of the repository: it waits for a running regroup, and the rewrites for it ([b863f6c](https://github.com/develar/branch-deck/commit/b863f6c15b7f2fd5c321f7e952e75d305f2ba8c6))


### Bug Fixes

* **bd:** a resolve session is state version 2, and bd reads the version before the other fields ([e6be824](https://github.com/develar/branch-deck/commit/e6be8249ae6b36544d9674103df0afc7795591a2))
* **bd:** bd lease return decides unlanded work by a dry run of the pick onto the source branch, not by reachability alone ([4e98d11](https://github.com/develar/branch-deck/commit/4e98d114971011e302a269822edeec36d35b49e6))
* **bd:** bd lease return signals a Bazel server only while its pid still has the start time of the scan ([e461b59](https://github.com/develar/branch-deck/commit/e461b59a2d0f4f650eb955e2e255e3d45cc56f62))
* **bd:** the lease code and its tests build on Windows and the pool checkout test expects a worktree add where no clone is ([bcadc73](https://github.com/develar/branch-deck/commit/bcadc73250b2b903c615d1726f1538a6ab2001f2))
* **check:** a restack of the fix keeps the parent of a stacked leaf and replaces the parent its plan gives ([6e22cbd](https://github.com/develar/branch-deck/commit/6e22cbd40ae77d57378f6f3fc6e5e9c700b197cd))
* **check:** bd check --fix tries the direct restack first, stops at its budget and prints each trial ([d9f52f9](https://github.com/develar/branch-deck/commit/d9f52f9ead6a1f6234e15b687295059945370d53))
* **diff:** the diffs that mount take no focus from the trigger of an open menu, so the "⋯" of the commit heading stays open ([36cbe14](https://github.com/develar/branch-deck/commit/36cbe143fb0f35361b2855110ec30641b297d4fe))
* **e2e:** a merge test merges only once the page has the pull requests the merge reads ([e876fc3](https://github.com/develar/branch-deck/commit/e876fc342920c965c50224652cc3557457e14327))
* **e2e:** a test merges a running robot only once the page shows it running ([2852e23](https://github.com/develar/branch-deck/commit/2852e237f026d098b6723f2988219609adc81e67))
* **e2e:** the menu test of the review window opens the next menu once the one before is gone ([1dc0053](https://github.com/develar/branch-deck/commit/1dc0053a9195eaba79abbbe7ad44b9b3ac8f4fde))
* **e2e:** the strikethrough test of Inline reads the styles of the rows in one call ([7bf03fb](https://github.com/develar/branch-deck/commit/7bf03fb071b2d583940b71dc6b1d4ada7ea897b4))
* **e2e:** the sync of a test waits for the unassigned commits card, which moves the table down ([164905e](https://github.com/develar/branch-deck/commit/164905e4f2d2a4a595c79bbfb12b65d695a3e2e1))
* **lock:** the locked error names the holder of the repository lock, its command, pid and how long it holds it ([f9db549](https://github.com/develar/branch-deck/commit/f9db5499bffd4bdf1e3e2b1c23d685d3e17a804a))
* **menu:** the branch menu follows its stores while it is mounted; a disabled submenu and a busy "⋯" say why ([a4f776e](https://github.com/develar/branch-deck/commit/a4f776e81ed336559b6412c6fefb2c419679f3fb))
* **pick:** a commit with the patch id of a branch commit is left out before the replay, the rest replays in segments ([fff38e4](https://github.com/develar/branch-deck/commit/fff38e4db494249287b48489a6a54ae1e8c8c7be))
* **pick:** a picked commit whose branch is not built on what it needs is named, with the plan that moves it ([1820b71](https://github.com/develar/branch-deck/commit/1820b71092b839516aeb470ae7fa6fd17f2c18c3))
* **review:** Request Review… checks the code owners of a readiness that comes after it opened ([a04b0a1](https://github.com/develar/branch-deck/commit/a04b0a1c1ba0c017fdfda5964b810eb4e34a11a5))
* **safe-push:** --check holds the repository lock for its sync only and builds only what lands ([3ca1df1](https://github.com/develar/branch-deck/commit/3ca1df1ae9d1b7cc9a079c7d0304c725ee46c286))
* **stack:** a (parent/leaf) prefix that stacks a root group is reported as reparented, conflicting parents name the restack ([6ce0ba3](https://github.com/develar/branch-deck/commit/6ce0ba3ab341c8d83d9fe9a4739db4a0be4fef2f))
* **stack:** the "⋯" of an island follows its stores while it is open, the pull requests that load after the sync too ([6216b03](https://github.com/develar/branch-deck/commit/6216b0340cc9a7e0f20ed14e6cb614d54c049dc5))
* **symbols:** a Rust `.collect()` is no use of a removed `fn collect`, and a crate uses another's items only through its name ([82a43cb](https://github.com/develar/branch-deck/commit/82a43cba22b64665ab8be4255be9d4468e747803))
* **symbols:** the crate of an item a commit deletes with its module is known, so another crate's `record::collect` is no use of it ([5fc0980](https://github.com/develar/branch-deck/commit/5fc0980de5aec39744e8b79f5fc1c6d270c38e39))
* **sync:** each commit chain writes on a temporary ref of its own and deletes it after a checkpoint ([d743156](https://github.com/develar/branch-deck/commit/d743156a00013fae8b6e86c08e01b6023131048e))
* **update:** the bd conflict prompt leaves the protocol to bd: hint, session.next and retryable instead of restated exit codes ([7685542](https://github.com/develar/branch-deck/commit/7685542a9e3c65255c73e514e2a6273df370898c))

## [0.21.0](https://github.com/develar/branch-deck/compare/v0.20.0...v0.21.0) (2026-10-19)


### Features

* **actions:** one registry of running operations: an action runs once, the rewrites wait for it, the spinner where it started ([104eddc](https://github.com/develar/branch-deck/commit/104eddcb4e42156e46b0f6b8090faabe134aaeac))
* **diff:** bd commits --patch prints the blocks of the diff views, and bd move-hunk moves them by their ids ([83e6f48](https://github.com/develar/branch-deck/commit/83e6f48a362c3cf0392c428d7a4ceca9f15d4b9c))
* **diff:** each changed file has the blob ids of its sides, and the object cache has file_diff and file_merge stores ([bc18026](https://github.com/develar/branch-deck/commit/bc18026671d95682f5b88f49cd3c53a809cc3740))
* **diff:** every diff, the 2-way and the 3-way, renders with DiffView; @pierre/diffs goes ([8535998](https://github.com/develar/branch-deck/commit/85359985bbb8e8b6b5b466ee3c5652a51e98a1a7))
* **diff:** text-diff ports the three-way comparison of IntelliJ and builds the typed merge model of a conflict view ([0062ca5](https://github.com/develar/branch-deck/commit/0062ca5761c1f4214035f41eb1f412bbfa41937b))
* **diff:** text-diff ports the two-way comparison of IntelliJ and builds the typed diff model of the views ([ffb6689](https://github.com/develar/branch-deck/commit/ffb6689e4e4ea4081d2f292be86f1dcc0a6689fe))
* **diff:** the commands get_file_diffs, get_blob_texts and get_file_merges stream the typed diffs, merges and texts ([dc92127](https://github.com/develar/branch-deck/commit/dc921274930fd69b4102b93d03ba5434d7a6f820))
* **diff:** the dangling-reference check reads the changed lines from the blocks, and a check reads the blobs once ([773ad6f](https://github.com/develar/branch-deck/commit/773ad6f152943b53699936e2bd360630d17b62e0))
* **diff:** the dependency scan takes the blocks of the diff views, not git's -U0 hunks ([a664e9c](https://github.com/develar/branch-deck/commit/a664e9cd0ba0e6d981bc866341a06766df3914be))
* **diff:** the file-diffs crate gives the typed diffs of a commit, a range or the worktree, and a conflict's merges ([d9367bd](https://github.com/develar/branch-deck/commit/d9367bd10bc5511a8fe0fe7cd7e9c768c619d050))
* **diff:** the highlight worker, the line tables, the stores of the blob texts and the models of our own diff renderer ([7e5c216](https://github.com/develar/branch-deck/commit/7e5c2165a49bb86a6c104d48fb5ecc2f1c1e4ed2))
* **diff:** the layout switch lists Split, Unified, Inline, and Inline has a strikethrough icon ([8ec60e8](https://github.com/develar/branch-deck/commit/8ec60e802eca70ef20504380370741c1e24c036b))
* **graph:** the hover of a landing node opens what it names: the issue, the robot, its restart and prompts ([02a3755](https://github.com/develar/branch-deck/commit/02a375539ba14a20dec87c4ecf91e2cfb4f16782))
* **review:** "Whole Stack" in the stack bar goes up to every branch of the stack, its segments back down ([02b7bb7](https://github.com/develar/branch-deck/commit/02b7bb785a7418e9a483d2f566d919f0e3a5959a))
* **review:** a commit of a branch is reviewed in the window of its branch, at the commit ([45cc311](https://github.com/develar/branch-deck/commit/45cc3112f5b00a5af46cb26208bece33cca48a48))
* **review:** a commit of the branch preview and an own pull request of Your Turn open the review of their branch ([bfb1bc5](https://github.com/develar/branch-deck/commit/bfb1bc5f1c1cd951b45507431b9318981458e332))
* **review:** a commit of the review has the menu of its row ([7ab4d1d](https://github.com/develar/branch-deck/commit/7ab4d1def42afd950b3b20af572c4e874d5abd7a))
* **review:** the review of the whole stack holds the actions of the whole stack ([529d1f5](https://github.com/develar/branch-deck/commit/529d1f56a080d5bd04d298db35b6c2cf153cd630))
* **stack:** "Push oauth Only" is an item of the branch menu after the push of the stack ([f3a20fb](https://github.com/develar/branch-deck/commit/f3a20fb66e5fb954bdb968afd4c93fe6c8f8c599))
* **stack:** every branch of a stack has "Whole Stack ›", the actions of its root's whole stack ([f824a45](https://github.com/develar/branch-deck/commit/f824a458cb5004f98889a05ba6aba42c75c6a6cb))
* **ux:** what a hover, a notice or a toast names opens from it ([4150a0a](https://github.com/develar/branch-deck/commit/4150a0a057e44a3d43fb0b71fe59224b554b617a))


### Bug Fixes

* **fmt:** Oxfmt leaves the Icon Composer document alone, Icon Composer writes it ([4b01930](https://github.com/develar/branch-deck/commit/4b019301265fbcb91cae450c6d8b06ad8ff82e4c))
* **icon:** a Liquid Glass app icon from an Icon Composer document, so macOS 26+ no longer puts it into a grey squircle ([d4ae063](https://github.com/develar/branch-deck/commit/d4ae0635f793029f57c6015d536e215695dcca29))
* **icon:** a muted green for the app icon, the first one was too saturated ([f1abf9f](https://github.com/develar/branch-deck/commit/f1abf9f35eaff30c228b425d546de4b416944cbb))
* **patronus:** a failure nothing is left to do about asks for nothing: no Dock badge, no "1 failed", no move ([b4acf12](https://github.com/develar/branch-deck/commit/b4acf124a2768ec5b602866be304557ab92de993))
* **review:** the copies of the menu of a commit in the review come without icons, as its other items ([6baeb9b](https://github.com/develar/branch-deck/commit/6baeb9bf4043b1d356946fb79d282eafc3331248))
* **test:** the cancel from the landing overview reads its request after the toast that its answer brings ([4713c56](https://github.com/develar/branch-deck/commit/4713c562cc9b008d17e4836783d4e105359cd4c1))

## [0.20.0](https://github.com/develar/branch-deck/compare/v0.19.0...v0.20.0) (2026-10-19)


### Features

* **bd:** bd push leaves out a named branch a merged Safe Push landed and pushes the others ([fbb62d9](https://github.com/develar/branch-deck/commit/fbb62d9cdd21218f7218e814f2d3abb741ae61be))
* **bd:** bd status keeps the user's robots in the object cache and asks Patronus as the app does ([3792f24](https://github.com/develar/branch-deck/commit/3792f24031143606c5b302515bb2e59d00414de0))
* **bd:** bd status names the branches a merged Safe Push landed, and bd push and bd safe-push refuse one landed whole ([9bd9313](https://github.com/develar/branch-deck/commit/9bd9313961b8593c4daf63e3bf33ad34585feca3))
* **branch-row:** the node of a branch says where it is on its way into master ([2d19329](https://github.com/develar/branch-deck/commit/2d1932906208becfeac421eafd3e0d49094d5795))
* **header:** one button says where the work is on its way into master, instead of the commits to push and the robots ([73e676d](https://github.com/develar/branch-deck/commit/73e676d82d886327678860954a1a44ee1dbc052c))
* **patronus:** a branch a merged Safe Push landed says so until the update, and offers no Safe Push ([18c98ae](https://github.com/develar/branch-deck/commit/18c98ae907be093880e12349970c7cfc6fbfcc52))
* **push:** Push with Children takes the whole stack's branch along once it is on the remote ([e330c69](https://github.com/develar/branch-deck/commit/e330c695125011cfe60ebceb8a7a003ad8328aca))


### Bug Fixes

* **bd:** bd pick fast-forwards a worktree cut at the tip, and its copies get the newest committer date, not now ([561dfc7](https://github.com/develar/branch-deck/commit/561dfc714d7c79524a0f76a2ee2ff0587e44275b))
* **e2e:** the conflict test of the stack island waits for the button's description to fade before the menu item's ([74e749a](https://github.com/develar/branch-deck/commit/74e749a8af6edeb7adbf7bcbb53a4d1e3e80b31f))
* **e2e:** the Request Review… test of a small stack hovers the item once the readiness of the whole stack is known ([eb21188](https://github.com/develar/branch-deck/commit/eb21188d8c97dda68e1d2ef039da5ef606b2499d))
* **e2e:** the snapshots of the welcome card wait for the suggested prefix in its field ([be54839](https://github.com/develar/branch-deck/commit/be5483991ebe9d542d5941aa8636e359b334360f))
* **next-step:** no "Ready to land" without a judge of the approvals; the wait GitHub tells while Patronus can't judge ([46d4b94](https://github.com/develar/branch-deck/commit/46d4b942875083a8d22f56731492d4555fd5790f))
* **patronus:** a merge whose commit the table has is told at once, also while a sync runs ([54863e3](https://github.com/develar/branch-deck/commit/54863e3f36d542bbb79f2a61a18978c47beaed55))
* **patronus:** a merged Safe Push holds its own branch too, and what it landed is decided by content after a change below its commit ([e761e25](https://github.com/develar/branch-deck/commit/e761e259f138910aed73d913793008f58f570f8c))
* **patronus:** a robot whose branch, or every branch of its whole stack, landed restarts no more ([876899e](https://github.com/develar/branch-deck/commit/876899ef0b90f88f103f72044798971cbdcfcd5a))
* **patronus:** the merge closes the pull requests of what it landed by content after a change below its commit ([2d64627](https://github.com/develar/branch-deck/commit/2d646274c5ac4824c6e153566a607a1eff79b055))
* **prompt:** a cut list never leaves out only one, in the prompts for an agent, the app and bd ([d25d003](https://github.com/develar/branch-deck/commit/d25d0034c2765f44fcc57203e5874a6b38e91518))
* **pull-request:** Create Pull Request… of a branch that landed is disabled with the reason of its next step ([cb80079](https://github.com/develar/branch-deck/commit/cb80079b8b51d77f367ae5c154b3ac1ed1d5a9ff))
* **pull-request:** Request Review… opens its popover in a repository without Patronus ([fe7b05f](https://github.com/develar/branch-deck/commit/fe7b05fffb92140665d7b9f832934e32bc9d26c5))
* **review:** Your Turn keeps its count in the collapsed header and says 50 of 63 without Show More ([9c695e6](https://github.com/develar/branch-deck/commit/9c695e693859024c581ead39510687b04ced6fa6))
* **settings:** the main window writes settings.json one write at a time, in the order of the changes ([da2a8b9](https://github.com/develar/branch-deck/commit/da2a8b97be825d92ac0a934739081ca1f1cc5712))
* **stack:** a second request of the push of the stack branch alone joins the one that runs ([e04bb02](https://github.com/develar/branch-deck/commit/e04bb02f58565d4adeeb5275ee9cd385b1d855f4))
* **stack:** a small forking stack asks for the whole stack's approvals, and its root's popover offers it ([09a8c59](https://github.com/develar/branch-deck/commit/09a8c59aa2acbf057367048b99a2ac1fc9136fb1))
* **stack:** Push Up to Here offers nothing for a landed commit on every surface, and leaves out a branch a merged Safe Push landed ([49d0edf](https://github.com/develar/branch-deck/commit/49d0edf70ab3bc49d12f4bd4617b381c4720df4b))
* **stack:** Request Review… of the whole stack's pull request is in its actions, at the header or the root's row ([0a9c9b2](https://github.com/develar/branch-deck/commit/0a9c9b292ba35026cf7c70df99e625cb99ca5a06))
* **stack:** the push of the whole stack branch alone shows its progress where the pushes of the stack show ([6939eaa](https://github.com/develar/branch-deck/commit/6939eaae273d7d2fae3e349bb766b535f6f433b7))
* **stack:** the stack branch is held once every branch of its stack landed, and a landed branch is only left out of Push with Children ([aa00eb9](https://github.com/develar/branch-deck/commit/aa00eb9e7260ca1f7999637b18159b268a7d900c))
* **stack:** the stack's texts say only what holds ([58ea248](https://github.com/develar/branch-deck/commit/58ea2484d3f29447db4cfae0d0bb7b2ae5c0e923))
* **stack:** the start of a small stack's whole stack shows its steps in the root's slot, where it was asked ([9b2a11d](https://github.com/develar/branch-deck/commit/9b2a11d9d8eb7dc53e851be9cd9b7791607cf103))
* **test:** bd update tests import serde_json::Value on Windows too ([1d40d6c](https://github.com/develar/branch-deck/commit/1d40d6c56bb95a4c64fd42a068ff7845ae0364c6))
* **text:** every cut list keeps the rule of d25d0034, in bd check, the failed checks, the dropped commits and the app's lists ([4caeb5b](https://github.com/develar/branch-deck/commit/4caeb5bc81d06e5b24bcdbd341020c88687502b7))
* **text:** the input of the branch naming and a failed check without a name keep the cut rule of d25d0034 ([79c472f](https://github.com/develar/branch-deck/commit/79c472ff061cf756b6d9dee09ecb5809be5c0fb2))

## [0.19.0](https://github.com/develar/branch-deck/compare/v0.18.0...v0.19.0) (2026-10-18)


### Features

* **bd:** bd pick lands the commits of another worktree on this branch, --follow moves the worktree along ([8a79d19](https://github.com/develar/branch-deck/commit/8a79d19d1db043a15b5329c937f3a41e6de69c32))
* **bd:** bd safe-push --whole-stack, with the robots, pull request and readiness of the stack branch ([04da2bc](https://github.com/develar/branch-deck/commit/04da2bc9c0aec41d8ca4a8952119cc57fb334564))
* **bd:** bd safe-push lands a stacked branch with its parents ([bcb0d25](https://github.com/develar/branch-deck/commit/bcb0d25a02ac83b6c8b6e6de1a81a2e46d029890))
* **bd:** bd suggest names the commits a plan gives a new stacked path ([8c1372a](https://github.com/develar/branch-deck/commit/8c1372af63e34574b4d601db03194e5e2772340f))
* **bd:** bd suggest names the commits a plan keeps and moves ([81e34e6](https://github.com/develar/branch-deck/commit/81e34e63fa7078b83695b6d350ca0984fdfae654))
* **check:** a branch that changes, removes or declares again what its tree uses is a dangling reference ([f6beb6c](https://github.com/develar/branch-deck/commit/f6beb6c88ccb719a723b227127e1fb4ef8c0e5e5))
* **check:** a build of bd check --build that passed on a tree is not run again ([d6a6845](https://github.com/develar/branch-deck/commit/d6a6845e550a0cb8b30516d496b23cd42d1e2f6d))
* **flows:** one click picks a merge up, review windows switch the main window, a moved remote that loses nothing is pushed ([695f9ec](https://github.com/develar/branch-deck/commit/695f9ece25edcc895d791ab9cd5650479cf95fa7))
* **menus:** the preview, the review window and the commit preview offer the row's whole menu ([b402eb9](https://github.com/develar/branch-deck/commit/b402eb960142504f3b7c1e4f07b0c845f4d5f4be))
* **patronus:** a Safe Push of a branch lands it with what it is built on, in one robot, its form where it was asked ([d489fca](https://github.com/develar/branch-deck/commit/d489fca53bd7dff48e00acdecda81306ccee8601))
* **patronus:** Safe Push is an action, its popover only when it has something to say ([0a71ea3](https://github.com/develar/branch-deck/commit/0a71ea39f358eef9059ea5cd9fcd5ac348008351))
* **patronus:** the start, the restart and a review request keep their names; the push is part of them ([7a7ba94](https://github.com/develar/branch-deck/commit/7a7ba94553ea6ed7c8e08189ca7677aeabeb3df4))
* **pull-request:** Create Pull Request… for any branch without one; its dialog pushes the branch first ([96f315e](https://github.com/develar/branch-deck/commit/96f315ee30ab8cbc312ca84a7c942e0a98cd78b7))
* **pull-request:** every pull request of a virtual branch goes into the baseline ([5432591](https://github.com/develar/branch-deck/commit/543259131e59b0bb750d803d1ab43808735a109e))
* **push:** a stack pushes in one atomic push, in the app as in bd ([4ab403c](https://github.com/develar/branch-deck/commit/4ab403cd95b865560af88801c3062dc90be09b7d))
* **push:** one push for the actions that need the remote, its refusal said in place ([8b09111](https://github.com/develar/branch-deck/commit/8b091116e7e0bfb364fc6629edf7016fc613f07b))
* **push:** Push with Children is always offered on a stack root ([0a8abdb](https://github.com/develar/branch-deck/commit/0a8abdb83700fdbc14a6c6852242c168b06e57d7))
* **review:** search the files of a review with /, the preview's Files closed at first, one file header ([01e6b65](https://github.com/develar/branch-deck/commit/01e6b65230e80ffcc9296c25fe06c3602480874d))
* **stack:** Safe Push Whole Stack from the stack header ([1d00772](https://github.com/develar/branch-deck/commit/1d00772016e1ccd5687ccfa57e48a3fab0d170fd))
* **stack:** the whole stack as an object in the app: its robot, pull request and menu ([38237b7](https://github.com/develar/branch-deck/commit/38237b7e44e783e9e260344343480027dd809fa8))
* **symbols:** `this(…)` and `super(…)` of a constructor call a constructor of their type ([6b4130d](https://github.com/develar/branch-deck/commit/6b4130d6c23c616b6273726e3cdd18e2254a4314))
* **symbols:** a call in a subclass of a member its supertype has is an edge, `inherited` ([7a2d828](https://github.com/develar/branch-deck/commit/7a2d828d311e73309177eb52a72ba6e19f265a08))
* **symbols:** a use on a receiver of the member's type is an edge, `receiver` ([d13cfc4](https://github.com/develar/branch-deck/commit/d13cfc4ab3eb359348d4ceeb7c724d861546e931))
* **symbols:** Java and Kotlin name each other's declarations by accessors and the file class, `facade` ([8974d32](https://github.com/develar/branch-deck/commit/8974d32e0dab0cb7e544a7eedcd0d4ab7088e98b))
* **sync:** a forking stack also builds as one virtual branch {prefix}/stack/&lt;root&gt; ([9062769](https://github.com/develar/branch-deck/commit/9062769b20bd5f904d4a0382b33af0efc5bb6c7f))


### Bug Fixes

* **branch-menu:** a sync no longer empties the menu; its rewrites wait, disabled with the reason ([c6707ff](https://github.com/develar/branch-deck/commit/c6707fffef004707960a1fc68592a432a7796795))
* **check:** a changed declaration is proven only where the summary sees the break ([736cfc5](https://github.com/develar/branch-deck/commit/736cfc53aaadb2841bcd130d0c7d6d291b2f11dc))
* **check:** bd check --build hands its command to cmd as written on Windows ([59a74fc](https://github.com/develar/branch-deck/commit/59a74fccbd9d48f350c9af5c80bf33423e5666f4))
* **config:** a 0b1 boolean is refused on every platform, and git is no oracle for it ([cd325bb](https://github.com/develar/branch-deck/commit/cd325bb94aa19f6857431f0cb02e7e141069e3a6))
* **git:** on Windows a kill of git ends the git that the launcher starts, with its helpers ([105e496](https://github.com/develar/branch-deck/commit/105e4961bf8dd33b40bff7c8abdbbb27e521ac07))
* **patronus:** the Safe Push form waits for the rules before a push into an approved pull request ([d6f18ed](https://github.com/develar/branch-deck/commit/d6f18eda3591178e72cc9d4f51747e97259b6da4))
* **preview:** "⋯" of the branch and the commit preview is in the header, before the close button ([ce2462b](https://github.com/develar/branch-deck/commit/ce2462b93d56b10ea7f3016ed2d8b0bcc842820a))
* **symbols:** a member of a companion is one of the class around it, Java's through `@JvmStatic` and `INSTANCE` ([d0c67f1](https://github.com/develar/branch-deck/commit/d0c67f194eb6d5e184b407f0046ab5895e2ac273))
* **symbols:** a receiver's type stops at an extension receiver, a constructor parameter only in initializers ([fa8cf18](https://github.com/develar/branch-deck/commit/fa8cf18d0fedda12d76d3189e23a6b7a46ca54df))
* **symbols:** an inherited call needs a type without supertypes and no receiver further out with one, in Java too ([1c014ad](https://github.com/develar/branch-deck/commit/1c014ad37d121c1ec97c1ed56f682236b4ca8e87))
* **symbols:** Java names a member of a top-level object by the object only when it is `@JvmStatic` ([c44458e](https://github.com/develar/branch-deck/commit/c44458e828f234c08c449b47f4083194eaca9ef4))
* **symbols:** Java sees a Kotlin declaration only by the names the JVM gives it ([b968cf2](https://github.com/develar/branch-deck/commit/b968cf269c7f97be0feef2db6de2a2b0b3b262a5))
* **test-utils:** a fake CLI runs on Windows, as an exe beside its sh script ([6cd12b0](https://github.com/develar/branch-deck/commit/6cd12b04ba4ef93f6b7b853ca98702a0f8b354a4))
* **test-utils:** a test expects a directory as git prints it, `C:/Users/…` on Windows ([92c87c2](https://github.com/develar/branch-deck/commit/92c87c2f72dfc934569839a39c58a9ef8e396bde))
* **tests:** a test worktree is named as git names it, `C:/Users/…` on Windows ([134c069](https://github.com/develar/branch-deck/commit/134c0693e6259b924dbd753727b4d3a42b8c42eb))
* **tests:** on Windows a test needs no Unix tool on PATH ([7430bfe](https://github.com/develar/branch-deck/commit/7430bfe3fdf3a6d74f78a251c15ca0e9d44fc131))
* **tests:** the fixtures with names Windows forbids pass on Windows ([031a2c8](https://github.com/develar/branch-deck/commit/031a2c8cc10a9c0ec10bb2b9c7f535ac3c0473ba))
* **windows:** a test names a fake program in git config by a path sh reads back, `/` separators on Windows ([448e49d](https://github.com/develar/branch-deck/commit/448e49dd2152b1aec624b256047c9a840f249729))
* **windows:** clippy passes on Windows, the tree check boxes its git ([10db6dc](https://github.com/develar/branch-deck/commit/10db6dcd577be7211791c4316c61c78e9581fbbf))


### Performance Improvements

* **check:** the branches of a check build in parallel, as a sync builds them ([d61479c](https://github.com/develar/branch-deck/commit/d61479c07667d14b07e5a5f149be7fe43909006d))
* **sync:** a conflicting branch keeps its copies before the conflict on a ref and takes them from the object cache ([88e5d58](https://github.com/develar/branch-deck/commit/88e5d5804aa965a1594d52dce232939a7b4353df))

## [0.18.0](https://github.com/develar/branch-deck/compare/v0.17.0...v0.18.0) (2026-10-18)


### Features

* **bd:** the skill allows every bd command, so Claude Code asks no permission for bd ([b23537a](https://github.com/develar/branch-deck/commit/b23537a355aff8977ce429fe93e0789078da52da))
* **conflict:** with the symbols on, the conflict fix moves by the edges by symbols, and `bd check` names missing declarations ([0f4970a](https://github.com/develar/branch-deck/commit/0f4970a0806c81b3b488ae404dacde7ee80d254c))
* **patronus:** a Safe Push without review from the pull request dialog, with a profile the user chooses ([a53e27a](https://github.com/develar/branch-deck/commit/a53e27ab1b855170a5ad19b466b6241fc4e6d7a3))
* **patronus:** one next step of a branch, rendered by every surface; the Safe Push form driven by readiness ([8b461c0](https://github.com/develar/branch-deck/commit/8b461c0429550f151f0c95dd205c85c90e3f0fc1))
* **patronus:** Patronus judges the approvals of the pull request; readiness shared by the app and bd ([3ad7559](https://github.com/develar/branch-deck/commit/3ad75595e6b68690c9cf4588d70b58c5f9076565))
* **preview:** the close of a preview focuses the row of what it showed last, so D goes on from there ([dcb5930](https://github.com/develar/branch-deck/commit/dcb5930ace5700b056cf1b012570863fc27bdef1))
* **pull-request:** Request Review… asks the suggested code owners on an open pull request; bd request-review ([9a0d4d3](https://github.com/develar/branch-deck/commit/9a0d4d3b1098de89f2232f55bf8c6896d4e8ecb9))
* **pull-request:** Request Review… is the next step of a group nobody asked, in the slot, the menu and the form ([49a376a](https://github.com/develar/branch-deck/commit/49a376ad9d8e89825ae6957f2492e3b28b625cce))
* **review:** an approval of the user's pull request is news with Safe Push… ([72b5a68](https://github.com/develar/branch-deck/commit/72b5a68e7720efa354f1863c3f27afe69d37283a))
* **review:** the Create pull request dialog opens in the review window it was asked in ([a8b1416](https://github.com/develar/branch-deck/commit/a8b1416bce707e044283de54ec22e00065ebdcbb))
* **settings:** a Settings window with a sidebar of pages instead of the modal dialog ([d6dc7ca](https://github.com/develar/branch-deck/commit/d6dc7ca5a4908f9b032a95bed34b161518b242c6))
* **settings:** name the branches by the repository's own prefix first, in the app as in bd ([9cc9f09](https://github.com/develar/branch-deck/commit/9cc9f0982a1272190d018b1e4706ac7fc772229f))
* **settings:** one Settings button in the toolbar, and the prefix guide opens the field ([9603e10](https://github.com/develar/branch-deck/commit/9603e10031ed53b72fd5591da99a59a9eda1f16d))
* **settings:** read and write the branchdeck.* git config of a repository, the specific branch prefix first ([c344d6c](https://github.com/develar/branch-deck/commit/c344d6c8eaf1313fcb14683ed627ca84affdaa06))
* **settings:** Settings → Repository, the branchdeck.* git config of the selected repository ([7edc812](https://github.com/develar/branch-deck/commit/7edc812332f460f99fa59e79fa45e0d14c1a0cc1))
* **stack:** with the symbols on, a stacked branch that applies alone names the names it uses of its parent ([7b6c80a](https://github.com/develar/branch-deck/commit/7b6c80a277c5de76cc55a00699a756c7671d4a65))
* **suggest:** with the symbols on, an edge by symbols orders the clusters and never joins them ([20a9661](https://github.com/develar/branch-deck/commit/20a9661130166b4bcf74edf29922bdc24d802d4a))
* **symbols:** a call links to the overload its arguments select ([1898ebd](https://github.com/develar/branch-deck/commit/1898ebd57f8a7c46abe3c8fbf47d5258147d9bc9))
* **symbols:** a changed form of a member is a step its new uses need ([4e61e5a](https://github.com/develar/branch-deck/commit/4e61e5a26ee68f059ba34a8f1d6beb92aeb1420b))
* **symbols:** a constructor call needs the commit that adds its form ([7c290b9](https://github.com/develar/branch-deck/commit/7c290b95675f298b926ac9262c6577f57c687f2a))
* **symbols:** an override is a use of the member its supertype declares ([ead5f1c](https://github.com/develar/branch-deck/commit/ead5f1c0db6bb820ef5854d85cf898bafc7429bc))
* **symbols:** on by default ([408a5bc](https://github.com/develar/branch-deck/commit/408a5bcdd64930ca5af0cc86ba6279f0bfe2b53a))
* **sync:** every rewrite of the checked out branch takes the repository lock in its core ([72cdb5b](https://github.com/develar/branch-deck/commit/72cdb5ba21f36a92fcce7775a79211d8cb1799b2))
* **sync:** sync_branches returns a SyncReport of what it read and the tips it left ([c4f48d1](https://github.com/develar/branch-deck/commit/c4f48d1017665686cb0f9c6858e7f2bf8624bd68))
* **title-bar:** Linux draws its own title bar as IntelliJ does; one main menu for Windows and Linux ([9faf49a](https://github.com/develar/branch-deck/commit/9faf49aa669092f8523bea0eb9e99ad345fafdf4))


### Bug Fixes

* **app:** the memory of the patch cache is bounded: range files by bytes, the warm by repositories ([6f28107](https://github.com/develar/branch-deck/commit/6f28107efe5c0c950123f2fd00955984ae5aa761))
* **check:** a remembered merge whose tree gc pruned is merged again ([c0e76f2](https://github.com/develar/branch-deck/commit/c0e76f20b4adc23e5712d25d6eb7baf2bdd2bd90))
* **check:** the cached changed lines don't depend on the user's diff.indentHeuristic ([75e7c42](https://github.com/develar/branch-deck/commit/75e7c42fa473d0206e42a13ec401fb4cb5de6a1e))
* **check:** the dangling-reference check reads the paths of the raw entries ([819cfa4](https://github.com/develar/branch-deck/commit/819cfa4a0fe2e5e0eaa9c8a29a5d4910e3c428a4))
* **check:** the dependency edges don't depend on the user's diff.algorithm or diff.interHunkContext ([bde8270](https://github.com/develar/branch-deck/commit/bde8270b669d564f8897b91aad604661ac04b964))
* **detection:** a merged branch counts the commits its merge brought in ([a5cefa7](https://github.com/develar/branch-deck/commit/a5cefa7b32195e9392673fd59c4d8945e99737a1))
* **detection:** detect the tip a branch was listed with, not its name ([895d75e](https://github.com/develar/branch-deck/commit/895d75ee6487306e763fc6a0dfae92941280a2d1))
* **git-ops:** an undo of a rewrite takes only full commit ids ([9083ad1](https://github.com/develar/branch-deck/commit/9083ad15e8c321bda7043958d7ffc6880702ce0b))
* **git-ops:** one reader of the current branch, by its full name, not git's heads/&lt;name&gt; ([7391457](https://github.com/develar/branch-deck/commit/73914575ccd58c6b7ce7c8e684911900cce640b7))
* **git-ops:** temporary refs are deleted with compare-and-swap on the commit written on them ([7640d66](https://github.com/develar/branch-deck/commit/7640d66fc67626ac0112e4b66c21610f88f91453))
* **git:** a resolve session deletes its temporary refs with compare-and-swap, in one transaction ([dc56fbd](https://github.com/develar/branch-deck/commit/dc56fbd63123342de4cb84962886c7f40bf2d33b))
* **git:** merge-base exits with 1 for no or none, any other exit is an error with git's message ([f92cba1](https://github.com/develar/branch-deck/commit/f92cba1e227e0a801768d7b39813c8774113b674))
* **git:** name the staged paths a drop would lose from -z diffs, not from read-tree's message ([b25c920](https://github.com/develar/branch-deck/commit/b25c920952f0070dd3040e546ea94fe7136bac42))
* **git:** resolve_tree_id and the stack parents' undo walk read their revision after --end-of-options ([7df6f2e](https://github.com/develar/branch-deck/commit/7df6f2e9fa92abe19dc7da7c4a956246c4f56627))
* **git:** revisions from the user follow --end-of-options ([7b7ba21](https://github.com/develar/branch-deck/commit/7b7ba21b6a4356f00e114aff5eb20679c3b7e5ac))
* **git:** the commit list on a local baseline leaves out every root ([8a878ee](https://github.com/develar/branch-deck/commit/8a878ee242a77771f3431e96957ae2b804b99adf))
* **git:** the conflicting paths of the conflict view are literal pathspecs ([e840207](https://github.com/develar/branch-deck/commit/e840207fe304354f6d7ef6bfd4be3f3b506d097e))
* **git:** the missing commits of a conflict from one log -z, whole messages and parents ([905cea9](https://github.com/develar/branch-deck/commit/905cea9dee1679ad0f1b02bd695cbf27144d5624))
* **git:** the paths of an update stay bytes, so a path that is not UTF-8 names its index entry and file ([a34f36c](https://github.com/develar/branch-deck/commit/a34f36c714677818ef8ce5802df078b53bb47fa5))
* **git:** the remaining merge-base callers outside the sync go through git_ops::revs ([9f93d67](https://github.com/develar/branch-deck/commit/9f93d67085d9417048ce5daf4afae023e545a144))
* **menu:** reasons in descriptions, one name for Squash Fixups, a stable id per branch menu item ([08ba5b0](https://github.com/develar/branch-deck/commit/08ba5b072d7a2512c2b6dc96a31089ef8ae31446))
* **object-cache:** the last handle closes the LMDB environment, so no System V semaphore set is left behind ([a023d00](https://github.com/develar/branch-deck/commit/a023d0086a3e451b0754ec9bf39b901642de3747))
* **outgoing:** the overview says why a branch with a pull request is not outgoing ([a36a4f4](https://github.com/develar/branch-deck/commit/a36a4f4d21e8f82af43cf4c5014ccfcec3977446))
* **patronus:** robot toast steps are decided again at the click, the merge toast's Fetch only when it brings something ([a7fe83c](https://github.com/develar/branch-deck/commit/a7fe83c9b6d04cced1e3528d20330eb31f9a6fd8))
* **patronus:** S says why in a short title, the form leads with missing approvals, retarget only a former parent's base ([73528c2](https://github.com/develar/branch-deck/commit/73528c22f1c58105bc2d5a1a22770506b94cf065))
* **patronus:** the findings of the next-step review ([a365255](https://github.com/develar/branch-deck/commit/a365255a3be7ca8fe0cf13f26d4470fbc00ad318))
* **patronus:** the needs-review popover names the pull request, not a merge request ([2b9ab09](https://github.com/develar/branch-deck/commit/2b9ab091fa3b3b7cb58cbf6cf71978f0e3b82787))
* **patronus:** the Safe Push form pushes only by content, not by hash ([449feb1](https://github.com/develar/branch-deck/commit/449feb1fd8a68954a2d779514b80df40e5619fd1))
* **pull-request:** no Create Pull Request action that does nothing ([bc07d6c](https://github.com/develar/branch-deck/commit/bc07d6c28994a220569626d93eea1d97e64c3cff))
* **pull-request:** the Create pull request dialog holds its footer; no row of a dialog widens it past its card ([3932ccf](https://github.com/develar/branch-deck/commit/3932ccfe4c4a3f9b34ecc2825822a7868105da84))
* **push:** one push in the branch menu, named and pushing as the row's push button ([c1a47d7](https://github.com/develar/branch-deck/commit/c1a47d7dba12a384ddd3475d37657ab977ed3902))
* **remote-status:** the push time from the newest push entry, also for a `{` in the name ([e46d43c](https://github.com/develar/branch-deck/commit/e46d43c07111beb895e0e79fa43dc905e1a399a1))
* **review-requests:** the row menu blocks Approve and Safe Push as the review does ([28b4eb3](https://github.com/develar/branch-deck/commit/28b4eb352b0bf7cadeb162bd2b49eebbd69d01b3))
* **review:** a review window shows when its first diffs are ready, not 3 s later ([e644cb2](https://github.com/develar/branch-deck/commit/e644cb24fd9128996f0451f8e3680583884211c4))
* **review:** the forms of the review take the focus on each open, also while they still close ([0cbff84](https://github.com/develar/branch-deck/commit/0cbff848ce350750c574247d21258c3e8298de27))
* **settings:** the texts of Settings → Repository read as plain sentences and follow the prefix order ([d4eeb3a](https://github.com/develar/branch-deck/commit/d4eeb3a751fe9debc94ad14c9af8a5b7de06fea5))
* **symbols:** a reference by the receiver's type is a use of the extension of the file ([a07f71e](https://github.com/develar/branch-deck/commit/a07f71e33bc0629f40de4fbcfd8676e1c83fe1b8))
* **symbols:** moves keep each entry's origin, factories and extensions need visible, bare uses ([901d266](https://github.com/develar/branch-deck/commit/901d2668a41a92a49df2b202341a24edc76229bf))
* **sync:** a tie of authors takes the one seen first, so the email of a branch stays the same ([c3daf84](https://github.com/develar/branch-deck/commit/c3daf84ac99458d9507799b2c4bc2fbc48af3a86))
* **sync:** delete an archived branch with CAS on the tip it read ([87c624d](https://github.com/develar/branch-deck/commit/87c624dbf770ca134162164c9715ac8a6e90846f))
* **sync:** move each virtual branch only from the tip the sync listed ([4fb4adc](https://github.com/develar/branch-deck/commit/4fb4adc47749115e1927bd7383ca71415d5fc4ae))
* **sync:** the focus check sees a fetch of an upstream other than master or main ([ff19bea](https://github.com/develar/branch-deck/commit/ff19bead457d044877355ff9970f8c88f7e3538f))
* **title-bar:** the Windows caption glyphs as escapes, not as private-use characters ([1156f02](https://github.com/develar/branch-deck/commit/1156f02636173f0cc8937886ef78f10ee0058602))
* **update:** the tracking ref of the check is a full ref name ([a7297f6](https://github.com/develar/branch-deck/commit/a7297f677e80eaeee6bb7a9488b2f4a558a426fa))
* **windows:** the unit tests of the app crate get the Common-Controls manifest; CI checks rustfmt on Windows ([b7e5e3b](https://github.com/develar/branch-deck/commit/b7e5e3be8575ce6bee3c273f20790990804fb84f))


### Performance Improvements

* **app:** the GitHub repository of the pull request commands is resolved once per repository config ([b71b71b](https://github.com/develar/branch-deck/commit/b71b71bb94682b637bb1d8ff15d22ab5fc376e78))
* **app:** the Patronus commands read the Space repository with one push URL and share the app's GitHub repository ([d4e10c9](https://github.com/develar/branch-deck/commit/d4e10c9ee92ebf8b73e6e17c483cd31730ec02c6))
* **bd:** a group plan's descriptions are compared with the command's config, not a read of their own ([5dfb017](https://github.com/develar/branch-deck/commit/5dfb017897da80ec983569750af6b061d61a9f48))
* **bd:** bd push and bd safe-push go on with what their sync read; one push_refs for the app and bd ([70db8ee](https://github.com/develar/branch-deck/commit/70db8ee5f9ee7881e52a8a57537eb3696153f958))
* **bd:** bd takes the repository lock in the common git directory its context resolved ([58455b1](https://github.com/develar/branch-deck/commit/58455b132b67144ee78265284c478ca953ed4cad))
* **bd:** one git config per bd command: the context's, which the sync takes ([3965356](https://github.com/develar/branch-deck/commit/39653561e2011a38a9b6932549c25959df7649a0))
* **bd:** safe-push checks its dangling references on the sync's report, 9 processes fewer ([c0b7dba](https://github.com/develar/branch-deck/commit/c0b7dba689a81b85e3938d4249d8e1e2766d826a))
* **bd:** status, robot and request-review group on the sync's listing of the baseline and the branches ([e19b13d](https://github.com/develar/branch-deck/commit/e19b13d1efe704c9f4a5c1aa9101283255411c6e))
* **bd:** the grouping of bd takes the stack setting and the descriptions from the command's config ([dac1627](https://github.com/develar/branch-deck/commit/dac1627a16623fe32a935e9688ebecfc955b41e3))
* **bd:** the object cache opened once per command ([04909fe](https://github.com/develar/branch-deck/commit/04909fe063568a3876ea35e5f8cb53d5c0cc74bf))
* **cache:** the merges and commit trees in an environment of their own ([fa6103f](https://github.com/develar/branch-deck/commit/fa6103fe57153e4c7b63894606875d12dfbe3714))
* **check:** bd check --build asks which paths each tree has with one cat-file, not one ls-tree per path and branch ([5ec7adb](https://github.com/develar/branch-deck/commit/5ec7adbb22548eac0c56f18f59f077bb71ff8cf0))
* **check:** one log for the commits of the existing copies per check, not one per branch ([42281fd](https://github.com/develar/branch-deck/commit/42281fd9c5245517a150924c2e312db11b7f6978))
* **check:** the changes and the line graph of the commits once per session ([1c998f3](https://github.com/develar/branch-deck/commit/1c998f383a8d30cc136eb366279f7770db809193))
* **check:** the checks of a session share the commits of the existing copies and the baseline commit ([5b0af4b](https://github.com/develar/branch-deck/commit/5b0af4b43072d587d61619aa98c68887270f89c7))
* **check:** the memo of a check writes its merges in one transaction, not one per merge ([de70f8b](https://github.com/develar/branch-deck/commit/de70f8b5f7bef1647cda9a98d30f00cfb116209e))
* **check:** the pending merges of the memo by key, not a scan per lookup ([9bfb1fb](https://github.com/develar/branch-deck/commit/9bfb1fb55b1b6fde1ba8c9b1fe391f23f06f405c))
* **check:** the trials of a session detect the parents without commits once ([5adc09c](https://github.com/develar/branch-deck/commit/5adc09cc275cf055f8986890c1d28cf00a7a98b2))
* **dependencies:** only the declarations on the changed lines are compared, when a file keeps its namespace ([a1c54db](https://github.com/develar/branch-deck/commit/a1c54db9875f3e8ed3e372b79c1b3f7aeb71f312))
* **detection:** one cherry-mark walk for the counts and the integration commit ([8586554](https://github.com/develar/branch-deck/commit/8586554c177b1a4c0022b204080a9004dc99f1ab))
* **detection:** one merge-tree per branch in the squash fallback ([d319b3c](https://github.com/develar/branch-deck/commit/d319b3ccf72b43eaeca82e9841fa5d6052909b08))
* **git-ops:** finish_pending_update reads the worktree once ([a8639d1](https://github.com/develar/branch-deck/commit/a8639d1c7c154b1eaa30627c545befacbae1f24a))
* **git-ops:** hash lookups for the conflicting paths, the landed and the local commits of an update ([b3dc6f1](https://github.com/develar/branch-deck/commit/b3dc6f11a4541b1274195a815e2d90a4c963466b))
* **git-ops:** one first-parent history reader, never the whole history ([4d93446](https://github.com/develar/branch-deck/commit/4d934464bf8631bcdf881cd7cc6409e1a2c92d97))
* **git-ops:** read each tree, commit and identity of a rewrite once ([6971a32](https://github.com/develar/branch-deck/commit/6971a3295e44356e9f9943966aaf1f10b4963e6f))
* **git-ops:** the empty tree of a rewrite from the length of an id, without hash-object ([5d013a4](https://github.com/develar/branch-deck/commit/5d013a482a36a9f710199289142ffb007958a232))
* **git:** the report of a conflict from five processes, down from eight ([647c222](https://github.com/develar/branch-deck/commit/647c22217711c1bea9fde1b96126701ea6fbb511))
* **remote-status:** a remote branch at the branch's tip needs no walk ([4bea265](https://github.com/develar/branch-deck/commit/4bea26518cd44c3a37e2ad1b859067887b437aeb))
* **remote-status:** the walk of the remote commits tells the fast-forward ([a5c9b43](https://github.com/develar/branch-deck/commit/a5c9b4342293d400306f90ba1e2bc6c9e7475950))
* **review:** a range reads its files with its patch in one git process, and a branch review is read ahead ([5292598](https://github.com/develar/branch-deck/commit/5292598bed12a5a4b8c05722031535ddafcd1711))
* **review:** a review window starts its reads with its page, beside the load of its route chunk ([cec93f7](https://github.com/develar/branch-deck/commit/cec93f7d1d6c42dfbb28e5b4b10715e164aebb31))
* **review:** patches from a backend cache, warmed for the listed commits ([750dffd](https://github.com/develar/branch-deck/commit/750dffd54c6ae0938674d6530e3eab98a3b544bd))
* **sync:** a sync reports a conflict without its contents, the conflict view reads them when shown ([debf6fa](https://github.com/develar/branch-deck/commit/debf6fa3f1d8562a442b576e9fde0f402d80f433))
* **sync:** one git config per sync for the stack setting and the descriptions; booleans as git reads them ([31d401a](https://github.com/develar/branch-deck/commit/31d401a9f55b23093df5e2bdf5bddf7c8c28da0b))
* **sync:** one merge and one commit process per branch, remote status without git for unchanged commits ([0f335de](https://github.com/develar/branch-deck/commit/0f335de952c26d65d8fc7c0264e59c80a5e2b48b))
* **sync:** read the baseline, HEAD and the branch listing once per sync (RepoFacts) ([13c3102](https://github.com/develar/branch-deck/commit/13c3102e1718c9e382230c4f728bcca8383da79f))
* **sync:** read the date of the sync base once, before the builds ([dfa286e](https://github.com/develar/branch-deck/commit/dfa286e01734a2fdb71a21d0c249a0ad55ee795f))
* **sync:** remember the conflict views in the object cache, so an unchanged conflicting branch runs no git for its conflict ([60ce24e](https://github.com/develar/branch-deck/commit/60ce24eb6783ab8f085ae906eaecc1e3998bb431))
* **sync:** remote statuses of unmoved commits come from the object cache, push times from one reflog ([41be404](https://github.com/develar/branch-deck/commit/41be40428900d27ca161234ea243f77fd07849cb))
* **sync:** the builds and the detection of a sync share one limit of parallel git work ([958b668](https://github.com/develar/branch-deck/commit/958b66851c2e0d9a15b8a54d5d3edf1f8ec65b32))
* **sync:** the landed state's path comes with RepoFacts, and an up-to-date branch reads no landing ([34b6e4f](https://github.com/develar/branch-deck/commit/34b6e4f96063f60759131a99e1a397fe685c3c9c))
* **update:** the preview compares a symlink with the blob id of its target, without hash-object ([ba6a021](https://github.com/develar/branch-deck/commit/ba6a021e80226a6ae196fee45dbf838969e2d925))

## [0.17.0](https://github.com/develar/branch-deck/compare/v0.16.0...v0.17.0) (2026-10-17)


### Features

* **branch-review:** a branch is reviewed only in its window ([69c6083](https://github.com/develar/branch-deck/commit/69c608337b2ec916eb0e893db8431c308a45892a))
* **cache:** each store of the object cache has its own version, so a new value type keeps the other stores ([6fabec8](https://github.com/develar/branch-deck/commit/6fabec8325d03c1e90cdf81f89785e1e954bf2f7))
* **check:** `bd check --fix` finds the regroup after which the conflicting branches apply cleanly ([a9a8ca5](https://github.com/develar/branch-deck/commit/a9a8ca54c6cf03e501745e91c668522ba05d8c4a))
* **code-symbols:** declarations, imports and references of Kotlin, Java, Rust and TypeScript files on tree-sitter ([089d90a](https://github.com/develar/branch-deck/commit/089d90a91c21220c08e834c97e8557fa9198865a))
* **commit-review:** a commit is reviewed only in its window, Space keeps the quick preview ([7163aeb](https://github.com/develar/branch-deck/commit/7163aebeef05091701b00712a0821171ca29de3a))
* **commits:** `bd commits` names the edges by symbols: `via` and the names of each ([580995b](https://github.com/develar/branch-deck/commit/580995b594c42abb9ad907913a69aa49e8b095d2))
* **commits:** the cached changes of a commit carry the full blob ids before and after each file ([13825a2](https://github.com/develar/branch-deck/commit/13825a2a20b3895d0fb8bc9b0f6b86bc1e2efb4b))
* **conflict:** one view of the conflicting lines on the diff engine's unresolved file, instead of the Diff View and the 3-way tabs ([d3acd70](https://github.com/develar/branch-deck/commit/d3acd70cab3d0b3b4eea683024dd3ad1d3b03ffb))
* **conflict:** the conflict view offers the fix a trial build verified and applies it with Undo ([ff33c25](https://github.com/develar/branch-deck/commit/ff33c25e3157dade8ecafae0f508eac683c8ad37))
* **conflict:** the fix from the branch menu, the branch preview and the conflict windows ([81d5b73](https://github.com/develar/branch-deck/commit/81d5b73ecc45e8c653fcd9de68044a240821c73a))
* **conflict:** the missing commits name their branch, and the explanation says which branches changed the files first ([bae55ff](https://github.com/develar/branch-deck/commit/bae55ff73745d10b710d221706c94270ff490f11))
* **dependencies:** dependencies between commits by the symbols they declare and use, on tree-sitter ([fe7d6cf](https://github.com/develar/branch-deck/commit/fe7d6cf56953d530f65ccab257cbe8abbfd5655a))
* **dependencies:** the building blocks of the symbol scan: blobs as bytes, trees, module roots, the summary store ([44cd821](https://github.com/develar/branch-deck/commit/44cd8214aa45beb9be9918026a89f2c9ef4c7450))
* **pull-requests:** create the pull request in the app, with the suggested code owners as reviewers and the user as its assignee ([1c3ca1e](https://github.com/develar/branch-deck/commit/1c3ca1eb57b9f6467f3a8acf6959d8ee99b003d5))
* **review-requests:** a pull request is reviewed only in its window ([809a1de](https://github.com/develar/branch-deck/commit/809a1de13f42a02ecf97f1fb1f51206242175d4c))
* **review:** every window draws its title bar; one review sidebar; file rows give their width to the name ([c735001](https://github.com/develar/branch-deck/commit/c7350011e1d51ca9837c97e3091a9e794b5a2fb3))
* **update:** one progress from the click to the end, its steps in the tooltip ([58e41f5](https://github.com/develar/branch-deck/commit/58e41f5585857fa1940ca1e18d2ddc1d417421c1))
* **windows:** a sub-window shows once its page painted, and two quick opens build one window ([b248829](https://github.com/develar/branch-deck/commit/b248829e630e73289f2842c4a0c2494f6726afe5))


### Bug Fixes

* **auto-update:** perform_update_check is pub(super); clippy checks the auto-update feature ([452dbc3](https://github.com/develar/branch-deck/commit/452dbc3c7f49859c79d4291fc06dd5fdf9202add))
* **check:** a dangling-reference fix is offered only when a trial build proves it ([68ba37f](https://github.com/develar/branch-deck/commit/68ba37f23e67eb01b80d2cdb0024cebf0f56f5bc))
* **check:** the syntax trees take the comments, strings, locals and still-bound names out of the dangling references ([9583655](https://github.com/develar/branch-deck/commit/9583655705272dc01619aadce437427203bf621a))
* **commits:** Review Changes of a commit row's menu opens the review ([651af8e](https://github.com/develar/branch-deck/commit/651af8e6a0fea5d8c205cca78f18ec491e5a593d))
* **suggest:** a cycle of stacked clusters is broken inside it, not at a cluster that waits on it ([aa86b99](https://github.com/develar/branch-deck/commit/aa86b991669444c4c549bacf5e1681043f4f6dfb))
* **suggest:** a repair joins what the lines of a conflict need, and one mention takes no issue into a prefix branch ([18df05d](https://github.com/develar/branch-deck/commit/18df05dd049fca755bf9d4f800a1a2fb9c8e7e73))

## [0.16.0](https://github.com/develar/branch-deck/compare/v0.15.0...v0.16.0) (2026-10-16)


### Features

* **bd:** `--allow-append` accepts a HEAD with a peer's commits on top of `--expect-head` ([940379b](https://github.com/develar/branch-deck/commit/940379b5d147c2d0937c442e28bdbc26e1e32a81))
* **bd:** `bd check` names an inverted stack and the fixes that build ([00b89ac](https://github.com/develar/branch-deck/commit/00b89acbab99e070fc67c69145213cc4969aca1a))
* **bd:** `bd check`, `bd suggest` and `bd safe-push` find a removed declaration that the branch still uses ([ec33138](https://github.com/develar/branch-deck/commit/ec33138dfa8206cd12fecf88df0cf8d9f27e730e))
* **bd:** `bd move-hunk` moves a file's change between two commits ([fce478e](https://github.com/develar/branch-deck/commit/fce478e1d4f7677370dc6865f60e3d8194c61a91))
* **bd:** `bd sync` names the push each branch needs ([1619edd](https://github.com/develar/branch-deck/commit/1619eddd2f1e59f912ff52ff6e4f6c76b78ff39f))
* **bd:** a mutual dangling reference names its fix: move the commit, or a ready `bd move-hunk` ([2a08928](https://github.com/develar/branch-deck/commit/2a089284fc470dc87540ff7de7ae0dd31d23ef9a))
* **branch-review:** D reviews in the branch preview; W moves it to the window ([191fca9](https://github.com/develar/branch-deck/commit/191fca928e3c4e32746bde57db3dcd1debbbbc0c))
* **branch-review:** the commits of a part carry their message and author ([e5c1022](https://github.com/develar/branch-deck/commit/e5c1022adcb3d07bed4f5e0048d2af0c25a7080d))
* **branch:** one source of push and Safe Push blockers; the branch window on the link ([5146753](https://github.com/develar/branch-deck/commit/5146753a10a53381a1084ee08de81c8bf8b93040))
* **commit-review:** Review Changes and Open in Window for a commit; a commit-review window ([d457939](https://github.com/develar/branch-deck/commit/d45793916d66a818b63c2026873bab458e5d679d))
* **patronus:** Copy Prompt for Agent of a failed Safe Push, fast or with CI details ([ffb9a30](https://github.com/develar/branch-deck/commit/ffb9a30980c66738593903c87e730ea993194aff))
* **patronus:** the prompt and `bd robot` cover the whole stack a stacked branch's robot built ([6e57a9f](https://github.com/develar/branch-deck/commit/6e57a9fc582667f2acc1ef6372e06c9ec02be2c7))
* **patronus:** the Safe Push form and the move toast offer the unstack of a stacked branch that builds alone ([f0c5830](https://github.com/develar/branch-deck/commit/f0c5830398513f8ec284348453133f3f33d06bf5))
* **review-requests:** Changes are a range review; a commit opens Changes at it; D on a row ([bc80000](https://github.com/develar/branch-deck/commit/bc80000e3827d1fb435a79373b5fb9c9f2f25058))
* **review:** a range review, its commits beside the diffs ([4e06a41](https://github.com/develar/branch-deck/commit/4e06a418ea175e51aaf619965081efd467772ef7))
* **rows:** D and W on rows; Open in Window in the menus ([ed22189](https://github.com/develar/branch-deck/commit/ed221895859b499745be448d01359ac5f02a0c2a))
* **stack:** a big stack is an island of its own below the branch table ([3f621e9](https://github.com/develar/branch-deck/commit/3f621e9c96a8f2dd9391365eea4dc61c0dfcafab))
* **stack:** a side stack collapses into its root; a quiet one starts collapsed ([cff832f](https://github.com/develar/branch-deck/commit/cff832f9e8587ba5743a1648431cb87b0ccb152a))
* **stack:** Push Up to Here pushes a stack up to one of its commits ([a8af2f4](https://github.com/develar/branch-deck/commit/a8af2f4ad4c617a3833724d8b4b61e6daa897a5d))
* **stack:** tell whether a stacked branch builds alone, in the app command and in bd ([62dfa18](https://github.com/develar/branch-deck/commit/62dfa18c949a192981b2bdc954e8d63a9fddd181))
* **stack:** the island header is the Actions cell of a row, and nothing pushes into a running Safe Push ([97f49d6](https://github.com/develar/branch-deck/commit/97f49d65d425f630d7146f4af7b88bea8bc42dcf))
* **ui:** one help popover anatomy, the ⓘ right after the title it explains ([4cecb9c](https://github.com/develar/branch-deck/commit/4cecb9c15833cf48ad1f82b964926695ac9e6ad9))


### Bug Fixes

* **bd:** clippy on Windows: the helpers of unix-only tests are unix-only, the Windows stubs expect `unnecessary_wraps` ([173a929](https://github.com/develar/branch-deck/commit/173a9298f5afa55a98e5eb9e16fc1b0621955d29))
* **bd:** the dangling-reference check finds what breaks on the IntelliJ checkout, and in seconds ([e91e0a6](https://github.com/develar/branch-deck/commit/e91e0a6cea25c7c89690dee290b62f1dd6cc4338))
* **build:** one version in package.json, LF in every checkout ([b5b7253](https://github.com/develar/branch-deck/commit/b5b72535705c8ec6dbb3994bcc784821958d7832))
* **install:** say why the installed binary does not start; the AppImage job has the libraries of a desktop ([c1cee68](https://github.com/develar/branch-deck/commit/c1cee682639987630f8731228e1012e532309b7c))
* **push:** one indicator of a stack push and of the push of the Safe Push form ([aec2b47](https://github.com/develar/branch-deck/commit/aec2b4798ca345e59125de231528bdfa16053022))
* **sync:** a mapping note is checked against the commit before its copy is reused ([8e364eb](https://github.com/develar/branch-deck/commit/8e364ebd7b5636861793d095526929702d18e1e0))
* **sync:** one sync at a time, shown once by the spinner of Sync ([5251902](https://github.com/develar/branch-deck/commit/52519025264bafe14c30634bb58fa8ab1b4258a3))
* **update:** a short agent prompt for a large conflict ([2d47cad](https://github.com/develar/branch-deck/commit/2d47cad39a28675f80fe1aa24baf316dba018e68))


### Performance Improvements

* **update:** a large conflict costs one replay and a bounded list at every level ([0ef85b7](https://github.com/develar/branch-deck/commit/0ef85b70a5ff5c9e73c99e4cfa1c1f0ac823b494))

## [0.15.0](https://github.com/develar/branch-deck/compare/v0.14.0...v0.15.0) (2026-10-16)


### Features

* **github:** a GitHub API client to replace the gh CLI ([cc4cd40](https://github.com/develar/branch-deck/commit/cc4cd4080d60684402602ebdadb7cbb1af7f0419))
* **github:** pull requests, Your Turn and the writes through the GitHub API, no gh process ([2f916ec](https://github.com/develar/branch-deck/commit/2f916ecc73000a8398e8bb4ce9f5914b121f248b))
* **github:** say that an organization may have to approve the sign-in, and offer Request Access ([45e4afc](https://github.com/develar/branch-deck/commit/45e4afc0515816853239ed9376ec2a0923479d02))
* **github:** sign in to GitHub in the app, without gh ([c99e3bb](https://github.com/develar/branch-deck/commit/c99e3bb71577ee96bf3bb29e01928ddc95d6a286))
* **patronus:** a failed Safe Push is told once, with its next step, as a merge is ([70ab11f](https://github.com/develar/branch-deck/commit/70ab11f9c8d96c78e00d345be5d6361436a31bb4))
* **patronus:** a running robot whose required check failed is "Failing", told once with Cancel Safe Push ([092e260](https://github.com/develar/branch-deck/commit/092e26033384098b03ca4d4c719711f8296d6b81))
* **review:** a decision header for the review of a pull request, Approve the primary, and its own window ([d5d7bf9](https://github.com/develar/branch-deck/commit/d5d7bf979ef5160efe5ef47318506be9c1498aca))
* **row:** the Status cell says the robot, the Safe Push slot its next step ([ea2147b](https://github.com/develar/branch-deck/commit/ea2147bcd5cc374790dad87bab95003f1a330772))
* **sync:** Auto-sync on Focus syncs only what changed, and is on by default ([1e2e692](https://github.com/develar/branch-deck/commit/1e2e692f13639f7e5ced8936d2b85726bba047a5))
* **your-turn:** the reviews that wait for the user and the own pull requests handed back, one list ([82330a6](https://github.com/develar/branch-deck/commit/82330a64eec01047afde9c7b4fe0d4595bf373f3))


### Bug Fixes

* **github:** the hint's button says "Settings…" in a build without the sign-in ([d52ea42](https://github.com/develar/branch-deck/commit/d52ea42075b228f37e7c27b04db1d69633c2b795))
* **row:** a row shows the issue key once, not again in its title and its commits ([547050e](https://github.com/develar/branch-deck/commit/547050e72abb9944113eb9786e60b39d4b7dc80a))
* **stack:** the chip of a collapsed stack counts a failure as the header does ([a72a74b](https://github.com/develar/branch-deck/commit/a72a74bb9f3ca9e0e5c8f37c6863cf0b35f48b27))
* **sync:** no sync in the middle of a rebase; a sync of unchanged branches doesn't flash the rows ([2f1cc46](https://github.com/develar/branch-deck/commit/2f1cc46abd0b2509d34e56fa2afaea04e215a261))
* **update:** a sync follows every Update Project whose fetch finished, not only an applied one ([7d3f9cb](https://github.com/develar/branch-deck/commit/7d3f9cb3712799dbd0161ead39921a03cdf930a1))

## [0.14.0](https://github.com/develar/branch-deck/compare/v0.13.0...v0.14.0) (2026-10-16)


### Features

* **cli:** bd safe-push collects the approvals in the GitHub pull request, not a Space merge request ([e055f03](https://github.com/develar/branch-deck/commit/e055f031e46cfe3e43d6efe2600d993927876875))
* **cli:** bd safe-push starts a Patronus Safe Push or Dry Run with a merge profile ([d84950c](https://github.com/develar/branch-deck/commit/d84950cfe9d8d3fcd88e3d34331174cfff04bdb3))
* **patronus:** the estimate of a robot learns from robots of its merge profile ([c6023cd](https://github.com/develar/branch-deck/commit/c6023cdd34192eeffe113932d201c9bcdd6d19b8))
* **patronus:** the precise time left of a running robot, read only while its details are open ([22f39e1](https://github.com/develar/branch-deck/commit/22f39e1be298a7c936bbca64a3db77ce621dc352))
* **patronus:** the Safe Push form creates no Space merge request, the approvals go into the GitHub pull request ([87a0f4e](https://github.com/develar/branch-deck/commit/87a0f4ea168fffaa17c059eb8d23c9c451cab145))
* **patronus:** watch the robot of a reviewed pull request: polled, listed in the header, its merge told ([99980e0](https://github.com/develar/branch-deck/commit/99980e067add1098ee27a946636bf599f1b8368b))
* **review:** a branch review window with the stack and the files of each code owner ([e140c0a](https://github.com/develar/branch-deck/commit/e140c0a131152b36d1203cc0c6d222edbdb850d1))
* **review:** Approve and Safe Push a reviewed pull request with a plain /patronus merge ([74e3af2](https://github.com/develar/branch-deck/commit/74e3af205fe412f9b3235206239e5c4bbfc0330b))
* **review:** approve or request changes on a pull request from its review, in the preview and the review alike ([14b3f73](https://github.com/develar/branch-deck/commit/14b3f730544191a285023c33da0e44b6b693f376))
* **review:** review requests, the review fetch and range diffs ([275c3fc](https://github.com/develar/branch-deck/commit/275c3fcc1724ce8be3ebdf03ed22742e01638a90))
* **review:** test server: the head of a review from its branch, the keeps of the prunes ([6746f81](https://github.com/develar/branch-deck/commit/6746f815094f65d50fb7c15782b1be6d7fb9187c))
* **review:** the Branch Review window gets a footer with the branch actions ([35e1262](https://github.com/develar/branch-deck/commit/35e1262d2bb6006d35843cf0e88e177169e4f5ce))
* **review:** the commit preview of a review shows the whole message ([7a29654](https://github.com/develar/branch-deck/commit/7a2965447305bde677793a0907b55da49ca8eaaf))
* **review:** the contract of the review requests: types, command stubs, bindings ([4363e8b](https://github.com/develar/branch-deck/commit/4363e8bb6ffada9880da1136c8e3558b8c0efc88))
* **review:** the full message of each commit of a review range ([ff54dd4](https://github.com/develar/branch-deck/commit/ff54dd4676137e321e03f2e53180008f697fe791))
* **review:** the review commands and their test server routes ([6a0bfb6](https://github.com/develar/branch-deck/commit/6a0bfb6c388c49b24b2ed80925b087a2a011d1d2))
* **review:** Your Turn card, the review dialog, notifications and Settings ([39b8087](https://github.com/develar/branch-deck/commit/39b808724d0f8670c0285ce7795c728d08a7fd22))
* **settings:** the AI branch names have their switch in Settings ([ec25d19](https://github.com/develar/branch-deck/commit/ec25d1967a0f372e12aaba8ab146c9fed76da20e))
* **stack:** a stack reads as one block, full-width dividers only between the units ([78a281e](https://github.com/develar/branch-deck/commit/78a281e1c0732d573217fb9ab46d715b18b9ed48))
* **stack:** one size of a stack everywhere, "22 branches · 152 commits" ([9ac8437](https://github.com/develar/branch-deck/commit/9ac84371f9ed05a03ca956836581cccdfdfdae2c))
* **stack:** stack parents stack a branch without a history rewrite ([649a113](https://github.com/develar/branch-deck/commit/649a113e7290f503402fe432f7a6f2c20a489c58))
* **stack:** the graph highlights the path from the root to the hovered branch ([bb1dbf7](https://github.com/develar/branch-deck/commit/bb1dbf7cc2b56a0d8a99a15619a397f9858aba65))
* **stack:** the root row heads its stack, "22 branches", which collapses the stack into it ([925bace](https://github.com/develar/branch-deck/commit/925bace4ead61bdb8519b14adea947b3a606f920))


### Bug Fixes

* **archive:** archive before the rebuild, by namespace, never a checked-out branch ([7e77503](https://github.com/develar/branch-deck/commit/7e77503462cc913289cff88564e79cb129bba6bd))
* **e2e:** a reload starts from what the app wrote to its settings store ([826f0bd](https://github.com/develar/branch-deck/commit/826f0bd6835683af493b4228de6a372cac87ef30))
* **row:** the Safe Push slot holds still while a finished robot's details are open ([c9c809d](https://github.com/develar/branch-deck/commit/c9c809dbeccbc95e5f3991ff896bddb23dbe1978))
* **sync:** a remote status computed mid-push is dropped on arrival, not at the flush ([d43808c](https://github.com/develar/branch-deck/commit/d43808c0dcc42b87eef94d8028f96ee0b8420e23))


### Performance Improvements

* **frontend:** React Compiler compiles every component and hook ([a59baf7](https://github.com/develar/branch-deck/commit/a59baf73c3be1a9010ff25d045b3bfe8f1d95677))
* **frontend:** sub-windows load only their page, the Inter font is preloaded ([c09f7ab](https://github.com/develar/branch-deck/commit/c09f7ab2c4fcb8ece621103a69d6ebcff9f5de59))
* **sync:** one store update per batch of sync events, cached table structure ([ad5b2c7](https://github.com/develar/branch-deck/commit/ad5b2c71d216c882620d07aa98eb0cf463151c05))

## [0.13.0](https://github.com/develar/branch-deck/compare/v0.12.0...v0.13.0) (2026-10-15)


### Features

* a stacked branch's unpushed commits exclude its parent's ([c34e0f4](https://github.com/develar/branch-deck/commit/c34e0f4c8aba3efa45f2c1c89562cab1f1ce594b))
* add auto-sync on window focus ([fd18d51](https://github.com/develar/branch-deck/commit/fd18d51fa9dfab92ada0c6a4328b32320fe22921)), closes [#45](https://github.com/develar/branch-deck/issues/45)
* amend local changes to a branch ([2ceb6a2](https://github.com/develar/branch-deck/commit/2ceb6a24197f47ab80bde04323ae65c8b57c6ec9))
* amend local changes to a branch ([fd2ad77](https://github.com/develar/branch-deck/commit/fd2ad7759f41f5dba914e29dc5959964db7fd915))
* auto-update ([00ab5ef](https://github.com/develar/branch-deck/commit/00ab5efc56384520a83678c5264ea5682ec95659))
* autosquash matches fixups by stack leaf ([15fefea](https://github.com/develar/branch-deck/commit/15fefeae2d666eaa3c40e825d631643cb9928a58))
* bd agent CLI with read-only status, commits, schema and help agent ([ce833ce](https://github.com/develar/branch-deck/commit/ce833ce06d2924cdba4324cbeeddd76bce6e76a9))
* blocked branches offer no push anywhere, stacked ones name their base ([662b3bd](https://github.com/develar/branch-deck/commit/662b3bd7796e7f9f7025de2ce47a5a1e85f63541))
* branch name suggestions from Claude Code (Haiku) instead of the on-device model ([65e38b9](https://github.com/develar/branch-deck/commit/65e38b98edc5b7aff51ba4f15037c80cf860452d))
* branch parallel processing, sanitize branch name ([8821954](https://github.com/develar/branch-deck/commit/8821954bae9f1aad67c72879af588dce6bd9894e))
* build stacked branches on their parents, dependency-driven ([757a3d4](https://github.com/develar/branch-deck/commit/757a3d47aad5ef1a69d11f77f067c155d19da9ca))
* check the code-owner review before a Patronus Safe Push ([2614033](https://github.com/develar/branch-deck/commit/26140337d2cbde207244e3e541ac0af6975b3763))
* **cli:** a console bd.exe next to the app on Windows ([081a32f](https://github.com/develar/branch-deck/commit/081a32fd1c9ead9b50863b5b18263f2c29a95dfe))
* **cli:** bd check ([364ee14](https://github.com/develar/branch-deck/commit/364ee14d419597541c214466b02e5d7d84c5b792))
* **cli:** bd commits --brief and bd status --brief, commit filters, and bd version ([3321b4c](https://github.com/develar/branch-deck/commit/3321b4c928cca14c3828e4a557f9b45a385bb806))
* **cli:** bd group --sync and descriptions in the plan make grouping one call ([521c78f](https://github.com/develar/branch-deck/commit/521c78fb945130764b88e40a1cd9c046cd3430af))
* **cli:** bd group, rename, restack, unstack and undo ([b4c5b28](https://github.com/develar/branch-deck/commit/b4c5b28d5895b817c33a356bdf3dddc81ee51bff))
* **cli:** bd install and Help → Install Agent CLI… let agents find bd ([8a45377](https://github.com/develar/branch-deck/commit/8a45377ff1813e967ab87bcee764e629f3fd8448))
* **cli:** bd push --remote compares with that remote as with origin ([118ea79](https://github.com/develar/branch-deck/commit/118ea791c393219dde55a52f3185e305fe1698f0))
* **cli:** bd push --with-children pushes the branches stacked on the named ones ([1504631](https://github.com/develar/branch-deck/commit/15046318b041a98f46fc83b964dceeeaab0c0c6a))
* **cli:** bd push leases on the remote tip its sync saw, and --expect-remote ([c3eb23e](https://github.com/develar/branch-deck/commit/c3eb23e9856ef366bc55aacfe5b96547b04b5197))
* **cli:** bd push with a recorded lease per ref ([bc78fa5](https://github.com/develar/branch-deck/commit/bc78fa5d0abfaf5ee3ee1d19d880c04978dce82a))
* **cli:** bd suggest proposes a checked grouping of the commits into branches ([eb7df1e](https://github.com/develar/branch-deck/commit/eb7df1e20fcd2d43015d4c5ff566de582dc0f888))
* **cli:** bd update applies a clean update, bd undo reverts it, and bd fold folds fixups ([9f5dde5](https://github.com/develar/branch-deck/commit/9f5dde5c44149cad56ab00fa444416ef5f95109e))
* **cli:** bd update resolves a conflicting update in a resolve session outside the working tree ([0ec09f5](https://github.com/develar/branch-deck/commit/0ec09f5dcffaf88188e7baa5c9a550189be2110f))
* **cli:** leave lock files and generated files out of dependencies ([c099082](https://github.com/develar/branch-deck/commit/c099082044a18a7c2bbca651994c98816ac8457e))
* **cli:** stacks in status and commits, bd describe and bd sync ([16c038e](https://github.com/develar/branch-deck/commit/16c038ed780cfd0c1630c0561a56e7730a8780df))
* **cli:** status --stats per branch ([36d90e9](https://github.com/develar/branch-deck/commit/36d90e9311792fa7570cd8f1acf9b8e85dd746a6))
* **cli:** status places stacked branches as the stacked sync does ([4da5df7](https://github.com/develar/branch-deck/commit/4da5df7db55027974e75413862b9c5cf4fef855a))
* commit preview opened with Space instead of the inline body ([dd4ec04](https://github.com/develar/branch-deck/commit/dd4ec04df4fd9b571d1577303d47b4f9ff2d38e6))
* commit rows count the changed files and the commit preview lists them with diffs ([7128758](https://github.com/develar/branch-deck/commit/7128758aaa1d8e0bbc05f57a1e2088614706583f))
* **commit-files:** the files of a commit as a directory tree, their diffs from one patch of the commit with expandable context ([f7a0b4b](https://github.com/develar/branch-deck/commit/f7a0b4ba36998333ef9d453f40e5b315078c5b6e))
* **commit-review:** D reviews a commit: the directory tree beside the diffs of all its files, J/K files, N/P changes ([f863b0d](https://github.com/develar/branch-deck/commit/f863b0d9d57b1db1e05178313e0dc4968da848bb))
* detect an archived stacked branch from its stack base ([044c930](https://github.com/develar/branch-deck/commit/044c93053deda23a0a37114db007ad210862a842))
* **diff:** every diff on @pierre/diffs, with word diff, IntelliJ syntax colours and Shiki in a worker pool ([7dbcb94](https://github.com/develar/branch-deck/commit/7dbcb9420976f64b9f815e855de8d273756b5138))
* edit a commit message in the commit preview ([24987bc](https://github.com/develar/branch-deck/commit/24987bc3f071c538826f3e7fa4dfc56bdda3d075))
* **header:** robots indicator and Dock ([e2da8d2](https://github.com/develar/branch-deck/commit/e2da8d259c36c05953f9b824e6c134703a59cce4))
* inline commit message bodies with reading typography ([879f58b](https://github.com/develar/branch-deck/commit/879f58bdd895ea52f0e57be99d2c21ec1fe37f68))
* **install:** one command installs and upgrades the app, no Gatekeeper or SmartScreen step ([a4425f2](https://github.com/develar/branch-deck/commit/a4425f2d717ef1c2486532503e29fcd8ff98a742))
* integration status ([5ce7e7b](https://github.com/develar/branch-deck/commit/5ce7e7b9de4443b5fd2e9dc5aa82d84f40b8d1eb))
* issue groups put the commits of several issue keys into one branch without a rewrite ([4437823](https://github.com/develar/branch-deck/commit/4437823812934455caa3ff2a9a1dddc153319012))
* keep an Activity log of what Branch Deck did, and hide the Landed island once seen ([bce222d](https://github.com/develar/branch-deck/commit/bce222d615d9bf71a17f9a026c76e76c7c20e7a4))
* merge conflict viewer ([3ce1b34](https://github.com/develar/branch-deck/commit/3ce1b34dd537f338f6fb67d143e93dc43025e69e))
* merge conflict viewer (fix sub windows) ([fdc13b3](https://github.com/develar/branch-deck/commit/fdc13b3dc5954d310944dcf59a2b2bb69fc102c2))
* **model:** switch to Qwen3-4B-Instruct-2507 and remove obsolete model caches ([b6b55a7](https://github.com/develar/branch-deck/commit/b6b55a780c61e31c56de71a3e34715b15f7b4a9a))
* move commits and whole branches into one branch with the smallest change, from every gesture ([6421379](https://github.com/develar/branch-deck/commit/642137915a8edbedd587c202d743406f38a67a34))
* move commits between branches, split an issue branch into pushable branches ([45a889e](https://github.com/develar/branch-deck/commit/45a889edaab4309766096fbab8d4e0a90dd3b8e6))
* object cache keyed by git object ids, used by bd commits and status --stats ([e203842](https://github.com/develar/branch-deck/commit/e20384284dc78c0da8aedaa9c1aa191e46bb16d1))
* onboarding from the first window to the first sync ([24bfaa4](https://github.com/develar/branch-deck/commit/24bfaa425f876ebdaf9d69edad67fc1785f1aa2e))
* one commit row anatomy, quieter branch table and conflict viewer, wider body ([11c6a17](https://github.com/develar/branch-deck/commit/11c6a17e2f46db06e2f9ac8ed871d9f396362601))
* one push lease for the app and bd push ([752099c](https://github.com/develar/branch-deck/commit/752099c63746e6f66e21b2c893a3d3613221d7b1))
* **outgoing:** keep branch names readable and explain the attention dot ([f61bd84](https://github.com/develar/branch-deck/commit/f61bd84793780e113eab42ecf3730415bbb6eee1))
* Patronus robot status per branch ([0a8af46](https://github.com/develar/branch-deck/commit/0a8af46f2e7e26a601cca2e837a9fb23ede2009e))
* **patronus:** merge a GitHub pull request through its /patronus comment ([fda451a](https://github.com/develar/branch-deck/commit/fda451a49c0fb182ff18ef7b3a7974c19bee58be))
* pull request bases for stacked branches ([88cd38f](https://github.com/develar/branch-deck/commit/88cd38f692d7cfaee529735ec7ed6372a34f55e6))
* **pull-requests:** name the GitHub repository in an available answer ([eca3494](https://github.com/develar/branch-deck/commit/eca34943c22140673f98906492dec627329f4f8f))
* **pull-requests:** read the GitHub mirror from the committed Space settings ([996b74c](https://github.com/develar/branch-deck/commit/996b74c21ea07e719d3805064fadb61677ef39ce))
* push reports its progress, as the fetch does ([cbdc421](https://github.com/develar/branch-deck/commit/cbdc4211f677eaf9c9892b53a9f48bfbd4c0109b))
* **react:** auto-update, menu sync, auto-sync on focus and theme dialog ([7b28a3d](https://github.com/develar/branch-deck/commit/7b28a3deedd92d918f80246f51abf743a543d16c))
* **react:** branch sync store, branch tables and inline row forms ([9ed746f](https://github.com/develar/branch-deck/commit/9ed746f4bdc0131f6207f7714b878e98e178b2c1))
* **react:** commit list, row selection and inline branch creator ([7ffc7ba](https://github.com/develar/branch-deck/commit/7ffc7ba1597314f10b0c3cdc01d232131f3300c3))
* **react:** conflict viewer and AI branch naming ([1e52bbf](https://github.com/develar/branch-deck/commit/1e52bbf1f1de842cde9da0c1ac389715c11d7342))
* **react:** core infrastructure, settings stores and app shell ([8452005](https://github.com/develar/branch-deck/commit/84520058d4fa1879d203a925b78879d4eb564fc6))
* **react:** repository selection, configuration header and welcome card ([3f9bd6f](https://github.com/develar/branch-deck/commit/3f9bd6fc1ba11308afc68884243761fd53a8b837))
* read stacked branch prefixes in the grouper, opt-in ([37d6b7a](https://github.com/develar/branch-deck/commit/37d6b7a80e8ae4698b9f9800a6f1eda70b2f6075))
* readable commit message popover with reflow and scrolling ([50177f4](https://github.com/develar/branch-deck/commit/50177f40646aa719017dca293b5e30b852fecf00))
* regroup, rename and restack commits in one validated rewrite ([ed155dc](https://github.com/develar/branch-deck/commit/ed155dc2f742cdedaae16db44e5373052d52e9a1))
* remote commands that accept a non-zero exit code ([d5ce26e](https://github.com/develar/branch-deck/commit/d5ce26e23767bbea50f7b2039bedcfbe13e57771))
* rename and restack commands for the UI ([42fed6c](https://github.com/develar/branch-deck/commit/42fed6c2796f4e71fd3e07cd3520fb61a039eb9b))
* report each branch's place in its stack ([d2da147](https://github.com/develar/branch-deck/commit/d2da147e513d807f9e2187761ab7abd588d1a028))
* retarget a pull request whose base is not the branch's parent ([6bc7c62](https://github.com/develar/branch-deck/commit/6bc7c62cd03bce38177dd08dc7dba4906c4ba0da))
* rewrite history without touching the working tree, require Git 2.54 ([c6c6c79](https://github.com/develar/branch-deck/commit/c6c6c79d3c2890e3f414d9f26368453153f580b5))
* **row:** compact actions and the live Safe Push slot ([7142176](https://github.com/develar/branch-deck/commit/71421760ed841a311632f393397e299b7c75e224))
* show GitHub pull request status per branch ([6357cc9](https://github.com/develar/branch-deck/commit/6357cc9ac6e45923b5dea98552748060554ecbcd))
* show outgoing commits in the header ([d402090](https://github.com/develar/branch-deck/commit/d402090a813c713d0b47fbe4641abc6c6d5bc207))
* Space preview on branch rows ([a460908](https://github.com/develar/branch-deck/commit/a460908183c5ece9cba0f89cc2f885f0125f471c))
* squash fixup commits ([ee7d884](https://github.com/develar/branch-deck/commit/ee7d88404c79ad854c914f6e377b2e2d19246b41))
* squash selected commits ([28038e6](https://github.com/develar/branch-deck/commit/28038e6018146fa7ef915d6a8e0bd794c07a0043))
* stack-aware Move to… and commit message hint ([4aa5bd8](https://github.com/develar/branch-deck/commit/4aa5bd8ac832cc57786873094fd0a57682275e6c))
* stack, unstack and rename branches from the branch menu ([feee9b2](https://github.com/develar/branch-deck/commit/feee9b2983eac67a834235409ed345f5142c6f4d))
* stacked branches as a tree in the branch table, blocked ones muted ([52c21e6](https://github.com/develar/branch-deck/commit/52c21e6f808030d32b0a728aa62389769158050d))
* **stack:** Push with Children pushes a parent with the branches stacked on it ([e464cf8](https://github.com/develar/branch-deck/commit/e464cf8c3ddc73c522fcc7d443d05fbe2b22f2ba))
* **stack:** the push button pushes the stack, Safe Push leads root first, pull requests follow the stack ([09dbfd2](https://github.com/develar/branch-deck/commit/09dbfd22bd90f706e957f3e9bcec62fed4a9eeaf))
* start, restart and cancel Patronus robots; ask before a push breaks a Safe Push ([15a10bf](https://github.com/develar/branch-deck/commit/15a10bf8e1b0be87c133227c46e09290362eec3f))
* support fixup! commits ([9b64d85](https://github.com/develar/branch-deck/commit/9b64d85885ff89491aee8d7361ba7232e1963868)), closes [#51](https://github.com/develar/branch-deck/issues/51)
* **sync:** a branch's description title is its summary in the table and the preview ([640d26a](https://github.com/develar/branch-deck/commit/640d26a7af80d97f8f1faaa8bab2ccd23824207c))
* **sync:** sync a repository synced before when the window opens it ([f937e53](https://github.com/develar/branch-deck/commit/f937e532491e3df24eaa4be63af92369c1924fbd))
* **table:** filter the branches by text and state, and walk the rows with the keyboard ([c1e9b7c](https://github.com/develar/branch-deck/commit/c1e9b7c3e7f06450766fd2b02dc0002fb007fc21))
* **table:** the stack graph replaces the staircase ([07f877e](https://github.com/develar/branch-deck/commit/07f877ea3720c7f416279b7c8a315f8ec46ccc2c))
* tell what of your work landed in the baseline, before and after the update ([a5cfa16](https://github.com/develar/branch-deck/commit/a5cfa16b38bb0cdd4c868698553e29bc27fe6305))
* tell when a Safe Push merged, also from the background ([92a6fab](https://github.com/develar/branch-deck/commit/92a6fabc517af003cba5e26e11588c76ccfcb441))
* the archived branch names the commit that merged it ([63b1179](https://github.com/develar/branch-deck/commit/63b1179d3eeb89dc6adc959725773a5fea351fed))
* the copied prompt for a blocked update sends the agent to bd ([1c55df1](https://github.com/develar/branch-deck/commit/1c55df17d940338978411714c9a4c67672b72df3))
* the Force Push description lists the remote commits it drops ([daa13ae](https://github.com/develar/branch-deck/commit/daa13ae8dcb9f983c9c62c231fb055707c1ef044))
* the remote status lists the commits a push drops ([bb196d7](https://github.com/develar/branch-deck/commit/bb196d77bdc0dfc93695d4fec29fe68f51ce03c6))
* the update conflict dialog shows who changed each conflicting file ([f1a169e](https://github.com/develar/branch-deck/commit/f1a169ef3204aaa21c48cdb3c32aa4793a879414))
* trial sync of a regroup plan, with merges memoized by their trees ([32d148d](https://github.com/develar/branch-deck/commit/32d148d01d0c9608a38b3689bd5a6cd230c002d6))
* **ui:** give toasts one vocabulary and open the object they are about ([2fdf172](https://github.com/develar/branch-deck/commit/2fdf172210669c4fc2e1f2252a1f436121c120f6))
* **ui:** inline forms with a visible title, progress, Enter to confirm and the focus back; form commands end with "…" ([d92471e](https://github.com/develar/branch-deck/commit/d92471e66d9843cdccfbc4d4475de99c9156510d))
* **ui:** push button keeps its colour, describes itself when disabled, asks before dropping remote commits ([4302584](https://github.com/develar/branch-deck/commit/4302584faa0225e3f96dc9b03f4a429987b210c4))
* **ui:** Safe Push and "⋯" in the row, Create Merge Request and Create Pull Request ([5ab3ae8](https://github.com/develar/branch-deck/commit/5ab3ae84e9068ab938cb5c6bcead007f8bbab2c7))
* **ui:** shared Callout, InlineCode, HelpPopover and dialog frame widths ([7ed5c4a](https://github.com/develar/branch-deck/commit/7ed5c4ac735802ef6dd01ddcc225f3db04afde08))
* **ui:** the toolbar is the title bar of the main window ([6312d90](https://github.com/develar/branch-deck/commit/6312d90c9a24122726263bbdbae8dba8cf9b7dbd))
* **ui:** Zoom In, Zoom Out and Actual Size in the View menu ([4755b31](https://github.com/develar/branch-deck/commit/4755b315dd1b78c6db12e6687f6277dee766a4e7))
* unassigned commits ([52a9c7d](https://github.com/develar/branch-deck/commit/52a9c7da384cc30a5befa7820581024eb362daa0))
* unassigned commits - AI branch name generation ([a6324ff](https://github.com/develar/branch-deck/commit/a6324ff9db665e285781b0a83b196de618ab5c06))
* update project onto the upstream without touching unrelated local changes ([ff366ae](https://github.com/develar/branch-deck/commit/ff366ae50af6385c12664dbc118dab40868c07d4))
* Update Project shows the fetch progress, the way IDEA does ([3a0431f](https://github.com/develar/branch-deck/commit/3a0431fc4173c4a24e77d6c256ea9e17777ea4e0))
* **update:** show when an upstream commit was authored and when it landed ([6cda46d](https://github.com/develar/branch-deck/commit/6cda46df214e1d54451ce4af30a437bc3a609719))


### Bug Fixes

* "1 of your commits" in the remote status description ([09d3692](https://github.com/develar/branch-deck/commit/09d36928f6bdc034c26e519e519d3ea15380c91d))
* a plan that keeps an issue commit in its own issue branch rewrites nothing ([91d4d07](https://github.com/develar/branch-deck/commit/91d4d07cdae134a25df4fa8f59f25ae65e802a63))
* a Safe Push started from the form cancels the running one instead of restarting it ([597d7b8](https://github.com/develar/branch-deck/commit/597d7b8d42653c9bc022c354971bdc62a4ff064e))
* a Safe Push that folded fixups into their target no longer makes Update Project conflict ([5e28ac9](https://github.com/develar/branch-deck/commit/5e28ac901caf6b6690d7faad75a5e31fb65f266d))
* a write of the issue groups keeps the keys of other branches, and an undo token is read strictly ([d169ad6](https://github.com/develar/branch-deck/commit/d169ad6f7c3d29900e21f79a20661775bae4eaa3))
* **a11y:** buttons for hover triggers, named repeated labels, one focus ring, data-status ([3ba4895](https://github.com/develar/branch-deck/commit/3ba48950cfdba62ae247dc7a8fe81dc2d718083d))
* AI branch name suggestions name one branch, without a slash ([d5147d2](https://github.com/develar/branch-deck/commit/d5147d2be091b7f503eb12bec1cf975e2ee88813))
* **ai:** plain texts, one chosen-chip style and spinner placeholders in the AI controls ([26465e7](https://github.com/develar/branch-deck/commit/26465e7c8ae592b266dcd9c72061ab9a47b0a60e))
* **amend:** restore the working tree after an aborted autosquash rebase ([18a66b4](https://github.com/develar/branch-deck/commit/18a66b424816054d0585fcb1afc337add3086b97))
* archive and unapply names avoid ref directory/file conflicts ([d41724a](https://github.com/develar/branch-deck/commit/d41724a3a08be16239c9f6daed87cd7c2fa1805b))
* **build:** export_bindings only in debug and test builds, a release build denies the dead code ([8624a6d](https://github.com/develar/branch-deck/commit/8624a6d92511434dbe1b4427c04302308b949909))
* case-insensitive git config ([31e39d4](https://github.com/develar/branch-deck/commit/31e39d430af171be3c02f63502f11093ebaf12c3))
* **claude:** the login shell gets 5 s to print its PATH ([326aaa0](https://github.com/develar/branch-deck/commit/326aaa09116653114379f2f77d93fb56a0eaeee4))
* **cli:** a failure after a bd group rewrite is the error of its output, and descriptions keep what they replace ([56970c3](https://github.com/develar/branch-deck/commit/56970c34ffd2e268f75d14c2125c5e384f8b9d50))
* **cli:** a resolve session leaves out commits the upstream has by patch id, resolves rename/delete, and names the commit of a refusal ([50d25d1](https://github.com/develar/branch-deck/commit/50d25d1e11c086219edd7fd187f72c25575e6b78))
* **cli:** bd suggest hashes its dump with a random SipHash key and repairs conflicts inside issue groups ([8bcb05f](https://github.com/develar/branch-deck/commit/8bcb05f0b5da24d7c529bbaa7bf6ea9ec04922f7))
* **cli:** bd suggest stacks a branch on the branches it needs, so its plan passes its own check ([93c14ce](https://github.com/develar/branch-deck/commit/93c14ce9490faf3a20ec2928328836a257e6e157))
* **cli:** resolve rounds read only bd's own markers, never drop a commit silently, and never strand a moved session ([0d16591](https://github.com/develar/branch-deck/commit/0d165914739816f8c4838ae50aab6fbed0d5a283))
* **cli:** the brief commits view keeps a stack prefix, and the schema requires no field an output leaves out ([18c5cc4](https://github.com/develar/branch-deck/commit/18c5cc41d40d0ea9aec3daab3cc32cf511e70a53))
* **cli:** the next update finishes an update killed before its files followed, and bd reads and writes text that Windows PowerShell 5.1 handles ([a462e77](https://github.com/develar/branch-deck/commit/a462e7748d8352d0d7638e1c23e4ae9378026814))
* **cli:** the update moves HEAD only under the HEAD lock, the undo is sealed, and a blocked prompt never stashes ([45b36a7](https://github.com/develar/branch-deck/commit/45b36a7789b0aebb1a10144bdede0573b0735e06))
* compare a robot and a pull request with the remote branch, not with the local hash ([9af2329](https://github.com/develar/branch-deck/commit/9af232953ba02156f867b6d5326836b932538f85))
* **conflict:** nested panels, one conflict title and insight, and no empty Diff View ([f86a516](https://github.com/develar/branch-deck/commit/f86a51636ea2076824e730269ef874e0acd07e62))
* **conflict:** pad the commit card of a sub-window inside its body ([197443a](https://github.com/develar/branch-deck/commit/197443ae6f62fb4803c4e6b0ab19f6890a6d0c42))
* **conflicts:** a root commit diffs against the empty tree of the repository's hash ([ad29eb5](https://github.com/develar/branch-deck/commit/ad29eb58d2317ef6b1fe41ee6d5ddaa51fc6c418))
* dedupe tokenizers and apply toast theme override ([135807c](https://github.com/develar/branch-deck/commit/135807c172626b0ed46072fae6df82a18305b4b4))
* **detection:** a NotIntegrated note always lists its orphaned commits, an archived stack parent is checked again before the placement, and a fast-forwarded branch names its tip ([56c6b98](https://github.com/develar/branch-deck/commit/56c6b9854585e0d66a5c7886c4b504dc9975bab1))
* disable add issue reference action if all commits have issue number ([d6c4748](https://github.com/develar/branch-deck/commit/d6c47489c704795f0c595f8f8a3a8f7508416edc))
* don't claim an update state before the first fetch, nor offer "fetch and update" while one runs ([4b6b8de](https://github.com/develar/branch-deck/commit/4b6b8ded15b67ebd7eafe2b41332f714c197919c))
* **e2e:** a commit list is aria-busy while its file counts load, and HTML snapshots wait for it ([6f27b06](https://github.com/develar/branch-deck/commit/6f27b062c6566b26c805aa921c2463b3d599802f))
* **e2e:** a green run logs nothing: the cleanup waits for running commands, and a failed command is its answer ([029052f](https://github.com/develar/branch-deck/commit/029052fb40013af9b0b391f1e47bd6df2fdead56))
* **e2e:** a never-fetched baseline says it was not fetched yet ([b2389e8](https://github.com/develar/branch-deck/commit/b2389e8e99b2723ac3812882cdf760e01f0cc6ae))
* **e2e:** a quiet mock server, its own port per checkout, and no race with the 200 ms copied state ([4fde72e](https://github.com/develar/branch-deck/commit/4fde72ef23e0011d4a067798b20579b33b50775e))
* **e2e:** an HTML snapshot waits for closing popups, not for collapsed accordions ([d8467a9](https://github.com/develar/branch-deck/commit/d8467a912eb5f3dcf76870bc23612936b84a7b14))
* **e2e:** close the push description after a push from the row ([87e6321](https://github.com/develar/branch-deck/commit/87e6321884960cdfafc122ca44875de53bd64d60))
* **e2e:** confirm the force push that drops a remote commit in the Activity test ([e16616c](https://github.com/develar/branch-deck/commit/e16616cd0a328bca44ecc5d911aba6517bfb01f3))
* **e2e:** hover the common ancestor hash once the unassigned commits are above the table ([634a44d](https://github.com/develar/branch-deck/commit/634a44da3690f66e120bbbfc7ca38dc1af681239))
* **e2e:** keep the times of the update templates before the page clock ([56e875b](https://github.com/develar/branch-deck/commit/56e875bdff0ec2e6c17561d35c98bb63a39060c3))
* **e2e:** move the pointer off the push button after a push from the row ([abe9ac5](https://github.com/develar/branch-deck/commit/abe9ac5290b3ce09faf8e190e1665ced63e077cd))
* **e2e:** press the squash shortcut once the message editor has the focus ([b329c45](https://github.com/develar/branch-deck/commit/b329c4544eea826a166171a1de6201d80fc971dc))
* **e2e:** read the open fixup tooltip, not the closing one of the expand button ([03f74e3](https://github.com/develar/branch-deck/commit/03f74e3af64c8e607323ed2120f9094e4215e0d2))
* **e2e:** read the title of the commit preview as its level-2 heading ([4512738](https://github.com/develar/branch-deck/commit/4512738ebba96a3f6eb3b4551b50b83c247421bd))
* **e2e:** the merged-by line of an archived branch has no time ([f4e47ee](https://github.com/develar/branch-deck/commit/f4e47eef6196a845d69bd60be98cb74e7691c4c9))
* **e2e:** the Restart of the robot details is named "Restart Safe Push" ([8038044](https://github.com/develar/branch-deck/commit/803804415c22d677652da03fdfb8cd5507dd997b))
* **e2e:** the simple template's test-branch has one commit ([d6dd95f](https://github.com/develar/branch-deck/commit/d6dd95f00220baf35fb28e09d09b4e870aac77d8))
* **e2e:** wait for the merged status word before expanding an archived branch ([769f793](https://github.com/develar/branch-deck/commit/769f7937f1370c1aeeb8d3fd905ef122b0e89ae1))
* **e2e:** wait for the robots and for the push guard's focus in the Patronus actions ([a6b1fd5](https://github.com/develar/branch-deck/commit/a6b1fd53183152b6b20dd6cb670a263bc8a2efac))
* **git:** a dropped interactive git exits before it is killed, so it leaves no ref locks ([02a78b5](https://github.com/develar/branch-deck/commit/02a78b5ef36167327a519e3b8209bab1aa63f531))
* **git:** an update refuses a HEAD switched to another branch since the check ([59a34b4](https://github.com/develar/branch-deck/commit/59a34b44984f8a5fb1e87118c2de4d4bd56b1505))
* **git:** mapping notes are read from their own notes ref only ([ef230b8](https://github.com/develar/branch-deck/commit/ef230b805112b2c58ffdd52cbb8eb41ccdfb3339))
* **git:** resolve rounds read the markers of a renamed file and report a lost one-word change ([c4a3f65](https://github.com/develar/branch-deck/commit/c4a3f65191722b5c3d8192de2040df83a8836469))
* give each landed number its verb, in one grammar on every surface ([c7d7a92](https://github.com/develar/branch-deck/commit/c7d7a92d10fba453bb7a6827e877619adac095dd))
* give the commit title the free width of the branch table ([5c55331](https://github.com/develar/branch-deck/commit/5c55331e426deb82b8cbcd325d1a0a67f42bfd7d)), closes [#72](https://github.com/develar/branch-deck/issues/72)
* **header:** keep the header on one line from 960 px and still during a sync ([5f18c89](https://github.com/develar/branch-deck/commit/5f18c89278854a8d4ae4100389fb6b910df3831c))
* history rewrites move the checked out branch only if it did not move ([698ceb5](https://github.com/develar/branch-deck/commit/698ceb599c3e18dd851cca4282392c267dca88a3))
* inline action progress ([6f89681](https://github.com/develar/branch-deck/commit/6f89681c1c00bc90b4ac014686c65a98bd493c49))
* keep archived branches newest first ([9b9bc33](https://github.com/develar/branch-deck/commit/9b9bc33fd86b48d1afeaf286950e0195da307814))
* keep the attention for a failed Safe Push after a sync rebuilt the branch ([4b552ee](https://github.com/develar/branch-deck/commit/4b552ee2223d1526b38e5b56ec50a80d54d61828))
* keep the push state of a branch across a sync ([7fafdfb](https://github.com/develar/branch-deck/commit/7fafdfbf9a971c1f2d080782d0b8c87204529eeb)), closes [#71](https://github.com/develar/branch-deck/issues/71)
* keep the reword error the UI shows for a commit that left the branch ([dcd299b](https://github.com/develar/branch-deck/commit/dcd299b52a543f71dacd42eaeb7b88f9a6617721))
* make AI feature more visible ([ec22728](https://github.com/develar/branch-deck/commit/ec22728dff6bfa28ecf9bc17d58ded8c46278011))
* **model:** keep the partial download when the user pauses ([61a38f5](https://github.com/develar/branch-deck/commit/61a38f5d18895976fce674e24b038957a9dfbb01))
* move auto-update logic from js to rust to improve security ([b937316](https://github.com/develar/branch-deck/commit/b937316ee19729f90bbe8209de63d6bba40f73fe))
* one colour rule for push states ([4e3455c](https://github.com/develar/branch-deck/commit/4e3455c801d8deb8cb319e17a8722348d30d049b))
* outgoing counts the work the remote lacks, not commit hashes ([54d9edd](https://github.com/develar/branch-deck/commit/54d9edd2e812e709aca14f8f383420f9ad08afc7))
* **outgoing:** the review chips of the overview never overlap the state word ([37ead8a](https://github.com/develar/branch-deck/commit/37ead8a0a25b5c49abf4ebf54c53eba352a54947))
* **patronus:** a robot id from the page is one escaped path segment, a comment id a number ([06ee747](https://github.com/develar/branch-deck/commit/06ee747e7683da86af52019bd8c2aa50959fbb0a))
* **patronus:** a start right after a push is not asked again ([3930b8b](https://github.com/develar/branch-deck/commit/3930b8b12e83f8b3066e1c39dd0b9f4789ef8c87))
* **patronus:** say what a dry run leaves out and which commit the start form pushes first ([8658933](https://github.com/develar/branch-deck/commit/8658933626e48b56f460ca31c28da053b4053798))
* **patronus:** the cached answers are bounded moka caches ([61e0116](https://github.com/develar/branch-deck/commit/61e0116ae83b0201aa6d87ec3adf77e286514972))
* **patronus:** the review button names Space, and the block says why ([d9343dc](https://github.com/develar/branch-deck/commit/d9343dc454c9f45b6915a961d65c40b88587147f))
* push replaces the remote branch only as the row showed it ([992485e](https://github.com/develar/branch-deck/commit/992485ecd1798cacc5f461404372821e63b2f990))
* **push:** a Force Push of an amended or restacked branch names what it replaces once ([26f9d93](https://github.com/develar/branch-deck/commit/26f9d936271bac6aa121a5d11cc26680e51ae23f))
* **push:** a stack push names what each force push replaces or drops ([886081a](https://github.com/develar/branch-deck/commit/886081a3b79badb27e7b026008a18aa8f5bef5f1))
* **push:** count a push once and say what it does ([e06fa79](https://github.com/develar/branch-deck/commit/e06fa79b3a82ee517a07085111483f63057c76a0))
* **push:** keep the user's credential helpers, never prompt ([2b689a8](https://github.com/develar/branch-deck/commit/2b689a821841fb753b6c44bed280fb1d4402ab1a))
* **push:** one toast per action, and Create Pull Request after every push ([ed704de](https://github.com/develar/branch-deck/commit/ed704de18dc9c2843a02f6e7529d18dbf8e26e70))
* relative times age while they are shown ([0be537d](https://github.com/develar/branch-deck/commit/0be537db1227c92b765818eae54da370994c4ba9))
* relaunch after auto-update ([da5ec34](https://github.com/develar/branch-deck/commit/da5ec34bcde63b7a8eb774ad2dfd9d73e6a139da))
* remote status - use path-id based strategy ([8b3292a](https://github.com/develar/branch-deck/commit/8b3292acd0de85d4fac7bd67329ea76d1fc9e04c))
* **remote-status:** an amended or restacked commit is replaced, not dropped, and no longer warns ([250a133](https://github.com/develar/branch-deck/commit/250a1335959a6235f88c9b0925ea01a8dbadbd53))
* **resolve:** a tree path that NTFS or HFS+ reads as .git is invalid ([a0b5760](https://github.com/develar/branch-deck/commit/a0b57605f0501bcd277a5181ca019e6a8e93642b))
* reuse a virtual commit only on its parent and write deterministic copies ([89960d7](https://github.com/develar/branch-deck/commit/89960d7f79133bd7ba807333d29626f99f357d17))
* show the copy buttons of the baseline and merged-by commits on hover ([c06c84e](https://github.com/develar/branch-deck/commit/c06c84ebf0a63c709a65583b6ee2f5a42aabfaa5))
* show the issue links of commit subjects in compact lists ([8f0a0be](https://github.com/develar/branch-deck/commit/8f0a0bef2baabbea3b6d7a1ce84c7d0ab50b453d))
* slow cherry-pick ([252f076](https://github.com/develar/branch-deck/commit/252f07683fd0bd7ed29b520a7324f7de1e8992f9))
* **stack:** a parent without commits never blocks its children, and a NotIntegrated note is checked again when the baseline moves ([dccf7ac](https://github.com/develar/branch-deck/commit/dccf7aceb33dd8398ae90ab187bb34d20557ea2f))
* **stacks:** the first sync after a parent's merge moves its child ([543c2b2](https://github.com/develar/branch-deck/commit/543c2b2d523432a0387816e8ac61977db9b3f3b3))
* **suggest:** an issue key is cut from the name words by position ([b04fce3](https://github.com/develar/branch-deck/commit/b04fce3d73639cb59de8fe6553f8038be02968c7))
* sync, archive and model bugs found in Rust review ([b17a407](https://github.com/develar/branch-deck/commit/b17a407cb6687d5b42d4fee0fb6016114f3f8211))
* **sync:** a stacked child's remote status excludes its parent by the head it was built on, not by the parent's ref ([8082501](https://github.com/develar/branch-deck/commit/8082501779f06e26b265d187546a93db29c25caa))
* test server serves only the dist of its own workspace ([1ea6c1f](https://github.com/develar/branch-deck/commit/1ea6c1f51a5c6cd8cb67cf492aa5da7282db729b))
* **test:** fixture git ignores an inherited GIT_DIR, so a test run under rebase --exec can't write into the clone ([1f03970](https://github.com/develar/branch-deck/commit/1f0397031af872eeca42c6b6f94678d8c8f32978))
* the conflict prompt names bd once and covers the blocked paths, the pending finish and exit 2 ([fd599cb](https://github.com/develar/branch-deck/commit/fd599cbfb7a7254f40414ade908f5667a102a132))
* the dropped-line report looks where a block was, the prompt commits a fixup by its paths, and the hints fit the field cases ([62b99a2](https://github.com/develar/branch-deck/commit/62b99a2a96824f2e7a12ece941261b68d859b3a7))
* the outgoing overview footer names the update state as incoming, with the fetch time ([df4aeda](https://github.com/develar/branch-deck/commit/df4aedadb2ec56befeb43e245e05273fe51db166))
* the Update button tooltip names the running step, not the last state ([9fcd46b](https://github.com/develar/branch-deck/commit/9fcd46b87146e27b8923ba9f14b9d6bc97f171b7))
* the update step and fetch progress belong to their repository ([10a84f8](https://github.com/develar/branch-deck/commit/10a84f8b28347af494f3bc3a31a77d7bdc95462d))
* truncate commit message text ([a9bcecf](https://github.com/develar/branch-deck/commit/a9bcecf4c9e789e00a9d96e532cd5d5ae6e8c37e))
* **ui:** align the branch row status cell, the chip anatomy and the tree spine ([9cb4f36](https://github.com/develar/branch-deck/commit/9cb4f36e4ea46ab543d481095bea6e4ef3f7f308))
* **ui:** centre the traffic lights in the toolbar ([10d6ee5](https://github.com/develar/branch-deck/commit/10d6ee5e8070e1445bca2a1e4fe987bd26c0e4ad))
* **ui:** commit bodies in the reading size, code at the size of its text ([957f474](https://github.com/develar/branch-deck/commit/957f474ff2e3fa74aa56d6596d15b1d9c0c5c9d3))
* **ui:** commit subjects in regular weight, so a commit list does not outweigh the branch names ([11df5c9](https://github.com/develar/branch-deck/commit/11df5c9566659ef1818cf58fcc04db0032b292de))
* **ui:** one icon per concept and tooltips on icon-only buttons ([543c89c](https://github.com/develar/branch-deck/commit/543c89c49c690ca62655047d733468f517ab6661))
* **ui:** one meaning per colour ([eb18100](https://github.com/develar/branch-deck/commit/eb18100d300ccb5349f9a504e15103035b53de4e))
* **ui:** text in tooltips, rich content in popovers of one width ([1e77fdb](https://github.com/develar/branch-deck/commit/1e77fdb3d2f3b5cf0e40f09a8513f59d96992906))
* **ui:** the Activity button has a tooltip like every icon-only button ([3b70c07](https://github.com/develar/branch-deck/commit/3b70c073b0ba2ad348845a3eca9b997a499d1c67))
* **ui:** the archived commits load error is a text-sm line like the other states ([dd51ebf](https://github.com/develar/branch-deck/commit/dd51ebf502b577dea8552c15ae185f5c26b2088d))
* **ui:** the branch menu names the Space merge request as the review block does ([56e4711](https://github.com/develar/branch-deck/commit/56e4711477d1dc4855a2202aaff15e517d79b13b))
* **ui:** the path error says its message once, and the welcome steps count from 1 ([aa7ef05](https://github.com/develar/branch-deck/commit/aa7ef054f9723a6b04503c687295031f181cca6b))
* **ui:** toast text wraps long paths instead of running under the action ([cd89345](https://github.com/develar/branch-deck/commit/cd89345c966cd1c6cdce1a91dfead08e830c9f91))
* **ui:** type sizes from the scale, tabular live counters, mono hashes ([1229bcb](https://github.com/develar/branch-deck/commit/1229bcbfe97ab9dcd367d053f935c419b48d176e))
* **ui:** Zoom In shows ⌘+ on macOS, as in Safari and Slack ([a38c443](https://github.com/develar/branch-deck/commit/a38c443f6737c5c1f71e1ffdc14091797e354308))
* update remote sync on push ([dd7ad83](https://github.com/develar/branch-deck/commit/dd7ad8352b723744ab6da55435bd7337830a10ef))
* use `()` instead of `[]` as prefix because `[]` is a common convention for subsystems ([8a78518](https://github.com/develar/branch-deck/commit/8a78518cb4a045b882d8459c1b09729c09b6c004))
* use a correct base commit to avoid cherry-picking unrelated changes ([372ebe7](https://github.com/develar/branch-deck/commit/372ebe7bc4a6e4f03d9da0bd18a3d7efa3ede640))
* use author time ([bbe3aaf](https://github.com/develar/branch-deck/commit/bbe3aaf48bf9b2d9bd3ccac900818733413bab14))
* virtual commits keep the original timezones ([bebbd57](https://github.com/develar/branch-deck/commit/bebbd57fa5ec0232df2fb15685db945507a84274))


### Performance Improvements

* bundle common highlight.js grammars instead of all ([0137984](https://github.com/develar/branch-deck/commit/01379842b38c20096d20faa512363be7d3fb571e))
* carry mapping notes across rewords and bound the reword walk ([7beff05](https://github.com/develar/branch-deck/commit/7beff0500388a3ac02379a5f4ab67bb314d0ce1e))
* cheap update check during sync ([12ed3e8](https://github.com/develar/branch-deck/commit/12ed3e87fd482daf5399471d68a49818745d859f))
* e2e in about a minute instead of five ([203b23e](https://github.com/develar/branch-deck/commit/203b23e6cb36130865ff6ee557f168695733433f))
* merge using tree, no need to use commits ([4ba8048](https://github.com/develar/branch-deck/commit/4ba8048cca2d1797380f50ece1885b6f14600a4e))
* one ref listing and one notes write per sync ([92e7594](https://github.com/develar/branch-deck/commit/92e7594e712c9eb6d6933df9438172332a1d3500))

## [0.12.0](https://github.com/develar/branch-deck/compare/v0.11.0...v0.12.0) (2026-10-15)


### Features

* a stacked branch's unpushed commits exclude its parent's ([c34e0f4](https://github.com/develar/branch-deck/commit/c34e0f4c8aba3efa45f2c1c89562cab1f1ce594b))
* autosquash matches fixups by stack leaf ([15fefea](https://github.com/develar/branch-deck/commit/15fefeae2d666eaa3c40e825d631643cb9928a58))
* bd agent CLI with read-only status, commits, schema and help agent ([ce833ce](https://github.com/develar/branch-deck/commit/ce833ce06d2924cdba4324cbeeddd76bce6e76a9))
* blocked branches offer no push anywhere, stacked ones name their base ([662b3bd](https://github.com/develar/branch-deck/commit/662b3bd7796e7f9f7025de2ce47a5a1e85f63541))
* build stacked branches on their parents, dependency-driven ([757a3d4](https://github.com/develar/branch-deck/commit/757a3d47aad5ef1a69d11f77f067c155d19da9ca))
* check the code-owner review before a Patronus Safe Push ([2614033](https://github.com/develar/branch-deck/commit/26140337d2cbde207244e3e541ac0af6975b3763))
* **cli:** a console bd.exe next to the app on Windows ([081a32f](https://github.com/develar/branch-deck/commit/081a32fd1c9ead9b50863b5b18263f2c29a95dfe))
* **cli:** bd check ([364ee14](https://github.com/develar/branch-deck/commit/364ee14d419597541c214466b02e5d7d84c5b792))
* **cli:** bd commits --brief and bd status --brief, commit filters, and bd version ([3321b4c](https://github.com/develar/branch-deck/commit/3321b4c928cca14c3828e4a557f9b45a385bb806))
* **cli:** bd group --sync and descriptions in the plan make grouping one call ([521c78f](https://github.com/develar/branch-deck/commit/521c78fb945130764b88e40a1cd9c046cd3430af))
* **cli:** bd group, rename, restack, unstack and undo ([b4c5b28](https://github.com/develar/branch-deck/commit/b4c5b28d5895b817c33a356bdf3dddc81ee51bff))
* **cli:** bd install and Help → Install Agent CLI… let agents find bd ([8a45377](https://github.com/develar/branch-deck/commit/8a45377ff1813e967ab87bcee764e629f3fd8448))
* **cli:** bd push --remote compares with that remote as with origin ([118ea79](https://github.com/develar/branch-deck/commit/118ea791c393219dde55a52f3185e305fe1698f0))
* **cli:** bd push leases on the remote tip its sync saw, and --expect-remote ([c3eb23e](https://github.com/develar/branch-deck/commit/c3eb23e9856ef366bc55aacfe5b96547b04b5197))
* **cli:** bd push with a recorded lease per ref ([bc78fa5](https://github.com/develar/branch-deck/commit/bc78fa5d0abfaf5ee3ee1d19d880c04978dce82a))
* **cli:** bd suggest proposes a checked grouping of the commits into branches ([eb7df1e](https://github.com/develar/branch-deck/commit/eb7df1e20fcd2d43015d4c5ff566de582dc0f888))
* **cli:** bd update applies a clean update, bd undo reverts it, and bd fold folds fixups ([9f5dde5](https://github.com/develar/branch-deck/commit/9f5dde5c44149cad56ab00fa444416ef5f95109e))
* **cli:** bd update resolves a conflicting update in a resolve session outside the working tree ([0ec09f5](https://github.com/develar/branch-deck/commit/0ec09f5dcffaf88188e7baa5c9a550189be2110f))
* **cli:** leave lock files and generated files out of dependencies ([c099082](https://github.com/develar/branch-deck/commit/c099082044a18a7c2bbca651994c98816ac8457e))
* **cli:** stacks in status and commits, bd describe and bd sync ([16c038e](https://github.com/develar/branch-deck/commit/16c038ed780cfd0c1630c0561a56e7730a8780df))
* **cli:** status --stats per branch ([36d90e9](https://github.com/develar/branch-deck/commit/36d90e9311792fa7570cd8f1acf9b8e85dd746a6))
* **cli:** status places stacked branches as the stacked sync does ([4da5df7](https://github.com/develar/branch-deck/commit/4da5df7db55027974e75413862b9c5cf4fef855a))
* commit rows count the changed files and the commit preview lists them with diffs ([7128758](https://github.com/develar/branch-deck/commit/7128758aaa1d8e0bbc05f57a1e2088614706583f))
* detect an archived stacked branch from its stack base ([044c930](https://github.com/develar/branch-deck/commit/044c93053deda23a0a37114db007ad210862a842))
* issue groups put the commits of several issue keys into one branch without a rewrite ([4437823](https://github.com/develar/branch-deck/commit/4437823812934455caa3ff2a9a1dddc153319012))
* keep an Activity log of what Branch Deck did, and hide the Landed island once seen ([bce222d](https://github.com/develar/branch-deck/commit/bce222d615d9bf71a17f9a026c76e76c7c20e7a4))
* object cache keyed by git object ids, used by bd commits and status --stats ([e203842](https://github.com/develar/branch-deck/commit/e20384284dc78c0da8aedaa9c1aa191e46bb16d1))
* onboarding from the first window to the first sync ([24bfaa4](https://github.com/develar/branch-deck/commit/24bfaa425f876ebdaf9d69edad67fc1785f1aa2e))
* one push lease for the app and bd push ([752099c](https://github.com/develar/branch-deck/commit/752099c63746e6f66e21b2c893a3d3613221d7b1))
* **outgoing:** keep branch names readable and explain the attention dot ([f61bd84](https://github.com/develar/branch-deck/commit/f61bd84793780e113eab42ecf3730415bbb6eee1))
* Patronus robot status per branch ([0a8af46](https://github.com/develar/branch-deck/commit/0a8af46f2e7e26a601cca2e837a9fb23ede2009e))
* **patronus:** merge a GitHub pull request through its /patronus comment ([fda451a](https://github.com/develar/branch-deck/commit/fda451a49c0fb182ff18ef7b3a7974c19bee58be))
* pull request bases for stacked branches ([88cd38f](https://github.com/develar/branch-deck/commit/88cd38f692d7cfaee529735ec7ed6372a34f55e6))
* **pull-requests:** name the GitHub repository in an available answer ([eca3494](https://github.com/develar/branch-deck/commit/eca34943c22140673f98906492dec627329f4f8f))
* **pull-requests:** read the GitHub mirror from the committed Space settings ([996b74c](https://github.com/develar/branch-deck/commit/996b74c21ea07e719d3805064fadb61677ef39ce))
* push reports its progress, as the fetch does ([cbdc421](https://github.com/develar/branch-deck/commit/cbdc4211f677eaf9c9892b53a9f48bfbd4c0109b))
* read stacked branch prefixes in the grouper, opt-in ([37d6b7a](https://github.com/develar/branch-deck/commit/37d6b7a80e8ae4698b9f9800a6f1eda70b2f6075))
* regroup, rename and restack commits in one validated rewrite ([ed155dc](https://github.com/develar/branch-deck/commit/ed155dc2f742cdedaae16db44e5373052d52e9a1))
* remote commands that accept a non-zero exit code ([d5ce26e](https://github.com/develar/branch-deck/commit/d5ce26e23767bbea50f7b2039bedcfbe13e57771))
* rename and restack commands for the UI ([42fed6c](https://github.com/develar/branch-deck/commit/42fed6c2796f4e71fd3e07cd3520fb61a039eb9b))
* report each branch's place in its stack ([d2da147](https://github.com/develar/branch-deck/commit/d2da147e513d807f9e2187761ab7abd588d1a028))
* retarget a pull request whose base is not the branch's parent ([6bc7c62](https://github.com/develar/branch-deck/commit/6bc7c62cd03bce38177dd08dc7dba4906c4ba0da))
* rewrite history without touching the working tree, require Git 2.54 ([c6c6c79](https://github.com/develar/branch-deck/commit/c6c6c79d3c2890e3f414d9f26368453153f580b5))
* show GitHub pull request status per branch ([6357cc9](https://github.com/develar/branch-deck/commit/6357cc9ac6e45923b5dea98552748060554ecbcd))
* show outgoing commits in the header ([d402090](https://github.com/develar/branch-deck/commit/d402090a813c713d0b47fbe4641abc6c6d5bc207))
* Space preview on branch rows ([a460908](https://github.com/develar/branch-deck/commit/a460908183c5ece9cba0f89cc2f885f0125f471c))
* squash fixup commits ([ee7d884](https://github.com/develar/branch-deck/commit/ee7d88404c79ad854c914f6e377b2e2d19246b41))
* squash selected commits ([28038e6](https://github.com/develar/branch-deck/commit/28038e6018146fa7ef915d6a8e0bd794c07a0043))
* stack-aware Move to… and commit message hint ([4aa5bd8](https://github.com/develar/branch-deck/commit/4aa5bd8ac832cc57786873094fd0a57682275e6c))
* stack, unstack and rename branches from the branch menu ([feee9b2](https://github.com/develar/branch-deck/commit/feee9b2983eac67a834235409ed345f5142c6f4d))
* stacked branches as a tree in the branch table, blocked ones muted ([52c21e6](https://github.com/develar/branch-deck/commit/52c21e6f808030d32b0a728aa62389769158050d))
* start, restart and cancel Patronus robots; ask before a push breaks a Safe Push ([15a10bf](https://github.com/develar/branch-deck/commit/15a10bf8e1b0be87c133227c46e09290362eec3f))
* tell what of your work landed in the baseline, before and after the update ([a5cfa16](https://github.com/develar/branch-deck/commit/a5cfa16b38bb0cdd4c868698553e29bc27fe6305))
* tell when a Safe Push merged, also from the background ([92a6fab](https://github.com/develar/branch-deck/commit/92a6fabc517af003cba5e26e11588c76ccfcb441))
* the archived branch names the commit that merged it ([63b1179](https://github.com/develar/branch-deck/commit/63b1179d3eeb89dc6adc959725773a5fea351fed))
* the copied prompt for a blocked update sends the agent to bd ([1c55df1](https://github.com/develar/branch-deck/commit/1c55df17d940338978411714c9a4c67672b72df3))
* the Force Push description lists the remote commits it drops ([daa13ae](https://github.com/develar/branch-deck/commit/daa13ae8dcb9f983c9c62c231fb055707c1ef044))
* the remote status lists the commits a push drops ([bb196d7](https://github.com/develar/branch-deck/commit/bb196d77bdc0dfc93695d4fec29fe68f51ce03c6))
* the update conflict dialog shows who changed each conflicting file ([f1a169e](https://github.com/develar/branch-deck/commit/f1a169ef3204aaa21c48cdb3c32aa4793a879414))
* trial sync of a regroup plan, with merges memoized by their trees ([32d148d](https://github.com/develar/branch-deck/commit/32d148d01d0c9608a38b3689bd5a6cd230c002d6))
* **ui:** give toasts one vocabulary and open the object they are about ([2fdf172](https://github.com/develar/branch-deck/commit/2fdf172210669c4fc2e1f2252a1f436121c120f6))
* **ui:** inline forms with a visible title, progress, Enter to confirm and the focus back; form commands end with "…" ([d92471e](https://github.com/develar/branch-deck/commit/d92471e66d9843cdccfbc4d4475de99c9156510d))
* **ui:** push button keeps its colour, describes itself when disabled, asks before dropping remote commits ([4302584](https://github.com/develar/branch-deck/commit/4302584faa0225e3f96dc9b03f4a429987b210c4))
* **ui:** Safe Push and "⋯" in the row, Create Merge Request and Create Pull Request ([5ab3ae8](https://github.com/develar/branch-deck/commit/5ab3ae84e9068ab938cb5c6bcead007f8bbab2c7))
* **ui:** shared Callout, InlineCode, HelpPopover and dialog frame widths ([7ed5c4a](https://github.com/develar/branch-deck/commit/7ed5c4ac735802ef6dd01ddcc225f3db04afde08))
* update project onto the upstream without touching unrelated local changes ([ff366ae](https://github.com/develar/branch-deck/commit/ff366ae50af6385c12664dbc118dab40868c07d4))
* Update Project shows the fetch progress, the way IDEA does ([3a0431f](https://github.com/develar/branch-deck/commit/3a0431fc4173c4a24e77d6c256ea9e17777ea4e0))
* **update:** show when an upstream commit was authored and when it landed ([6cda46d](https://github.com/develar/branch-deck/commit/6cda46df214e1d54451ce4af30a437bc3a609719))


### Bug Fixes

* "1 of your commits" in the remote status description ([09d3692](https://github.com/develar/branch-deck/commit/09d36928f6bdc034c26e519e519d3ea15380c91d))
* a plan that keeps an issue commit in its own issue branch rewrites nothing ([91d4d07](https://github.com/develar/branch-deck/commit/91d4d07cdae134a25df4fa8f59f25ae65e802a63))
* a Safe Push started from the form cancels the running one instead of restarting it ([597d7b8](https://github.com/develar/branch-deck/commit/597d7b8d42653c9bc022c354971bdc62a4ff064e))
* a Safe Push that folded fixups into their target no longer makes Update Project conflict ([5e28ac9](https://github.com/develar/branch-deck/commit/5e28ac901caf6b6690d7faad75a5e31fb65f266d))
* a write of the issue groups keeps the keys of other branches, and an undo token is read strictly ([d169ad6](https://github.com/develar/branch-deck/commit/d169ad6f7c3d29900e21f79a20661775bae4eaa3))
* **a11y:** buttons for hover triggers, named repeated labels, one focus ring, data-status ([3ba4895](https://github.com/develar/branch-deck/commit/3ba48950cfdba62ae247dc7a8fe81dc2d718083d))
* AI branch name suggestions name one branch, without a slash ([d5147d2](https://github.com/develar/branch-deck/commit/d5147d2be091b7f503eb12bec1cf975e2ee88813))
* **ai:** plain texts, one chosen-chip style and spinner placeholders in the AI controls ([26465e7](https://github.com/develar/branch-deck/commit/26465e7c8ae592b266dcd9c72061ab9a47b0a60e))
* archive and unapply names avoid ref directory/file conflicts ([d41724a](https://github.com/develar/branch-deck/commit/d41724a3a08be16239c9f6daed87cd7c2fa1805b))
* **cli:** a failure after a bd group rewrite is the error of its output, and descriptions keep what they replace ([56970c3](https://github.com/develar/branch-deck/commit/56970c34ffd2e268f75d14c2125c5e384f8b9d50))
* **cli:** bd suggest hashes its dump with a random SipHash key and repairs conflicts inside issue groups ([8bcb05f](https://github.com/develar/branch-deck/commit/8bcb05f0b5da24d7c529bbaa7bf6ea9ec04922f7))
* **cli:** the brief commits view keeps a stack prefix, and the schema requires no field an output leaves out ([18c5cc4](https://github.com/develar/branch-deck/commit/18c5cc41d40d0ea9aec3daab3cc32cf511e70a53))
* **cli:** the update moves HEAD only under the HEAD lock, the undo is sealed, and a blocked prompt never stashes ([45b36a7](https://github.com/develar/branch-deck/commit/45b36a7789b0aebb1a10144bdede0573b0735e06))
* compare a robot and a pull request with the remote branch, not with the local hash ([9af2329](https://github.com/develar/branch-deck/commit/9af232953ba02156f867b6d5326836b932538f85))
* **conflict:** nested panels, one conflict title and insight, and no empty Diff View ([f86a516](https://github.com/develar/branch-deck/commit/f86a51636ea2076824e730269ef874e0acd07e62))
* **conflict:** pad the commit card of a sub-window inside its body ([197443a](https://github.com/develar/branch-deck/commit/197443ae6f62fb4803c4e6b0ab19f6890a6d0c42))
* don't claim an update state before the first fetch, nor offer "fetch and update" while one runs ([4b6b8de](https://github.com/develar/branch-deck/commit/4b6b8ded15b67ebd7eafe2b41332f714c197919c))
* **e2e:** a commit list is aria-busy while its file counts load, and HTML snapshots wait for it ([6f27b06](https://github.com/develar/branch-deck/commit/6f27b062c6566b26c805aa921c2463b3d599802f))
* **e2e:** a never-fetched baseline says it was not fetched yet ([b2389e8](https://github.com/develar/branch-deck/commit/b2389e8e99b2723ac3812882cdf760e01f0cc6ae))
* **e2e:** an HTML snapshot waits for closing popups, not for collapsed accordions ([d8467a9](https://github.com/develar/branch-deck/commit/d8467a912eb5f3dcf76870bc23612936b84a7b14))
* **e2e:** close the push description after a push from the row ([87e6321](https://github.com/develar/branch-deck/commit/87e6321884960cdfafc122ca44875de53bd64d60))
* **e2e:** confirm the force push that drops a remote commit in the Activity test ([e16616c](https://github.com/develar/branch-deck/commit/e16616cd0a328bca44ecc5d911aba6517bfb01f3))
* **e2e:** hover the common ancestor hash once the unassigned commits are above the table ([634a44d](https://github.com/develar/branch-deck/commit/634a44da3690f66e120bbbfc7ca38dc1af681239))
* **e2e:** keep the times of the update templates before the page clock ([56e875b](https://github.com/develar/branch-deck/commit/56e875bdff0ec2e6c17561d35c98bb63a39060c3))
* **e2e:** move the pointer off the push button after a push from the row ([abe9ac5](https://github.com/develar/branch-deck/commit/abe9ac5290b3ce09faf8e190e1665ced63e077cd))
* **e2e:** press the squash shortcut once the message editor has the focus ([b329c45](https://github.com/develar/branch-deck/commit/b329c4544eea826a166171a1de6201d80fc971dc))
* **e2e:** read the open fixup tooltip, not the closing one of the expand button ([03f74e3](https://github.com/develar/branch-deck/commit/03f74e3af64c8e607323ed2120f9094e4215e0d2))
* **e2e:** read the title of the commit preview as its level-2 heading ([4512738](https://github.com/develar/branch-deck/commit/4512738ebba96a3f6eb3b4551b50b83c247421bd))
* **e2e:** the merged-by line of an archived branch has no time ([f4e47ee](https://github.com/develar/branch-deck/commit/f4e47eef6196a845d69bd60be98cb74e7691c4c9))
* **e2e:** the Restart of the robot details is named "Restart Safe Push" ([8038044](https://github.com/develar/branch-deck/commit/803804415c22d677652da03fdfb8cd5507dd997b))
* **e2e:** the simple template's test-branch has one commit ([d6dd95f](https://github.com/develar/branch-deck/commit/d6dd95f00220baf35fb28e09d09b4e870aac77d8))
* **e2e:** wait for the merged status word before expanding an archived branch ([769f793](https://github.com/develar/branch-deck/commit/769f7937f1370c1aeeb8d3fd905ef122b0e89ae1))
* **e2e:** wait for the robots and for the push guard's focus in the Patronus actions ([a6b1fd5](https://github.com/develar/branch-deck/commit/a6b1fd53183152b6b20dd6cb670a263bc8a2efac))
* **git:** a dropped interactive git exits before it is killed, so it leaves no ref locks ([02a78b5](https://github.com/develar/branch-deck/commit/02a78b5ef36167327a519e3b8209bab1aa63f531))
* **git:** an update refuses a HEAD switched to another branch since the check ([59a34b4](https://github.com/develar/branch-deck/commit/59a34b44984f8a5fb1e87118c2de4d4bd56b1505))
* **git:** mapping notes are read from their own notes ref only ([ef230b8](https://github.com/develar/branch-deck/commit/ef230b805112b2c58ffdd52cbb8eb41ccdfb3339))
* give each landed number its verb, in one grammar on every surface ([c7d7a92](https://github.com/develar/branch-deck/commit/c7d7a92d10fba453bb7a6827e877619adac095dd))
* **header:** keep the header on one line from 960 px and still during a sync ([5f18c89](https://github.com/develar/branch-deck/commit/5f18c89278854a8d4ae4100389fb6b910df3831c))
* keep the attention for a failed Safe Push after a sync rebuilt the branch ([4b552ee](https://github.com/develar/branch-deck/commit/4b552ee2223d1526b38e5b56ec50a80d54d61828))
* keep the reword error the UI shows for a commit that left the branch ([dcd299b](https://github.com/develar/branch-deck/commit/dcd299b52a543f71dacd42eaeb7b88f9a6617721))
* one colour rule for push states ([4e3455c](https://github.com/develar/branch-deck/commit/4e3455c801d8deb8cb319e17a8722348d30d049b))
* outgoing counts the work the remote lacks, not commit hashes ([54d9edd](https://github.com/develar/branch-deck/commit/54d9edd2e812e709aca14f8f383420f9ad08afc7))
* **outgoing:** the review chips of the overview never overlap the state word ([37ead8a](https://github.com/develar/branch-deck/commit/37ead8a0a25b5c49abf4ebf54c53eba352a54947))
* **patronus:** a start right after a push is not asked again ([3930b8b](https://github.com/develar/branch-deck/commit/3930b8b12e83f8b3066e1c39dd0b9f4789ef8c87))
* **patronus:** say what a dry run leaves out and which commit the start form pushes first ([8658933](https://github.com/develar/branch-deck/commit/8658933626e48b56f460ca31c28da053b4053798))
* **patronus:** the review button names Space, and the block says why ([d9343dc](https://github.com/develar/branch-deck/commit/d9343dc454c9f45b6915a961d65c40b88587147f))
* push replaces the remote branch only as the row showed it ([992485e](https://github.com/develar/branch-deck/commit/992485ecd1798cacc5f461404372821e63b2f990))
* **push:** count a push once and say what it does ([e06fa79](https://github.com/develar/branch-deck/commit/e06fa79b3a82ee517a07085111483f63057c76a0))
* **push:** keep the user's credential helpers, never prompt ([2b689a8](https://github.com/develar/branch-deck/commit/2b689a821841fb753b6c44bed280fb1d4402ab1a))
* relative times age while they are shown ([0be537d](https://github.com/develar/branch-deck/commit/0be537db1227c92b765818eae54da370994c4ba9))
* reuse a virtual commit only on its parent and write deterministic copies ([89960d7](https://github.com/develar/branch-deck/commit/89960d7f79133bd7ba807333d29626f99f357d17))
* show the copy buttons of the baseline and merged-by commits on hover ([c06c84e](https://github.com/develar/branch-deck/commit/c06c84ebf0a63c709a65583b6ee2f5a42aabfaa5))
* show the issue links of commit subjects in compact lists ([8f0a0be](https://github.com/develar/branch-deck/commit/8f0a0bef2baabbea3b6d7a1ce84c7d0ab50b453d))
* **stacks:** the first sync after a parent's merge moves its child ([543c2b2](https://github.com/develar/branch-deck/commit/543c2b2d523432a0387816e8ac61977db9b3f3b3))
* test server serves only the dist of its own workspace ([1ea6c1f](https://github.com/develar/branch-deck/commit/1ea6c1f51a5c6cd8cb67cf492aa5da7282db729b))
* the outgoing overview footer names the update state as incoming, with the fetch time ([df4aeda](https://github.com/develar/branch-deck/commit/df4aedadb2ec56befeb43e245e05273fe51db166))
* the Update button tooltip names the running step, not the last state ([9fcd46b](https://github.com/develar/branch-deck/commit/9fcd46b87146e27b8923ba9f14b9d6bc97f171b7))
* the update step and fetch progress belong to their repository ([10a84f8](https://github.com/develar/branch-deck/commit/10a84f8b28347af494f3bc3a31a77d7bdc95462d))
* **ui:** align the branch row status cell, the chip anatomy and the tree spine ([9cb4f36](https://github.com/develar/branch-deck/commit/9cb4f36e4ea46ab543d481095bea6e4ef3f7f308))
* **ui:** one icon per concept and tooltips on icon-only buttons ([543c89c](https://github.com/develar/branch-deck/commit/543c89c49c690ca62655047d733468f517ab6661))
* **ui:** one meaning per colour ([eb18100](https://github.com/develar/branch-deck/commit/eb18100d300ccb5349f9a504e15103035b53de4e))
* **ui:** text in tooltips, rich content in popovers of one width ([1e77fdb](https://github.com/develar/branch-deck/commit/1e77fdb3d2f3b5cf0e40f09a8513f59d96992906))
* **ui:** the Activity button has a tooltip like every icon-only button ([3b70c07](https://github.com/develar/branch-deck/commit/3b70c073b0ba2ad348845a3eca9b997a499d1c67))
* **ui:** the archived commits load error is a text-sm line like the other states ([dd51ebf](https://github.com/develar/branch-deck/commit/dd51ebf502b577dea8552c15ae185f5c26b2088d))
* **ui:** the branch menu names the Space merge request as the review block does ([56e4711](https://github.com/develar/branch-deck/commit/56e4711477d1dc4855a2202aaff15e517d79b13b))
* **ui:** the path error says its message once, and the welcome steps count from 1 ([aa7ef05](https://github.com/develar/branch-deck/commit/aa7ef054f9723a6b04503c687295031f181cca6b))
* **ui:** type sizes from the scale, tabular live counters, mono hashes ([1229bcb](https://github.com/develar/branch-deck/commit/1229bcbfe97ab9dcd367d053f935c419b48d176e))
* virtual commits keep the original timezones ([bebbd57](https://github.com/develar/branch-deck/commit/bebbd57fa5ec0232df2fb15685db945507a84274))


### Performance Improvements

* bundle common highlight.js grammars instead of all ([0137984](https://github.com/develar/branch-deck/commit/01379842b38c20096d20faa512363be7d3fb571e))
* carry mapping notes across rewords and bound the reword walk ([7beff05](https://github.com/develar/branch-deck/commit/7beff0500388a3ac02379a5f4ab67bb314d0ce1e))
* cheap update check during sync ([12ed3e8](https://github.com/develar/branch-deck/commit/12ed3e87fd482daf5399471d68a49818745d859f))
* e2e in about a minute instead of five ([203b23e](https://github.com/develar/branch-deck/commit/203b23e6cb36130865ff6ee557f168695733433f))
* one ref listing and one notes write per sync ([92e7594](https://github.com/develar/branch-deck/commit/92e7594e712c9eb6d6933df9438172332a1d3500))

## [0.11.0](https://github.com/develar/branch-deck/compare/v0.10.0...v0.11.0) (2026-10-13)


### Features

* commit preview opened with Space instead of the inline body ([dd4ec04](https://github.com/develar/branch-deck/commit/dd4ec04df4fd9b571d1577303d47b4f9ff2d38e6))
* edit a commit message in the commit preview ([24987bc](https://github.com/develar/branch-deck/commit/24987bc3f071c538826f3e7fa4dfc56bdda3d075))
* inline commit message bodies with reading typography ([879f58b](https://github.com/develar/branch-deck/commit/879f58bdd895ea52f0e57be99d2c21ec1fe37f68))
* **model:** switch to Qwen3-4B-Instruct-2507 and remove obsolete model caches ([b6b55a7](https://github.com/develar/branch-deck/commit/b6b55a780c61e31c56de71a3e34715b15f7b4a9a))
* move commits between branches, split an issue branch into pushable branches ([45a889e](https://github.com/develar/branch-deck/commit/45a889edaab4309766096fbab8d4e0a90dd3b8e6))
* one commit row anatomy, quieter branch table and conflict viewer, wider body ([11c6a17](https://github.com/develar/branch-deck/commit/11c6a17e2f46db06e2f9ac8ed871d9f396362601))
* **react:** auto-update, menu sync, auto-sync on focus and theme dialog ([7b28a3d](https://github.com/develar/branch-deck/commit/7b28a3deedd92d918f80246f51abf743a543d16c))
* **react:** branch sync store, branch tables and inline row forms ([9ed746f](https://github.com/develar/branch-deck/commit/9ed746f4bdc0131f6207f7714b878e98e178b2c1))
* **react:** commit list, row selection and inline branch creator ([7ffc7ba](https://github.com/develar/branch-deck/commit/7ffc7ba1597314f10b0c3cdc01d232131f3300c3))
* **react:** conflict viewer and AI branch naming ([1e52bbf](https://github.com/develar/branch-deck/commit/1e52bbf1f1de842cde9da0c1ac389715c11d7342))
* **react:** core infrastructure, settings stores and app shell ([8452005](https://github.com/develar/branch-deck/commit/84520058d4fa1879d203a925b78879d4eb564fc6))
* **react:** repository selection, configuration header and welcome card ([3f9bd6f](https://github.com/develar/branch-deck/commit/3f9bd6fc1ba11308afc68884243761fd53a8b837))
* readable commit message popover with reflow and scrolling ([50177f4](https://github.com/develar/branch-deck/commit/50177f40646aa719017dca293b5e30b852fecf00))


### Bug Fixes

* **amend:** restore the working tree after an aborted autosquash rebase ([18a66b4](https://github.com/develar/branch-deck/commit/18a66b424816054d0585fcb1afc337add3086b97))
* dedupe tokenizers and apply toast theme override ([135807c](https://github.com/develar/branch-deck/commit/135807c172626b0ed46072fae6df82a18305b4b4))
* give the commit title the free width of the branch table ([5c55331](https://github.com/develar/branch-deck/commit/5c55331e426deb82b8cbcd325d1a0a67f42bfd7d)), closes [#72](https://github.com/develar/branch-deck/issues/72)
* history rewrites move the checked out branch only if it did not move ([698ceb5](https://github.com/develar/branch-deck/commit/698ceb599c3e18dd851cca4282392c267dca88a3))
* keep archived branches newest first ([9b9bc33](https://github.com/develar/branch-deck/commit/9b9bc33fd86b48d1afeaf286950e0195da307814))
* keep the push state of a branch across a sync ([7fafdfb](https://github.com/develar/branch-deck/commit/7fafdfbf9a971c1f2d080782d0b8c87204529eeb)), closes [#71](https://github.com/develar/branch-deck/issues/71)
* **model:** keep the partial download when the user pauses ([61a38f5](https://github.com/develar/branch-deck/commit/61a38f5d18895976fce674e24b038957a9dfbb01))
* sync, archive and model bugs found in Rust review ([b17a407](https://github.com/develar/branch-deck/commit/b17a407cb6687d5b42d4fee0fb6016114f3f8211))

## [0.10.0](https://github.com/develar/branch-deck/compare/v0.9.2...v0.10.0) (2025-10-28)


### Features

* add auto-sync on window focus ([fd18d51](https://github.com/develar/branch-deck/commit/fd18d51fa9dfab92ada0c6a4328b32320fe22921)), closes [#45](https://github.com/develar/branch-deck/issues/45)
* amend local changes to a branch ([2ceb6a2](https://github.com/develar/branch-deck/commit/2ceb6a24197f47ab80bde04323ae65c8b57c6ec9))
* support fixup! commits ([9b64d85](https://github.com/develar/branch-deck/commit/9b64d85885ff89491aee8d7361ba7232e1963868)), closes [#51](https://github.com/develar/branch-deck/issues/51)

## [0.9.2](https://github.com/develar/branch-deck/compare/v0.9.1...v0.9.2) (2025-09-11)


### Bug Fixes

* remote status - use path-id based strategy ([8b3292a](https://github.com/develar/branch-deck/commit/8b3292acd0de85d4fac7bd67329ea76d1fc9e04c))

## [0.9.1](https://github.com/develar/branch-deck/compare/v0.9.0...v0.9.1) (2025-09-09)


### Bug Fixes

* inline action progress ([6f89681](https://github.com/develar/branch-deck/commit/6f89681c1c00bc90b4ac014686c65a98bd493c49))

## [0.9.0](https://github.com/develar/branch-deck/compare/v0.8.2...v0.9.0) (2025-09-08)


### Features

* amend local changes to a branch ([fd2ad77](https://github.com/develar/branch-deck/commit/fd2ad7759f41f5dba914e29dc5959964db7fd915))

## [0.8.2](https://github.com/develar/branch-deck/compare/v0.8.1...v0.8.2) (2025-09-04)


### Bug Fixes

* update remote sync on push ([dd7ad83](https://github.com/develar/branch-deck/commit/dd7ad8352b723744ab6da55435bd7337830a10ef))

## [0.8.1](https://github.com/develar/branch-deck/compare/v0.8.0...v0.8.1) (2025-09-01)


### Bug Fixes

* disable add issue reference action if all commits have issue number ([d6c4748](https://github.com/develar/branch-deck/commit/d6c47489c704795f0c595f8f8a3a8f7508416edc))

## [0.8.0](https://github.com/develar/branch-deck/compare/v0.7.1...v0.8.0) (2025-08-25)


### Features

* integration status ([5ce7e7b](https://github.com/develar/branch-deck/commit/5ce7e7b9de4443b5fd2e9dc5aa82d84f40b8d1eb))

## [0.7.1](https://github.com/develar/branch-deck/compare/v0.7.0...v0.7.1) (2025-08-07)


### Bug Fixes

* make AI feature more visible ([ec22728](https://github.com/develar/branch-deck/commit/ec22728dff6bfa28ecf9bc17d58ded8c46278011))

## [0.7.0](https://github.com/develar/branch-deck/compare/v0.6.0...v0.7.0) (2025-08-02)


### Features

* unassigned commits - AI branch name generation ([a6324ff](https://github.com/develar/branch-deck/commit/a6324ff9db665e285781b0a83b196de618ab5c06))

## [0.6.0](https://github.com/develar/branch-deck/compare/v0.5.0...v0.6.0) (2025-07-16)


### Features

* unassigned commits ([52a9c7d](https://github.com/develar/branch-deck/commit/52a9c7da384cc30a5befa7820581024eb362daa0))

## [0.5.0](https://github.com/develar/branch-deck/compare/v0.4.2...v0.5.0) (2025-07-14)


### Features

* merge conflict viewer ([3ce1b34](https://github.com/develar/branch-deck/commit/3ce1b34dd537f338f6fb67d143e93dc43025e69e))
* merge conflict viewer (fix sub windows) ([fdc13b3](https://github.com/develar/branch-deck/commit/fdc13b3dc5954d310944dcf59a2b2bb69fc102c2))

## [0.4.2](https://github.com/develar/branch-deck/compare/v0.4.1...v0.4.2) (2025-07-08)


### Bug Fixes

* case-insensitive git config ([31e39d4](https://github.com/develar/branch-deck/commit/31e39d430af171be3c02f63502f11093ebaf12c3))
* move auto-update logic from js to rust to improve security ([b937316](https://github.com/develar/branch-deck/commit/b937316ee19729f90bbe8209de63d6bba40f73fe))
* use `()` instead of `[]` as prefix because `[]` is a common convention for subsystems ([8a78518](https://github.com/develar/branch-deck/commit/8a78518cb4a045b882d8459c1b09729c09b6c004))

## [0.4.1](https://github.com/develar/branch-deck/compare/v0.4.0...v0.4.1) (2025-07-07)


### Bug Fixes

* relaunch after auto-update ([da5ec34](https://github.com/develar/branch-deck/commit/da5ec34bcde63b7a8eb774ad2dfd9d73e6a139da))


### Performance Improvements

* merge using tree, no need to use commits ([4ba8048](https://github.com/develar/branch-deck/commit/4ba8048cca2d1797380f50ece1885b6f14600a4e))

## [0.4.0](https://github.com/develar/branch-deck/compare/branch-deck-v0.3.0...branch-deck-v0.4.0) (2025-07-06)


### Features

* branch parallel processing, sanitize branch name ([8821954](https://github.com/develar/branch-deck/commit/8821954bae9f1aad67c72879af588dce6bd9894e))


### Bug Fixes

* slow cherry-pick ([252f076](https://github.com/develar/branch-deck/commit/252f07683fd0bd7ed29b520a7324f7de1e8992f9))
* truncate commit message text ([a9bcecf](https://github.com/develar/branch-deck/commit/a9bcecf4c9e789e00a9d96e532cd5d5ae6e8c37e))
* use a correct base commit to avoid cherry-picking unrelated changes ([372ebe7](https://github.com/develar/branch-deck/commit/372ebe7bc4a6e4f03d9da0bd18a3d7efa3ede640))

## [0.3.0](https://github.com/develar/branch-deck/compare/branch-deck-v0.2.0...branch-deck-v0.3.0) (2025-07-06)


### Features

* auto-update ([00ab5ef](https://github.com/develar/branch-deck/commit/00ab5efc56384520a83678c5264ea5682ec95659))


### Bug Fixes

* truncate commit message text ([a9bcecf](https://github.com/develar/branch-deck/commit/a9bcecf4c9e789e00a9d96e532cd5d5ae6e8c37e))

## [0.2.0](https://github.com/develar/branch-deck/compare/branch-deck-v0.1.0...branch-deck-v0.2.0) (2025-07-02)


### Features

* branch parallel processing, sanitize branch name ([8821954](https://github.com/develar/branch-deck/commit/8821954bae9f1aad67c72879af588dce6bd9894e))


### Bug Fixes

* use a correct base commit to avoid cherry-picking unrelated changes ([372ebe7](https://github.com/develar/branch-deck/commit/372ebe7bc4a6e4f03d9da0bd18a3d7efa3ede640))
