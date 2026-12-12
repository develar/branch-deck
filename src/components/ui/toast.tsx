// local customisation: the focus is the `bd-focus` token of src/index.css, an outline (no ring, no `border-ring`)
// local customisation: typed `data.secondaryAction`, a body with the actions below the text when there are two (the
// primary one, then the secondary one, e.g. "Open in Patronus") or a description (the text keeps the width); the viewport `z-[60]` above the dialog overlays (`z-50`); the toast text `select-text`; the title
// and description `wrap-break-word`, so a path or branch name wider than the text column breaks instead of running
// under the action; `renderText` of the `Toaster` for a text title and description (the app links their issue keys,
// `App.tsx`; this file imports nothing of the app, which imports `toast` everywhere); the default `render` of the
// action and the close button in the body, not a parameter default (React Compiler cannot compile a JSX parameter
// default); an action whose label ends with "…" (it opens a dialog or a popover) closes its toast when pressed
// (`opensDialog`); `data.running` disables the primary action, `secondaryAction.disabled` the secondary one, while the
// operation it started runs ("Updating…", `src/lib/event-toast.ts`); the icon, the action beside the text and the close
// button align with the first line of the title (`items-start`), not with the middle of a long description; a
// description longer than 4 lines is clamped with "Show More", which shows the rest in a box of at most half the window
// that scrolls, so a long error (the words of a remote that refused a push) never grows the toast above the window, where
// its title and close button would be out of reach (`ClampedToastDescription`); no stack of cards: the open toasts are
// the rows of one panel (`ToastStack`), one of them open whole, the newest or the one the user opened, the others folded
// to a line of their icon, title and close button that opens on a click (`data-folded`), so many toasts take the room of
// one and a few lines in a short IDE tool window; a hover only pauses their time; the viewport scrolls a panel taller than
// the window (`max-h-dvh`)
"use client"

import * as React from "react"
import { Toast as ToastPrimitive } from "@base-ui/react/toast"
import { cn } from "cn"
import { XIcon, CircleCheckIcon, InfoIcon, TriangleAlertIcon, OctagonXIcon, Loader2Icon } from "lucide-react"
import { Button } from "@/components/ui/button"

const toast = ToastPrimitive.createToastManager()

function ToastProvider({ ...props }: ToastPrimitive.Provider.Props) {
  return <ToastPrimitive.Provider {...props} />
}

function ToastPortal({ ...props }: ToastPrimitive.Portal.Props) {
  return <ToastPrimitive.Portal data-slot="toast-portal" {...props} />
}

function ToastViewport({ className, ...props }: ToastPrimitive.Viewport.Props) {
  return (
    <ToastPrimitive.Viewport
      data-slot="toast-viewport"
      className={cn(
        // `p-4` keeps the shadow and the `bd-focus` outlines of the panel inside the box that scrolls
        "pointer-events-none fixed right-0 bottom-0 z-[60] flex max-h-dvh w-full max-w-[calc(var(--container-sm)+2rem)] flex-col-reverse overflow-x-hidden overflow-y-auto overscroll-contain p-4 outline-none",
        className,
      )}
      {...props}
    />
  )
}

function Toast({ className, ...props }: ToastPrimitive.Root.Props) {
  return (
    <ToastPrimitive.Root
      data-slot="toast"
      className={cn(
        // a row of the panel (`ToastStack`): the newest at the bottom, a divider above each older one
        "group/toast relative w-full border-divider outline-none select-text not-first:border-b focus-visible:bd-focus focus-visible:bd-focus-inset data-folded:hover:bg-action-hover data-limited:hidden",
        "[transform:translateX(var(--toast-swipe-movement-x))_translateY(var(--toast-swipe-movement-y))] [transition:transform_200ms_cubic-bezier(0.22,1,0.36,1),opacity_150ms] data-ending-style:opacity-0 data-starting-style:opacity-0",
        "data-ending-style:data-[swipe-direction=down]:[transform:translateY(calc(var(--toast-swipe-movement-y)+150%))]",
        "data-ending-style:data-[swipe-direction=left]:[transform:translateX(calc(var(--toast-swipe-movement-x)-150%))_translateY(var(--toast-swipe-movement-y))]",
        "data-ending-style:data-[swipe-direction=right]:[transform:translateX(calc(var(--toast-swipe-movement-x)+150%))_translateY(var(--toast-swipe-movement-y))]",
        "data-ending-style:data-[swipe-direction=up]:[transform:translateY(calc(var(--toast-swipe-movement-y)-150%))]",
        className,
      )}
      {...props}
    />
  )
}

function ToastContent({ className, ...props }: ToastPrimitive.Content.Props) {
  return <ToastPrimitive.Content data-slot="toast-content" className={cn("flex items-start gap-3 p-4 group-data-folded/toast:py-2", className)} {...props} />
}

function ToastTitle({ className, ...props }: ToastPrimitive.Title.Props) {
  return <ToastPrimitive.Title data-slot="toast-title" className={cn("text-sm font-medium wrap-break-word group-data-folded/toast:truncate", className)} {...props} />
}

