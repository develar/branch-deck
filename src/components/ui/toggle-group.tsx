// local customisation: the focus is the `bd-focus` token of src/index.css, an outline (no ring, no `border-ring`):
// inside an item of a joined group (`bd-focus-inset`), which would cover its neighbour
// local customisation: pressed items use `html-kit.js` selection tokens (`bg-selection text-selection-foreground`),
// and joined outline groups sit on `bg-control` so segmented controls read cleanly on both `--canvas` headers and `--card` bars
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
        "group/toggle-group flex w-fit flex-row items-center gap-[--spacing(var(--gap))] data-[spacing=0]:data-[variant=outline]:min-h-[26px] data-[spacing=0]:data-[variant=outline]:gap-0 data-[spacing=0]:data-[variant=outline]:rounded-[4px] data-[spacing=0]:data-[variant=outline]:border data-[spacing=0]:data-[variant=outline]:border-button-border data-[spacing=0]:data-[variant=outline]:bg-transparent data-[spacing=0]:data-[variant=outline]:p-0 data-vertical:flex-col data-vertical:items-stretch",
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
        "group-data-[spacing=0]/toggle-group:data-[variant=outline]:m-0 group-data-[spacing=0]/toggle-group:data-[variant=outline]:h-[24px] group-data-[spacing=0]/toggle-group:data-[variant=outline]:min-h-0 group-data-[spacing=0]/toggle-group:data-[variant=outline]:rounded-[3px] group-data-[spacing=0]/toggle-group:data-[variant=outline]:border group-data-[spacing=0]/toggle-group:data-[variant=outline]:border-transparent group-data-[spacing=0]/toggle-group:data-[variant=outline]:bg-transparent group-data-[spacing=0]/toggle-group:data-[variant=outline]:px-2 group-data-[spacing=0]/toggle-group:data-[variant=outline]:text-xs group-data-[spacing=0]/toggle-group:data-[variant=outline]:font-normal group-data-[spacing=0]/toggle-group:data-[variant=outline]:text-foreground group-data-[spacing=0]/toggle-group:data-[variant=outline]:shadow-none group-data-[spacing=0]/toggle-group:data-[variant=outline]:hover:bg-action-hover group-data-[spacing=0]/toggle-group:data-[variant=outline]:hover:text-foreground group-data-[spacing=0]/toggle-group:data-[variant=outline]:has-data-[icon=inline-start]:pl-1.5",
        "group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:z-10 group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:-m-px group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:h-[26px] group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:min-h-0 group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:rounded-[4px] group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:border-[color-mix(in_srgb,var(--foreground)_22%,var(--button-border))] group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:bg-button-bg group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:font-medium group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:text-foreground group-data-[spacing=0]/toggle-group:data-[variant=outline]:aria-pressed:shadow-none",
        "group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:z-10 group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:-m-px group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:h-[26px] group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:min-h-0 group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:rounded-[4px] group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:border-[color-mix(in_srgb,var(--foreground)_22%,var(--button-border))] group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:bg-button-bg group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:font-medium group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:text-foreground group-data-[spacing=0]/toggle-group:data-[variant=outline]:data-[state=on]:shadow-none",
        className,
      )}
      {...props}
    >
      {children}
    </TogglePrimitive>
  )
}

export { ToggleGroup, ToggleGroupItem }
