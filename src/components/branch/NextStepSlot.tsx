import { lazy, Suspense, useRef } from "react"
import type { ReactNode, RefObject } from "react"
import { cn } from "cn"
import { Button } from "@/components/ui/button"
import { Kbd } from "@/components/ui/kbd"
import { Spinner } from "@/components/ui/spinner"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { RequestReviewPopover } from "@/components/branch/RequestReviewPopover"
import { SafePushButton } from "@/components/branch/SafePushButton"
import { useBranchNextStep } from "@/hooks/useBranchNextStep"
import type { SlotStart } from "@/hooks/useSlotStart"
import { slotItems, useSlotStart } from "@/hooks/useSlotStart"
import { useHostsWholeStack, useStackNextStep } from "@/hooks/useStackNextStep"
import type { PullRequest } from "@/lib/bindings"
import type { MenuItem } from "@/lib/menu"
import { formatKbds, FROM_MENU } from "@/lib/menu"
import { isStartItem } from "@/lib/push-to-baseline"
import { countRender } from "@/lib/render-counts"
import { stackReadinessKey } from "@/lib/whole-stack"
import type { BranchNextStep, NextStepTone } from "@/presenters/next-step"
import type { Branch } from "@/stores/branch-sync"
import { useStackBranch, useWholeStack } from "@/stores/branch-sync"
import { usePullRequest, useStackPullRequest } from "@/stores/pull-requests"
import { setRequestReviewOpen, useRequestReviewOpen } from "@/stores/request-review-popover"
import { useReviewReadiness } from "@/stores/review-readiness"
import type { SafePushAsk, SafePushPlacement } from "@/stores/safe-push"
import { useSafePushAsk } from "@/stores/safe-push"

const SafePushPopover = lazy(() => import("@/components/branch/SafePushPopover").then(it => ({ default: it.SafePushPopover })))

/** What the slot reads of its branch: its name and the remote status Request Review… needs (`Branch.row` has them) */
type SlotBranch = Pick<Branch, "name" | "remoteStatus">

/**
 * The next step of a branch row, after the push button, in the step track of the Actions column, so the steps, the push
 * buttons and "⋯" line up down the table and its islands: the step of the first row of the
 * [Next Step](../../../openspec/specs/branch/next-step/spec.md) table that matches (`getBranchNextStep`), the same that disables
 * "Safe Push" everywhere else:
 * - "Safe Push" ("Safe Push · 3" for a stacked branch, which lands what it is built on with it), which starts at once
 *   when it has nothing to say, else opens its popover at the slot (`SafePushPopover`, the anchor of every surface's
 *   start of the branch: the menu, S, the preview, the review window, a toast);
 *   "Restart Safe Push" after a failed or canceled robot of the branch as it is; "Retarget #7 to master" of a pull
 *   request into another base; "Create Pull Request…" or "Request Review…" where the approvals that count are missing;
 * - nothing while the Status cell says why: a sync, a failed sync, a blocked branch, a robot that runs or merged, a
 *   Safe Push that lands the branch (`PushHold`), a branch that landed, and a wait (`BranchNextStep.wait`: "Awaiting
 *   review", "Changes requested", "Draft"), a state and no action, which the Status cell says (`StepWaitStatus`);
 * - while a start of the branch runs, or on the root of a small stack of its whole stack, the steps of that start with
 *   its Cancel, whatever the step (`SlotAction`);
 * - on the root of a stack that forks, whose row hosts its whole stack (`useHostsWholeStack`), the step of that whole
 *   stack ("Safe Push · 4", `HostedStackSlot`), the step of its island's header there instead.
 * Nothing in a repository that is off Patronus, but the anchors of Request Review…, which asks GitHub
 * (`RequestReviewAnchors`).
 */
