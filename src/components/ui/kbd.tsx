// local customisation: the radius and the surface of a key cap are tokens of the look (`--bd-kbd-*`, src/index.css,
// "Looks"): a tint in the classic look, the cap of `html-kit.js` (`:where(kbd)`, its border) in the IDE look; in a field
// and in a tooltip the tokens of those
import { cn } from "cn"

function Kbd({ className, ...props }: React.ComponentProps<"kbd">) {
  return (
    <kbd
      data-slot="kbd"
      className={cn(
        "pointer-events-none inline-flex h-5 w-fit min-w-5 items-center justify-center gap-1 rounded-(--bd-kbd-radius) bg-kbd px-1 font-sans text-xs font-medium text-muted-foreground select-none in-data-[slot=input-group]:bg-kbd-field in-data-[slot=tooltip-content]:bg-tooltip-kbd in-data-[slot=tooltip-content]:text-tooltip-kbd-foreground [&_svg:not([class*='size-'])]:size-3",
        className,
      )}
      {...props}
    />
  )
}

function KbdGroup({ className, ...props }: React.ComponentProps<"div">) {
  return <kbd data-slot="kbd-group" className={cn("inline-flex items-center gap-1 border-0 bg-transparent p-0 shadow-none", className)} {...props} />
}

export { Kbd, KbdGroup }
