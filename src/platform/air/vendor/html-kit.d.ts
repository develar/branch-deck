export interface HtmlKitPalette {
  readonly blue: string
  readonly orange: string
  readonly green: string
  readonly red: string
  readonly purple: string
  readonly yellow: string
}

export declare const LIGHT_PALETTE: Readonly<HtmlKitPalette>
export declare const DARK_PALETTE: Readonly<HtmlKitPalette>

export declare function seriesColors(dark: boolean): string[]
export declare function linkColor(dark: boolean): string
export declare function elementDefaultsCss(dark: boolean): string
export declare function htmlKitCss(dark: boolean): string
export declare function fitCanvas(document: Document, hostDark: boolean): void