export interface NextStepSlotProps {
  branch: SlotBranch
  /**
   * The header of a stack island: the step of the last branch of its main line, whose Safe Push lands the line in one
   * robot, its popover at the header's slot, with the hover of the header; the step of the row otherwise
   */
  stackHeader?: { description: string }
  /** The row of the root of an island: the Request Review… of its whole stack opens at the island's header, not here */
  wholeStackInHeader?: boolean
}

export function NextStepSlot({ branch, stackHeader, wholeStackInHeader = false }: NextStepSlotProps) {
  // the root of a stack that forks hosts its whole stack, which has no row of its own: its slot is the whole stack's
  const hosts = useHostsWholeStack(stackHeader === undefined ? branch.name : "")
  return hosts ? (
    <HostedStackSlot branch={branch} inIsland={wholeStackInHeader} />
  ) : (
    <OwnStepSlot branch={branch} stackHeader={stackHeader} wholeStackInHeader={wholeStackInHeader} />
  )
}

/** The slot of the step of the branch itself (`NextStepSlot`) */
function OwnStepSlot({ branch, stackHeader, wholeStackInHeader = false }: NextStepSlotProps) {
  if (stackHeader === undefined) {
    countRender(`step:${branch.name}`)
  }
  const step = useBranchNextStep(branch.name)
  const placement = stackHeader === undefined ? "row" : "stack-header"
  const ask = useSafePushAsk(branch.name, placement)
  const wholeStackAsk = useSafePushAsk(stackReadinessKey(branch.name), "row")
  // the start of the branch, or of the whole stack of a small stack (no island), asked here: its steps show here
  const running = useSlotStart(branch.name, stackHeader === undefined && !wholeStackInHeader ? branch.name : "")
  const shown = step === null || step.kind === "hidden" ? null : step
  if (shown === null && running === null) {
    // no step where Patronus doesn't answer; Request Review… of an open pull request asks GitHub, from the menus
    return stackHeader === undefined ? <RequestReviewAnchors branch={branch} wholeStack={!wholeStackInHeader} /> : null
  }
  const { button, requestReview } = slotItems(shown, running)
  return (
    <StepSlotFrame
      branch={branch}
      step={shown}
      running={running}
      button={button}
      placement={placement}
      shortcut={stackHeader === undefined ? "S" : undefined}
      description={stackHeader?.description}
      showKeys={stackHeader === undefined}
      stackPath="landing"
      asks={stackHeader === undefined ? [ask, wholeStackAsk] : [ask]}
    >
      {stackHeader === undefined && <RequestReview branch={branch} step={requestReview} />}
      {/* and the Request Review… of its pull request, from "Whole Stack ›" of the root's menu */}
      {stackHeader === undefined && !wholeStackInHeader && <WholeStackRequestReviewAnchor root={branch.name} />}
    </StepSlotFrame>
  )
}

/**
 * The slot of the row of the root of a stack that forks, which hosts its whole stack (`NextStepView.hosted`,
 * Rust's): the whole stack has no row of its own, so this slot shows its step (`useStackNextStep`, the step of its stack
 * branch), the same words as the landing overview and the Plan card of its unit: "Safe Push · 4" (one robot lands every
 * branch of it, side branches too; S starts it, its popover at this row), disabled with the reason while its stack
 * branch is not built; its restart, "Create Pull Request…" of the stack, Request Review… of its pull request; nothing of a
 * wait, which the Status cell says. In an island (`inIsland`) the header shows that step: the slot leaves it there, as
 * the row leaves Push with Children to the header. The root's own start ("Safe Push Root Only" of its "⋯") shows its
 * steps here, and its popover and the Request Review… of its own pull request open here.
 */
