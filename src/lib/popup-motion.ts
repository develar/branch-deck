/**
 * The motion of a popup in the classic look (docs/design/ui-theme.md, "Looks"): it zooms and fades in from the side it
 * opens on and out as it closes, as the popups of 1.46; the IDE look opens and closes a popup at once, as IntelliJ. A
 * structural swap, so every class is `not-ide:`; under reduced motion `src/index.css` stops it.
 */
export const POPUP_MOTION =
  "not-ide:origin-(--transform-origin) not-ide:duration-100 not-ide:data-[side=bottom]:slide-in-from-top-2 not-ide:data-[side=inline-end]:slide-in-from-left-2 not-ide:data-[side=inline-start]:slide-in-from-right-2 not-ide:data-[side=left]:slide-in-from-right-2 not-ide:data-[side=right]:slide-in-from-left-2 not-ide:data-[side=top]:slide-in-from-bottom-2 not-ide:data-open:animate-in not-ide:data-open:fade-in-0 not-ide:data-open:zoom-in-95 not-ide:data-closed:animate-out not-ide:data-closed:fade-out-0 not-ide:data-closed:zoom-out-95"

/** The fade and zoom of a dialog in the classic look, from its centre; its backdrop fades (`BACKDROP_MOTION`) */
export const DIALOG_MOTION =
  "not-ide:duration-100 not-ide:data-open:animate-in not-ide:data-open:fade-in-0 not-ide:data-open:zoom-in-95 not-ide:data-closed:animate-out not-ide:data-closed:fade-out-0 not-ide:data-closed:zoom-out-95"

/** The fade of the backdrop of a dialog in the classic look */
export const BACKDROP_MOTION = "not-ide:duration-100 not-ide:data-open:animate-in not-ide:data-open:fade-in-0 not-ide:data-closed:animate-out not-ide:data-closed:fade-out-0"

/** The fade of content that opens below a row or a header (its commits, a form's progress) in the classic look */
export const EXPAND_MOTION = "not-ide:animate-in not-ide:duration-150 not-ide:fade-in-0"
