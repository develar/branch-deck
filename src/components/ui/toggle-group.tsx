// local customisation: the focus is the `bd-focus` token of src/index.css, an outline (no ring, no `border-ring`):
// inside an item of a joined group (`bd-focus-inset`), which would cover its neighbour
// local customisation: pressed items use `html-kit.js` selection tokens (`bg-selection text-selection-foreground`); a
// joined outline group (`spacing={0}`) is one outlined row with rounded ends in the classic look and the segmented control
// of IntelliJ in the IDE look (`not-ide:` versus `ide:`, a structural swap of src/index.css, "Looks")
"use client"

import * as React from "react"
import { Toggle as TogglePrimitive } from "@base-ui/react/toggle"
import { ToggleGroup as ToggleGroupPrimitive } from "@base-ui/react/toggle-group"
import type { VariantProps } from "class-variance-authority"
import { cn } from "cn"
import { toggleVariants } from "@/components/ui/toggle"

const ToggleGroupContext = React.createContext<
  VariantProps<typeof toggleVariants> & {
    spacing?: number
    orientation?: "horizontal" | "vertical"
  }
>({
  size: "default",
  variant: "default",
  spacing: 2,
  orientation: "horizontal",
})

function ToggleGroup({
  className,
  variant,
  size,
  spacing = 2,
  orientation = "horizontal",
  children,
  ...props
}: ToggleGroupPrimitive.Props &
  VariantProps<typeof toggleVariants> & {
    spacing?: number
    orientation?: "horizontal" | "vertical"
  }) {
  return (
    <ToggleGroupPrimitive
      data-slot="toggle-group"
      data-variant={variant}
      data-size={size}
      data-spacing={spacing}
      data-orientation={orientation}
      style={{ "--gap": spacing } as React.CSSProperties}
      className={cn(
        "group/toggle-group flex w-fit flex-row items-center gap-[--spacing(var(--gap))] not-ide:data-[spacing=0]:data-[variant=outline]:rounded-2xl data-vertical:flex-col data-vertical:items-stretch ide:data-[spacing=0]:data-[variant=outline]:min-h-[26px] ide:data-[spacing=0]:data-[variant=outline]:gap-0 ide:data-[spacing=0]:data-[variant=outline]:rounded-[4px] ide:data-[spacing=0]:data-[variant=outline]:border ide:data-[spacing=0]:data-[variant=outline]:border-button-border ide:data-[spacing=0]:data-[variant=outline]:bg-transparent ide:data-[spacing=0]:data-[variant=outline]:p-0",
        className,
      )}
      {...props}
    >
      <ToggleGroupContext.Provider value={{ variant, size, spacing, orientation }}>{children}</ToggleGroupContext.Provider>
    </ToggleGroupPrimitive>
  )
}

function ToggleGroupItem({ className, children, variant = "default", size = "default", ...props }: TogglePrimitive.Props & VariantProps<typeof toggleVariants>) {
  const context = React.useContext(ToggleGroupContext)

  return (
    <TogglePrimitive
      data-slot="toggle-group-item"
      data-variant={context.variant || variant}
      data-size={context.size || size}
      data-spacing={context.spacing}
      className={cn(
        toggleVariants({
          variant: context.variant || variant,
          size: context.size || size,
        }),
        "shrink-0 group-data-[spacing=0]/toggle-group:bd-focus-inset focus:z-10 focus-visible:z-10",
        // the classic look: the items of a joined group as one outlined row, the pressed one in the selection tint
        "not-ide:group-data-[spacing=0]/toggle-group:rounded-none not-ide:group-data-[spacing=0]/toggle-group:px-2 not-ide:group-data-[spacing=0]/toggle-group:shadow-none not-ide:group-data-[spacing=0]/toggle-group:has-data-[icon=inline-end]:pr-1.5 not-ide:group-data-[spacing=0]/toggle-group:has-data-[icon=inline-start]:pl-1.5 not-ide:group-data-horizontal/toggle-group:data-[spacing=0]:first:rounded-l-2xl not-ide:group-data-vertical/toggle-group:data-[spacing=0]:first:rounded-t-2xl not-ide:group-data-horizontal/toggle-group:data-[spacing=0]:last:rounded-r-2xl not-ide:group-data-vertical/toggle-group:data-[spacing=0]:last:rounded-b-2xl not-ide:group-data-horizontal/toggle-group:data-[spacing=0]:data-[variant=outline]:border-l-0 not-ide:group-data-vertical/toggle-group:data-[spacing=0]:data-[variant=outline]:border-t-0 not-ide:group-data-horizontal/toggle-group:data-[spacing=0]:data-[variant=outline]:first:border-l not-ide:group-data-vertical/toggle-group:data-[spacing=0]:data-[variant=outline]:first:border-t",
        // the IDE look: the segmented control of IntelliJ, the pressed item raised on the button surface
        "ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:m-0 ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:h-[24px] ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:min-h-0 ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:rounded-[3px] ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:border ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:border-transparent ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:bg-transparent ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:px-2 ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:text-xs ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:font-normal ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:text-foreground ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:shadow-none ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:hover:bg-action-hover ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:hover:text-foreground ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:has-data-[icon=inline-start]:pl-1.5",
        "ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:z-10 ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:-m-px ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:h-[26px] ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:min-h-0 ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:rounded-[4px] ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:border-[color-mix(in_srgb,var(--foreground)_22%,var(--button-border))] ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:bg-button-bg ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:font-medium ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:text-foreground ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:shadow-none",
        "ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:z-10 ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:-m-px ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:h-[26px] ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:min-h-0 ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:rounded-[4px] ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:border-[color-mix(in_srgb,var(--foreground)_22%,var(--button-border))] ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:bg-button-bg ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:font-medium ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:text-foreground ide:group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:shadow-none",
        className,
      )}
      {...props}
    >
      {children}
    </TogglePrimitive>
  )
}

export { ToggleGroup, ToggleGroupItem }