function HostedStackSlot({ branch, inIsland }: { branch: SlotBranch; inIsland: boolean }) {
  countRender(`step:${branch.name}`)
  const root = branch.name
  const key = stackReadinessKey(root)
  const next = useStackNextStep(inIsland ? "" : root)
  const ask = useSafePushAsk(root, "row")
  // the start of the whole stack asked at this row (the preview of the root), else at the header of its island
  const stackAsk = useSafePushAsk(key, "row")
  // a start of the whole stack (where the slot shows it) or of the root runs: its steps show here
  const running = useSlotStart(root, inIsland ? "" : root)
  const stack = useStackBranch(root)
  const pullRequest = useStackPullRequest(root)
  const step = next?.leaf === null && next.step.kind !== "hidden" ? next.step : null
  if (step === null && running === null && ask === null) {
    // no step where Patronus doesn't answer; Request Review… of an open pull request asks GitHub, from the menus
    return <RequestReviewAnchors branch={branch} wholeStack={!inIsland} />
  }
  const { button, requestReview } = slotItems(step, running)
  return (
    <StepSlotFrame branch={branch} wholeStack={root} step={step} running={running} button={button} placement="row" shortcut="S" showKeys stackPath="landing" asks={[ask, stackAsk]}>
      {/* the Request Review… of its own pull request, from its "⋯" */}
      <RequestReview branch={branch} step={null} />
      {/* and of the pull request of its whole stack: the step's, else from "Whole Stack ›" of its "⋯" */}
      {!inIsland && <RequestReviewSlot owner={{ name: key, remoteStatus: stack?.remoteStatus ?? null }} pullRequest={pullRequest} step={requestReview} />}
    </StepSlotFrame>
  )
}

export interface StepSlotFrameProps {
  branch: SlotBranch
  wholeStack?: string
  step: BranchNextStep | null
  running: SlotStart
  button: MenuItem | null
  placement: SafePushPlacement
  shortcut?: string
  description?: string
  showKeys: boolean
  stackPath?: "landing"
  asks: readonly (SafePushAsk | null)[]
  children?: ReactNode
}

/** The container of a next-step slot: its `SlotAction`, its review anchors/popovers, and its Safe Push ask popovers */
export function StepSlotFrame({ branch, wholeStack, step, running, button, placement, shortcut, description, showKeys, stackPath, asks, children }: StepSlotFrameProps) {
  const slotRef = useRef<HTMLDivElement>(null)
  return (
    <div
      ref={slotRef}
      className="flex min-w-0 items-center"
      data-testid="next-step-slot"
      data-step={step?.kind}
      data-waits-for={step?.waitsFor ?? undefined}
      data-stack-path={stackPath}
      data-whole-stack={wholeStack}
    >
      <SlotAction
        branch={branch}
        wholeStack={wholeStack}
        running={running}
        item={button}
        tone={step?.tone ?? "default"}
        placement={placement}
        shortcut={shortcut}
        description={description}
        showKeys={showKeys}
      />
      {children}
      {asks.map((ask, index) => (
        <SafePushAskPopover key={index} ask={ask} anchor={slotRef} />
      ))}
    </div>
  )
}

/**
 * What the slot of a row or of a stack header shows of its step, one rule for each of them: a start of its subjects
 * that runs (`running`), whatever the step, with its steps, its progress and Cancel ("Pushing 45%", `SafePushButton`);
 * else the start of the step ("Safe Push · 3", of `wholeStack` where the slot's step is a whole stack's); else the other
 * action of the step (`StepButton`); nothing without an item (a wait, the Request Review… whose popover holds its button)
 */
function SlotAction({
  branch,
  wholeStack,
  running,
  item,
  tone,
  placement,
  shortcut,
  description,
  showKeys,
}: {
  branch: SlotBranch
  wholeStack?: string
  running: SlotStart
  item: MenuItem | null
  tone: NextStepTone
  placement: SafePushPlacement
  shortcut?: string
  description?: string
  showKeys: boolean
}) {
  if (running !== null) {
    // the start of the step's own subject keeps its key and its words
    const same = running.wholeStack === wholeStack
    return (
      <SafePushButton
        branch={branch}
        wholeStack={running.wholeStack}
        shortcut={same ? shortcut : undefined}
        description={same ? description : undefined}
        placement={placement}
        compact
      />
    )
  }
  if (item === null) {
    return null
  }
  return isStartItem(item) ? (
    <SafePushButton branch={branch} wholeStack={wholeStack} shortcut={shortcut} description={description} placement={placement} compact />
  ) : (
    <StepButton action={item} tone={tone} showKeys={showKeys} />
  )
}