function ToastDescription({ className, ...props }: ToastPrimitive.Description.Props) {
  return <ToastPrimitive.Description data-slot="toast-description" className={cn("text-sm wrap-break-word text-muted-foreground", className)} {...props} />
}

function ToastAction({ className, render, ...props }: ToastPrimitive.Action.Props) {
  return <ToastPrimitive.Action data-slot="toast-action" render={render ?? <Button variant="outline" size="sm" />} className={cn("shrink-0", className)} {...props} />
}

function ToastClose({ className, children, render, ...props }: ToastPrimitive.Close.Props) {
  return (
    <ToastPrimitive.Close
      data-slot="toast-close"
      aria-label="Close toast"
      render={render ?? <Button variant="ghost" size="icon-sm" />}
      className={cn("relative -my-1 shrink-0 text-muted-foreground after:absolute after:-inset-2 after:content-[''] hover:text-foreground", className)}
      {...props}
    >
      {children ?? <XIcon aria-hidden="true" />}
    </ToastPrimitive.Close>
  )
}

function ToastIcon({ type }: { type: string | undefined }) {
  let icon: React.ReactNode = null

  if (type === "success") {
    icon = <CircleCheckIcon aria-hidden="true" />
  }

  if (type === "info") {
    icon = <InfoIcon aria-hidden="true" />
  }

  if (type === "warning") {
    icon = <TriangleAlertIcon aria-hidden="true" />
  }

  if (type === "error") {
    icon = <OctagonXIcon className="text-destructive" aria-hidden="true" />
  }

  if (type === "loading") {
    icon = <Loader2Icon className="animate-spin" aria-hidden="true" />
  }

  if (!icon) {
    return null
  }

  return (
    <span data-slot="toast-icon" className="flex h-5 shrink-0 items-center [&_svg]:pointer-events-none [&_svg:not([class*='size-'])]:size-4">
      {icon}
    </span>
  )
}

/** At most this many lines of a description show until "Show More" */
const DESCRIPTION_LINES = "line-clamp-4"

/**
 * The description of a toast in at most 4 lines; a longer one offers "Show More", which shows the rest in a box of at
 * most half the window that scrolls, and "Show Less". The toast keeps its title and close button in the window whatever
 * the length of the text. Measured as it lays out open (the width of a toast is that of the viewport, `max-w-sm`, not
 * of its text; no `ResizeObserver`, whose one maker, `observeSize`, imports the app this file must not), so again when
 * a folded toast opens; a toast updated in place with other words mounts it anew (its `key`)
 */
function ClampedToastDescription({ folded, children }: { folded: boolean; children: React.ReactNode }) {
  const ref = React.useRef<HTMLParagraphElement>(null)
  const [expanded, setExpanded] = React.useState(false)
  const [clamped, setClamped] = React.useState(false)
  React.useLayoutEffect(() => {
    const element = ref.current
    if (element !== null && !expanded && !folded) {
      setClamped(element.scrollHeight > element.clientHeight)
    }
  }, [expanded, folded])
  return (
    <>
      <ToastDescription ref={ref} className={cn(expanded ? "max-h-[50vh] overflow-y-auto" : DESCRIPTION_LINES, "group-data-folded/toast:hidden")}>
        {children}
      </ToastDescription>
      {(clamped || expanded) && (
        <Button variant="link" size="xs" className="h-auto self-start p-0 group-data-folded/toast:hidden" onClick={() => setExpanded(!expanded)}>
          {expanded ? "Show Less" : "Show More"}
        </Button>
      )}
    </>
  )
}

/** Custom toast data */
interface ToastData {
  /** A second action after the primary one (`actionProps`): both go below the text, e.g. Fetch, then "Open in Patronus" */
  secondaryAction?: { label: string; onClick: () => void; disabled?: boolean }
  /** The operation of the primary action runs (from any surface): the action is disabled, its label says so */
  running?: boolean
}

/** Renders a text title or description of a toast, e.g. with its issue keys as links */
type ToastTextRenderer = (text: string, part: "title" | "description") => React.ReactNode

/** A text title or description through `renderText`; any other content (or none) is the toast's own */
function renderToastText(text: React.ReactNode, part: "title" | "description", renderText: ToastTextRenderer | undefined): React.ReactNode {
  return renderText !== undefined && typeof text === "string" && text !== "" ? renderText(text, part) : undefined
}

/**
 * An action that asks for more before it acts ends with "…" (docs/contributing/ux-writing.md) and opens a dialog or a
 * popover: its toast closes when it is pressed, as the toasts lie above the dialogs (`z-[60]`) and would cover the
 * footer of the dialog it opened until they time out
 */
function opensDialog(label: React.ReactNode): boolean {
  return typeof label === "string" && label.endsWith("…")
}

/** The toast the user opened from its folded row, while the newest toast is still `newestId` */
interface OpenedToast {
  id: string
  newestId: string
}

/**
 * The toast shown whole: the one the user opened until a newer toast comes, else the newest one that shows. A toast
 * that closes stays open while it fades out, and the next one opens once it is gone
 */
