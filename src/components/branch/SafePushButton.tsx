import { useEffect, useLayoutEffect, useRef } from "react"
import type { ReactNode } from "react"
import { cn } from "cn"
import { CircleHelpIcon, ShieldCheckIcon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Kbd } from "@/components/ui/kbd"
import { Spinner } from "@/components/ui/spinner"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { MenuItemButton } from "@/components/shared/MenuItemButton"
import { useBranchNextStep } from "@/hooks/useBranchNextStep"
import { useClosePreview } from "@/hooks/useClosePreview"
import { useOperationWords, useOperationWordsWhile } from "@/hooks/useOperationWords"
import { requestSafePush } from "@/hooks/useSafePush"
import { useStackNextStep } from "@/hooks/useStackNextStep"
import type { ActionId } from "@/lib/bindings"
import { isStartItem } from "@/lib/push-to-baseline"
import { formatStackPushing } from "@/lib/stack"
import { transferLabel } from "@/lib/transfer-progress"
import { stackReadinessKey } from "@/lib/whole-stack"
import { useRowPart } from "@/model/store"
import { getStartActionItems } from "@/presenters/actions"
import { presentOperationBusy } from "@/presenters/operations"
import type { Branch } from "@/stores/branch-sync"
import type { SafePushPlacement } from "@/stores/safe-push"
import { cancelLandAsking, useLandProgress, useLandRun } from "@/stores/safe-push"

export interface SafePushButtonProps {
  /** The branch whose next step it starts, by its name */
  branch: Pick<Branch, "name">
  /** `ghost` in the row and the preview footer, `outline` among the buttons of the robot details */
  variant?: "ghost" | "outline"
  /** The key that starts it where the button is (S on the focused row of the branch table), shown on hover */
  shortcut?: string
  /** Without the shield: in the Safe Push slot of the row, the shield of the finished robot stands before it */
  icon?: boolean
  /** Shown instead of the shield: the key of the branch preview (`<Kbd>S</Kbd>`), as its other footer buttons show theirs */
  hint?: ReactNode
  /** What the hover says while it can start, instead of the step's (the stack header: whose and what it lands) */
  description?: string
  /**
   * Where its popover opens: the slot of the row, or of the header of the stack island; of a whole stack without one, at
   * the header of its island, else at its root's row (`startPlaceOf`); the row of a branch
   */
  placement?: SafePushPlacement
  /**
   * The root whose whole stack it starts (`branch` is the root): its step, its start and its progress are the whole
   * stack's (`stackReadinessKey`); the branch's otherwise
   */
  wholeStack?: string
  /**
   * In the step column of a row or of an island header: as wide while a start runs as at rest, so a click moves no
   * column; its push shows as the compact push of the row does, the spinner and "45%", "Pushing 45%" (the branches
   * it pushes too) its accessible name and its hover
   */
  compact?: boolean
  /**
   * The edge of its place that stands where it is: the actions beside it (Cancel, those of a start whose answer was lost)
   * come on the other side, so they move nothing under the pointer that pressed it. `end` in the step track of a
   * row or a header, which stand at the end of the row, and in the footer of the preview; `start` among the buttons of
   * the robot details, which start their line
   */
  fixedEdge?: "end" | "start"
  className?: string
}

/** A click right after the button took the place of another step under the pointer is a click meant for that step */
const STEP_CHANGE_GUARD_MS = 700

/** The actions of a start (its cancel, those of a start whose answer was lost), whose words name an operation while one of them runs */
const START_ACTIONS: readonly ActionId[] = ["cancel-start", "open-unknown-start", "forget-start"]

/** A press of one of these keeps a click that waits for its plan: a control, whose action is its own */
const CONTROLS = "button, a[href], input, select, textarea, [role=button], [role=combobox], [role=option], [role=menuitem], [role=link], [role=tab], [role=checkbox], [role=switch]"

/**
 * "Safe Push" ("Safe Push · 3" for a stacked branch; "Push to master · 3" where the repository lands by a push of the
 * copy into the target), which lands with the branches it is built on), the start of the
 * branch's next step (`getBranchNextStep`): a click starts at once when there is nothing to say, else opens the popover
 * at the slot (`requestSafePush`); the hover says what it lands. While a start runs, its step is the label: "Checking…",
 * "Pushing 45%" ("Pushing 2 branches 45%" for a stack; the stack branch of the whole stack "Pushing 45%"), "Starting…":
 * the one indicator of its push; compact, the spinner and "45%", as the compact push of the row; Cancel beside it until
 * its robot starts (`start_actions`). Disabled with the reason on hover as every surface disables it. Inside the branch
 * preview the preview closes first: the start is the row's. The second click of a double click, and a click on the
 * button that just took the place of another step under the pointer (a poll changed the step), are ignored: they were
 * meant for what was there before.
 */