/** The popover of a start asked at a slot (`useSafePushAsk`); nothing without one */
function SafePushAskPopover({ ask, anchor }: { ask: SafePushAsk | null; anchor: RefObject<HTMLElement | null> }) {
  if (ask === null) {
    return null
  }
  return (
    <Suspense fallback={null}>
      <SafePushPopover key={`${ask.mode}:${ask.profileId ?? ""}:${ask.bypassReview === true}:${ask.requestReview === true}`} ask={ask} anchor={anchor} />
    </Suspense>
  )
}

/**
 * The Request Review… popover of the row's open pull request: around the step's button in row 9, else around an
 * anchor at the end of the slot, which the item of the branch menu opens (`openRequestReview`)
 */
function RequestReview({ branch, step }: { branch: SlotBranch; step: MenuItem | null }) {
  return <RequestReviewSlot owner={branch} pullRequest={usePullRequest(branch.name)} step={step} />
}

/**
 * The Request Review… popover of an open pull request at a slot: of a branch, or of the whole stack (`owner` its
 * readiness key and the remote status of its stack branch, the header of its island)
 */
export function RequestReviewSlot({ owner, pullRequest, step }: { owner: Pick<Branch, "name" | "remoteStatus">; pullRequest: PullRequest | undefined; step: MenuItem | null }) {
  const readiness = useReviewReadiness(owner.name)?.readiness ?? null
  const open = useRequestReviewOpen(owner.name)
  if (pullRequest?.state !== "open") {
    return null
  }
  const trigger =
    step === null ? (
      // a target for the popover only: the menu item opens it
      <button type="button" tabIndex={-1} aria-hidden className="size-0 self-end overflow-hidden" data-testid="request-review-anchor" />
    ) : (
      <TooltipTrigger render={stepButton(step, "default", () => {})} />
    )
  const popover = (
    <RequestReviewPopover
      branch={owner}
      pullRequest={pullRequest}
      readiness={readiness}
      trigger={trigger}
      open={open}
      onOpenChange={nextOpen => setRequestReviewOpen(owner.name, nextOpen)}
    />
  )
  return step === null ? (
    popover
  ) : (
    <Tooltip>
      {popover}
      <TooltipContent className="whitespace-pre-line" data-testid="next-step-hover">
        {step.description}
      </TooltipContent>
    </Tooltip>
  )
}

/**
 * The anchors of the Request Review… popovers of a row without a next step (a repository without Patronus): of its
 * pull request and, on the root of a small stack, of the pull request of its whole stack, which the menus open
 * (`openRequestReview`); the push and "⋯" of the row stand where they stand in every other row (`GaplessAnchors`)
 */
function RequestReviewAnchors({ branch, wholeStack }: { branch: SlotBranch; wholeStack: boolean }) {
  const own = usePullRequest(branch.name)?.state === "open"
  const forks = useWholeStack(branch.name)?.kind === "forking"
  const stackPullRequest = useStackPullRequest(branch.name)
  const ofStack = wholeStack && forks && stackPullRequest?.state === "open"
  if (!own && !ofStack) {
    return null
  }
  return (
    <GaplessAnchors>
      <RequestReview branch={branch} step={null} />
      {ofStack && <WholeStackRequestReviewAnchor root={branch.name} />}
    </GaplessAnchors>
  )
}

/**
 * Anchors of popovers in the step track of a row or a header (`ColumnTrack`): without a width, so a track that holds only
 * anchors in every row costs nothing, its gutter neither
 */