function openToastId(toasts: ToastPrimitive.Root.ToastObject[], newestId: string, opened: OpenedToast | null): string {
  const stillOpened = opened !== null && opened.newestId === newestId && toasts.some(toastItem => toastItem.id === opened.id && toastItem.limited !== true)
  return stillOpened ? opened.id : newestId
}

/**
 * The open toasts as the rows of one panel, the newest at the bottom: one toast is open whole, each other one is folded
 * to a line that opens it on a click. The panel fades in with its first toast and out with its last one
 */
function ToastStack({ renderText }: { renderText?: ToastTextRenderer }) {
  const { toasts, close } = ToastPrimitive.useToastManager<ToastData>()
  const [opened, setOpened] = React.useState<OpenedToast | null>(null)
  if (toasts.length === 0) {
    return null
  }
  // the newest toast that shows: one past the limit (`limited`) waits hidden for room; every toast keeps its root, which
  // removes it once it closed
  const newestId = toasts.find(toastItem => toastItem.limited !== true)?.id
  const openId = newestId === undefined ? undefined : openToastId(toasts, newestId, opened)
  return (
    <div
      data-slot="toast-stack"
      data-starting={toasts.every(toastItem => toastItem.transitionStatus === "starting") ? "" : undefined}
      data-ending={toasts.every(toastItem => toastItem.transitionStatus === "ending") ? "" : undefined}
      className="pointer-events-auto flex flex-col-reverse overflow-hidden rounded-2xl! border bg-popover text-popover-foreground shadow-lg transition-opacity duration-150 data-ending:opacity-0 data-starting:opacity-0"
    >
      {toasts.map(toastItem => (
        <ToastRow
          key={toastItem.id}
          toastItem={toastItem}
          folded={toastItem.id !== openId}
          onOpen={() => setOpened(newestId === undefined ? null : { id: toastItem.id, newestId })}
          close={close}
          renderText={renderText}
        />
      ))}
    </div>
  )
}

interface ToastRowProps {
  toastItem: ToastPrimitive.Root.ToastObject<ToastData>
  /** Only its icon, title and close button show, on one line; a click on the line opens it */
  folded: boolean
  onOpen: () => void
  close: (id: string) => void
  renderText: ToastTextRenderer | undefined
}

function ToastRow({ toastItem, folded, onOpen, close, renderText }: ToastRowProps) {
  const closeOnPress = opensDialog(toastItem.actionProps?.children) ? () => close(toastItem.id) : undefined
  const secondaryAction = toastItem.data?.secondaryAction
  // an action beside a title and a description squeezes them into a narrow column: it goes below them, as two do
  const stacked = secondaryAction !== undefined || (toastItem.description != null && toastItem.actionProps != null)
  return (
    <Toast toast={toastItem} data-folded={folded ? "" : undefined}>
      {folded && (
        // above the text and under the close button, which comes later: the whole line opens the toast
        <button
          type="button"
          data-slot="toast-open"
          aria-label="Open toast"
          className="absolute inset-0 outline-none focus-visible:bd-focus focus-visible:bd-focus-inset"
          onClick={onOpen}
        />
      )}
      <ToastContent>
        <ToastIcon type={toastItem.type} />
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <ToastTitle>{renderToastText(toastItem.title, "title", renderText)}</ToastTitle>
          <ClampedToastDescription folded={folded} key={typeof toastItem.description === "string" ? toastItem.description : undefined}>
            {renderToastText(toastItem.description, "description", renderText)}
          </ClampedToastDescription>
          {stacked && (
            // the primary action first
            <div className="flex gap-2 pt-1 group-data-folded/toast:hidden">
              <ToastAction onClick={closeOnPress} disabled={toastItem.data?.running === true} />
              {secondaryAction !== undefined && (
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={secondaryAction.disabled === true}
                  onClick={() => {
                    secondaryAction.onClick()
                    if (opensDialog(secondaryAction.label)) {
                      close(toastItem.id)
                    }
                  }}
                >
                  {secondaryAction.label}
                </Button>
              )}
            </div>
          )}
        </div>
        {!stacked && <ToastAction onClick={closeOnPress} disabled={toastItem.data?.running === true} className="-my-1 group-data-folded/toast:hidden" />}
        <ToastClose />
      </ToastContent>
    </Toast>
  )
}

interface ToasterProps extends ToastPrimitive.Provider.Props {
  renderText?: ToastTextRenderer
}

function Toaster({ children, toastManager = toast, renderText, ...props }: ToasterProps) {
  return (
    <ToastProvider toastManager={toastManager} {...props}>
      {children}
      <ToastPortal>
        <ToastViewport>
          <ToastStack renderText={renderText} />
        </ToastViewport>
      </ToastPortal>
    </ToastProvider>
  )
}

const createToastManager = ToastPrimitive.createToastManager
const useToastManager = ToastPrimitive.useToastManager

export {
  Toaster,
  Toast,
  ToastAction,
  ToastClose,
  ToastContent,
  ToastDescription,
  ToastPortal,
  ToastProvider,
  ToastTitle,
  ToastViewport,
  createToastManager,
  toast,
  useToastManager,
}
