// local customisation: the focus is the `bd-focus` token of src/index.css, an outline (no ring, no `border-ring`)
// local customisation: base weight `font-normal` (was `font-medium`), `primary | success | warning | info` variants, and
// `ide-chip` from `html-kit.js`; its radius and padding are tokens of the look (`--bd-chip-*`, src/index.css, "Looks"):
// a pill in the classic look, the flat 3px chip in the IDE look; the variants without a background of their own show the
// tint of `ide-chip` in the IDE look only (`not-ide:bg-transparent`)
import { mergeProps } from "@base-ui/react/merge-props"
import { useRender } from "@base-ui/react/use-render"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "cn"

const badgeVariants = cva(
  "ide-chip group/badge inline-flex h-5 w-fit shrink-0 items-center justify-center gap-1 overflow-hidden rounded-(--bd-chip-radius) border border-transparent px-(--bd-chip-x) py-0.5 text-xs font-normal whitespace-nowrap transition-all focus-visible:bd-focus has-data-[icon=inline-end]:pr-1.5 has-data-[icon=inline-start]:pl-1.5 aria-invalid:border-destructive aria-invalid:ring-destructive/20 dark:aria-invalid:ring-destructive/40 [&>svg]:pointer-events-none [&>svg]:size-3!",
  {
    variants: {
      variant: {
        default: "bg-primary text-primary-foreground [a]:hover:bg-primary/80",
        secondary: "bg-secondary text-secondary-foreground [a]:hover:bg-secondary/80",
        destructive: "bg-destructive/10 text-destructive dark:bg-destructive/20 [a]:hover:bg-destructive/20",
        outline: "border-border text-foreground not-ide:bg-transparent [a]:hover:bg-muted [a]:hover:text-muted-foreground",
        ghost: "not-ide:bg-transparent hover:bg-muted hover:text-muted-foreground dark:hover:bg-muted/50",
        link: "text-primary underline-offset-4 not-ide:bg-transparent hover:underline",
        // subtle semantic variants: tinted background + coloured text
        primary: "bg-primary/10 text-primary [a]:hover:bg-primary/20",
        success: "bg-success/10 text-success [a]:hover:bg-success/20",
        warning: "bg-warning/10 text-warning [a]:hover:bg-warning/20",
        info: "bg-info/10 text-info [a]:hover:bg-info/20",
      },
    },
    defaultVariants: {
      variant: "default",
    },
  },
)

function Badge({ className, variant = "default", render, ...props }: useRender.ComponentProps<"span"> & VariantProps<typeof badgeVariants>) {
  return useRender({
    defaultTagName: "span",
    props: mergeProps<"span">(
      {
        className: cn(badgeVariants({ variant }), className),
      },
      props,
    ),
    render,
    state: {
      slot: "badge",
      variant,
    },
  })
}

export { Badge, badgeVariants }
