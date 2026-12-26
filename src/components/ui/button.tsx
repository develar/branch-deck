// local customisation: the focus is the `bd-focus` token of src/index.css, an outline (no ring, no `border-ring`)
// local customisation: `font-normal` on the `outline` and `ghost` variants; button surfaces and hover/pressed states read
// the `html-kit.js` control tokens (`--button-bg`, `--button-border`, `--action-hover`, `--action-pressed`, `--primary-hover`),
// which the look sets (src/index.css, "Looks"); the hover and the press of `outline` and `secondary` are tokens of the look
// (`outline-hover`, `secondary-hover`): solid in the classic look, so an outline button stays a field on the canvas
// local customisation: a disabled button kept focusable (`focusableWhenDisabled`: `aria-disabled`, no `disabled`, so its
// tooltip opens) is dimmed unless it is busy (`aria-busy`: its spinner says it); it takes no hover and no press by the
// `hover` and `active` variants of src/index.css. Its keys but Enter and Space reach the handlers around it: Base UI
// cancelled them all, which patches/@base-ui__react@1.10.0.patch changes, not this file
import { Button as ButtonPrimitive } from "@base-ui/react/button"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "cn"

const buttonVariants = cva(
  "group/button inline-flex shrink-0 items-center justify-center rounded-2xl border border-transparent bg-clip-padding text-sm font-medium whitespace-nowrap transition-all outline-none select-none focus-visible:bd-focus active:not-aria-[haspopup]:translate-y-px disabled:pointer-events-none disabled:opacity-50 aria-disabled:not-aria-busy:opacity-50 aria-invalid:border-destructive aria-invalid:ring-3 aria-invalid:ring-destructive/20 dark:aria-invalid:border-destructive/50 dark:aria-invalid:ring-destructive/40 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
  {
    variants: {
      variant: {
        default: "bg-primary text-primary-foreground hover:bg-primary-hover active:bg-primary-pressed",
        outline:
          "border-button-border bg-button-bg font-normal hover:bg-outline-hover hover:text-foreground active:bg-outline-pressed aria-expanded:bg-outline-hover aria-expanded:text-foreground",
        secondary: "bg-secondary text-secondary-foreground hover:bg-secondary-hover active:bg-secondary-pressed aria-expanded:bg-secondary aria-expanded:text-secondary-foreground",
        ghost: "font-normal hover:bg-action-hover hover:text-foreground active:bg-action-pressed aria-expanded:bg-action-hover aria-expanded:text-foreground",
        destructive: "bg-destructive/10 text-destructive hover:bg-destructive/20 dark:bg-destructive/20 dark:hover:bg-destructive/30",
        link: "text-primary underline-offset-4 hover:underline",
      },
      size: {
        default: "h-8 gap-1.5 px-3 has-data-[icon=inline-end]:pr-2.5 has-data-[icon=inline-start]:pl-2.5",
        xs: "h-6 gap-1 px-2.5 text-xs has-data-[icon=inline-end]:pr-2 has-data-[icon=inline-start]:pl-2 [&_svg:not([class*='size-'])]:size-3",
        sm: "h-7 gap-1 px-3 has-data-[icon=inline-end]:pr-2 has-data-[icon=inline-start]:pl-2",
        lg: "h-9 gap-1.5 px-4 has-data-[icon=inline-end]:pr-3 has-data-[icon=inline-start]:pl-3",
        icon: "size-8",
        "icon-xs": "size-6 [&_svg:not([class*='size-'])]:size-3",
        "icon-sm": "size-7",
        "icon-lg": "size-9",
      },
    },
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  },
)

function Button({ className, variant = "default", size = "default", ...props }: ButtonPrimitive.Props & VariantProps<typeof buttonVariants>) {
  return <ButtonPrimitive data-slot="button" className={cn(buttonVariants({ variant, size, className }))} {...props} />
}

export { Button, buttonVariants }
