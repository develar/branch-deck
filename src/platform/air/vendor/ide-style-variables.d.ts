export type AppStyles = "all" | "neutral" | "none"

export declare const STATUS_STYLE_VARIABLES: readonly string[]
export declare const APP_STYLES: readonly AppStyles[]
export declare const CONTROL_FALLBACKS: Readonly<{
  readonly light: Readonly<Record<string, string>>
  readonly dark: Readonly<Record<string, string>>
}>

export declare function appStyleVariables(variables: Readonly<Record<string, string>>, styles: AppStyles): Record<string, string>