export function GaplessAnchors({ children }: { children: ReactNode }) {
  return (
    <div className="flex self-stretch" data-testid="request-review-anchors">
      {children}
    </div>
  )
}

/**
 * The Request Review… popover of the open pull request of the whole stack of `root`, at an anchor of a slot, where no
 * step of the whole stack shows it: the root's row of a small stack (no island), and the header of an island while a
 * Safe Push runs in the stack (its slot is empty). "Request Review…" of the whole stack's actions opens it
 * (`getWholeStackMenuItems`, `openRequestReview` of its key); nothing for a stack that doesn't fork.
 */
export function WholeStackRequestReviewAnchor({ root }: { root: string }) {
  const stack = useStackBranch(root)
  const forks = useWholeStack(root)?.kind === "forking"
  const pullRequest = useStackPullRequest(root)
  if (!forks || stack === undefined) {
    return null
  }
  return <RequestReviewSlot owner={{ name: stackReadinessKey(root), remoteStatus: stack.remoteStatus }} pullRequest={pullRequest} step={null} />
}

const toneClass: Readonly<Record<NextStepTone, string>> = {
  default: "",
  quiet: "text-muted-foreground",
  destructive: "text-destructive hover:text-destructive",
}

/**
 * An action of the branch as a ghost `xs` button of the Actions cell, its label truncated to the slot; the hover says
 * the whole text (why a disabled one is), and the key of the focused row that runs it (O) where the slot is a row's
 */
export function StepButton({ action, tone, showKeys }: { action: MenuItem; tone: NextStepTone; showKeys: boolean }) {
  const isDisabled = action.disabled === true
  const button = stepButton(action, tone, () => action.onSelect(FROM_MENU))
  // the key with its modifiers in one text, as the Kbd of a menu item button says it
  const key = isDisabled || !showKeys || action.kbds === undefined || action.kbds.length === 0 ? undefined : formatKbds(action.kbds)
  // one root whether there is something to say or not: the button keeps its node, its focus and its hover as its
  // reason comes and goes (openspec/specs/branch/branch-row/spec.md, Hover and click)
  return (
    <Tooltip lazy disabled={action.description === undefined && key === undefined}>
      <TooltipTrigger render={button} />
      <TooltipContent
        className="whitespace-pre-line"
        data-testid="next-step-hover"
        description={[action.description, key === undefined ? undefined : `Shortcut: ${key}`].filter(words => words !== undefined).join(" · ") || false}
      >
        {action.description}
        {key !== undefined && <Kbd>{key}</Kbd>}
      </TooltipContent>
    </Tooltip>
  )
}

/** The ghost `xs` button of a step, `onClick` its action (none where a popover trigger opens it) */
function stepButton(action: MenuItem, tone: NextStepTone, onClick: () => void) {
  const isDisabled = action.disabled === true
  // the action of the slot runs (a retarget, a restart): its spinner in place of the icon, not dimmed
  const running = action.running === true
  const Icon = action.icon
  return (
    <Button
      variant="ghost"
      size="xs"
      disabled={isDisabled}
      aria-busy={running || undefined}
      // the hover says why: Base UI keeps the button focusable, dimmed by `Button` unless it runs
      focusableWhenDisabled
      className={cn("h-(--bd-row-control-h) max-w-full min-w-0", toneClass[tone])}
      data-testid="next-step"
      data-tone={tone}
      onClick={event => {
        // the row toggles on a click
        event.stopPropagation()
        // the second click of a double click was meant for the step before (a refused start shows the step after it)
        if (event.detail > 1) {
          return
        }
        onClick()
      }}
    >
      {running ? <Spinner data-icon="inline-start" /> : Icon !== undefined && <Icon data-icon="inline-start" />}
      <span className="truncate">{action.compactLabel ?? action.label}</span>
    </Button>
  )
}