export function SafePushButton({
  branch,
  variant = "ghost",
  shortcut,
  icon = true,
  hint,
  description,
  placement,
  wholeStack,
  compact = false,
  fixedEdge = "end",
  className,
}: SafePushButtonProps) {
  const closePreview = useClosePreview()
  const branchStep = useBranchNextStep(wholeStack === undefined ? branch.name : "")
  // of a whole stack that forks, the step of its stack branch; a straight chain's is its last branch's, whose button that is
  const stackStep = useStackNextStep(wholeStack ?? "")
  const step = wholeStack === undefined ? branchStep : stackStep?.leaf === null ? stackStep.step : null
  // the start of the whole stack runs under its key, and pushes its stack branch alone
  const key = wholeStack === undefined ? branch.name : stackReadinessKey(wholeStack)
  const starting = useLandRun(key)
  // how far its push is, as the channel of this window's start tells it
  const operation = starting?.operation ?? null
  const progress = useLandProgress(operation?.id ?? null)
  // until when a click is ignored: the button took the place of another step under a pointer that stayed (null: not mounted yet)
  const guardUntil = useRef<number | null>(null)
  const item = step?.item != null && isStartItem(step.item) ? step.item : null
  const blocker = step?.safePushBlocker ?? null
  const disabled = blocker !== null || starting !== null
  const pushing = starting?.step === "pushing" ? transferLabel(wholeStack === undefined ? formatStackPushing(branch.name, starting.pushes) : "Pushing", progress) : null
  // whom its wait for the repository lock is for, as the view names the holder, or the operation it waits behind in the
  // queue ("Queued behind Updating the project"): every window says it
  const queued = starting?.queued ?? null
  const queueWords = useOperationWordsWhile(queued !== null)
  const waiting = starting?.waitingFor ?? (queued === null ? null : presentOperationBusy(queued, queueWords))
  // another process runs the start (an agent's `brd safe-push`): its words take the place of its step
  const elsewhere = starting?.by ?? null
  // a start whose answer was lost is a status of the slot, not a start that runs
  const lost = operation?.step.kind === "startUnknown"
  // the actions of the start beside the slot, as Rust offers them: Cancel before its robot starts, those of a lost start
  const offered = useRowPart(operation === null ? "" : `op:${operation.id}`, "actions")
  // the operations of the session, whose words its items may name: only while one of them runs or waits, so a row renders for nothing else
  const words = useOperationWords(offered, START_ACTIONS)
  const besideActions = operation === null ? [] : getStartActionItems(operation, offered, words)
  const label =
    starting === null
      ? (item?.label ?? "Safe Push")
      : elsewhere?.unknown === true
        ? elsewhere.label
        : elsewhere !== null
          ? `${elsewhere.label}…`
          : pushing !== null
            ? compact
              ? progress === null
                ? null
                : `${progress.percent}%`
              : pushing
            : starting.step === "waiting"
              ? "Waiting…"
              : starting.step === "checking"
                ? "Checking…"
                : "Starting…"
  const buttonRef = useRef<HTMLButtonElement | null>(null)
  const restWidth = useRef<number | null>(null)
  const busy = starting !== null
  // a click that waits for the plan of its start ("Checking…") ends on Escape or a press outside every control (another
  // row, an empty place): the user went on to something else, and nothing starts behind it. A press of another control
  // is an action of its own beside it (the start of another branch, the switch of the repository, which the start says)
  const waitsForPlan = starting?.waitsForPlan === true
  useEffect(() => {
    if (!waitsForPlan) {
      return
    }
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        cancelLandAsking(key)
      }
    }
    const onPointerDown = (event: PointerEvent) => {
      if (!(event.target instanceof Element && event.target.closest(CONTROLS) !== null)) {
        cancelLandAsking(key)
      }
    }
    document.addEventListener("keydown", onKeyDown, true)
    document.addEventListener("pointerdown", onPointerDown, true)
    return () => {
      document.removeEventListener("keydown", onKeyDown, true)
      document.removeEventListener("pointerdown", onPointerDown, true)
    }
  }, [waitsForPlan, key])
  // compact: the width at rest holds while a start runs, so a click moves no column ("Safe Push · 3" is wider than
  // "Checking…", the minimum covers "Safe Push", narrower than "Checking…")
  useLayoutEffect(() => {
    const button = buttonRef.current
    if (!compact || button === null) {
      return
    }
    if (busy) {
      button.style.minWidth = restWidth.current === null ? "" : `${restWidth.current}px`
    } else {
      button.style.minWidth = ""
      restWidth.current = button.getBoundingClientRect().width
    }
  }, [compact, busy, label])
  // the branches a compact label leaves out: "Pushing 2 branches 45%"; whom the wait is for
  const hovered = waiting ?? elsewhere?.description ?? (pushing !== null && pushing !== label ? pushing : (blocker ?? description ?? item?.description))
  const tooltip = (
    <TooltipContent description={hovered == null ? false : blocker === null && shortcut !== undefined ? `${hovered} · Shortcut: ${shortcut}` : hovered}>
      {hovered}
      {blocker === null && shortcut !== undefined && <Kbd>{shortcut}</Kbd>}
    </TooltipContent>
  )
  // a start whose answer was lost is a status of the slot, not an action that is off: its actions stand beside it (Open
  // in Patronus, Forget This Start), so the button is not dimmed (a class of the chain of `Button`, which `cn` merges with
  // its dimming). It stays the one element of the slot, which keeps its focus and the keys of the row as a start that ran
  // turns lost; its reason, which the tooltip says, is its description for a screen reader too (`TooltipTrigger`): the
  // root of a lost start mounts at once, as a lazy root describes its trigger only once reached
  const button = (
    <Tooltip lazy={!lost}>
      <TooltipTrigger
        render={
          <Button
            variant={variant}
            size="xs"
            disabled={disabled}
            // the hover says why: Base UI keeps the button focusable, dimmed by `Button` unless a start runs (`aria-busy`)
            focusableWhenDisabled
            aria-busy={(starting !== null && !lost) || undefined}
            data-status={lost ? "unknown" : undefined}
            // the push a compact label says by its percent only, the wait by whom it is for
            aria-label={waiting ?? (compact && pushing !== null && elsewhere === null ? pushing : undefined)}
            className={cn(
              "max-w-full min-w-0 tabular-nums",
              compact && "h-(--bd-row-control-h) min-w-26 justify-start",
              lost && "aria-disabled:not-aria-busy:opacity-100",
              className,
            )}
            data-testid="safe-push-button"
            ref={element => {
              buttonRef.current = element
              if (element !== null && guardUntil.current === null) {
                guardUntil.current = element.matches(":hover") ? performance.now() + STEP_CHANGE_GUARD_MS : 0
              }
            }}
            onClick={event => {
              // the row toggles on a click
              event.stopPropagation()
              if (event.detail > 1 || performance.now() < (guardUntil.current ?? 0)) {
                return
              }
              closePreview?.()
              void requestSafePush(key, { mode: "rebaseAutosquash", via: "click", placement: placement ?? (wholeStack === undefined ? "row" : undefined) })
            }}
          />
        }
      >
        {lost ? (
          <CircleHelpIcon data-icon="inline-start" />
        ) : starting !== null ? (
          <Spinner data-icon="inline-start" />
        ) : (
          (hint ?? (icon && (item?.icon === undefined ? <ShieldCheckIcon data-icon="inline-start" /> : <item.icon data-icon="inline-start" />)))
        )}
        {label !== null && <span className="truncate">{label}</span>}
      </TooltipTrigger>
      {tooltip}
    </Tooltip>
  )
  // the actions beside the slot are no label the cap of the step track truncates: the track takes their width. One
  // wrapper whether they are there or not: the button keeps its element, its focus and its hover as they come and go.
  // On the side away from the edge that stands: after the button in the track of a row, which stands at the end of the
  // row, they moved the button about 100 px from under the pointer that pressed it, and Cancel came there
  const beside = besideActions.length > 0
  const besideItems = besideActions.map(action => (
    <MenuItemButton key={action.id} item={action} variant="outline" className={compact ? "h-(--bd-row-control-h)" : undefined} data-testid={action.id} />
  ))
  return (
    <span className="inline-flex max-w-full min-w-0 items-center gap-1" data-beside-slot={beside ? "" : undefined}>
      {fixedEdge === "end" && besideItems}
      {button}
      {fixedEdge === "start" && besideItems}
    </span>
  )
}
