import type { ReactNode } from "react"
import { useEffectEvent, useLayoutEffect, useRef } from "react"

export interface KeepFocusOnLeaveProps {
  /** Whether `children` show */
  shown: boolean
  /** What takes the focus with it as it leaves: a selector of the button and of its description */
  within: string
  /** Gives the focus to what stays (the row, the header), so its keys go on working */
  onFocusLost: () => void
  children: ReactNode
}

/**
 * `children` while `shown`. A button that leaves once its work is done (a push that finished) takes the focus with it when
 * the focus is in it or in its description: `onFocusLost` puts it where the user goes on
 */
export function KeepFocusOnLeave({ shown, within, onFocusLost, children }: KeepFocusOnLeaveProps) {
  const leftWithFocusRef = useRef(false)
  const focusLost = useEffectEvent(onFocusLost)
  useLayoutEffect(() => {
    if (!shown && leftWithFocusRef.current) {
      leftWithFocusRef.current = false
      focusLost()
    }
  }, [shown])
  if (!shown) {
    return null
  }
  return (
    <>
      <FocusLeaveWatch within={within} onLeave={() => (leftWithFocusRef.current = true)} />
      {children}
    </>
  )
}

/**
 * Tells when it leaves the page with the focus in `within`. Its layout cleanup runs before the nodes beside it are
 * removed, while the focus is still there; a removed element gets no blur to tell it later.
 */
function FocusLeaveWatch({ within, onLeave }: { within: string; onLeave: () => void }) {
  const leave = useEffectEvent(onLeave)
  useLayoutEffect(
    () => () => {
      if (document.activeElement?.closest(within) != null) {
        leave()
      }
    },
    [within],
  )
  return null
}
