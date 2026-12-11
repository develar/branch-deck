import type { SVGProps } from "react"
import { cn } from "cn"

/** IntelliJ Platform New UI branch icon (`expui/general/vcs.svg`). */
export function BranchIcon({ className, ...props }: SVGProps<SVGSVGElement>) {
  return (
    <svg viewBox="0 0 16 16" fill="none" aria-hidden className={cn("size-4 shrink-0", className)} {...props}>
      <circle cx="4.5" cy="4" r="2" stroke="currentColor" strokeWidth={1} />
      <path d="M4.5 11.5H8.5C9.60457 11.5 10.5 10.6046 10.5 9.5V8" stroke="currentColor" strokeWidth={1} />
      <path d="M4.5 6.5L4.5 14.5" stroke="currentColor" strokeWidth={1} strokeLinecap="round" strokeLinejoin="round" />
      <circle cx="10.5" cy="6" r="2" stroke="currentColor" strokeWidth={1} />
    </svg>
  )
}
