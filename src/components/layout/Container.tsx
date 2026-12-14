import type { ComponentProps } from "react"
import { cn } from "cn"

export function Container({ className, ...props }: ComponentProps<"div">) {
  // the margin of the views on the canvas in the classic look, none in the IDE look (`--bd-canvas-*`)
  return <div className={cn("w-full px-(--bd-canvas-x) pb-(--bd-canvas-bottom)", className)} {...props} />
}
