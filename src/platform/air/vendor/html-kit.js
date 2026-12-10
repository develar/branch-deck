// The style kit of an agent HTML page: the element defaults, the IDE controls kit, the theme aliases of a Visualize
// fragment, and the fix of a page that paints its own background.
//
// The kit writes every rule on the standard MCP Apps style variables (`--color-text-primary`, `--font-sans`, the text
// ramp) and on the Air extension variables (`--air-color-accent`, `--air-control-bg`, `--air-chart-1`). A page runtime
// puts these variables on the document root from `hostContext.styles.variables` and from
// `hostContext["com.jetbrains.air/variables"]`. The `air-html` fence writes them as a root rule of its frame document.
// `ide-style-variables.js` maps the IDE values to the standard variables (`ideStyleVariables`) and to the Air variables
// (`ideAirVariables`). A variable that the host does not send falls back to a fixed value.
//
// Every selector of the kit uses `:where(...)`, so its specificity is zero and any rule of the page overrides it
// without `!important`. The CSS text depends only on the mode, so a theme change in the same mode needs no new text:
// the variables change. Two bundles import this module: the GenUI renderer (`apps/html/wrap.ts` and
// `apps/html/runtime.ts`) and the pages of the `air-html` fence. The fence commits its built pages, so a change here
// needs `npm run build` in `plugins/air/frontend/session/view.gui.html/web-bundle`. `InlineHtmlPagesTest` fails until
// that build runs.
import { CONTROL_FALLBACKS } from "./ide-style-variables.js";

/**
 * The fixed colors of a light page. They are the fallback of a variable that the host does not send, and the named
 * colors of a Visualize fragment (`--blue`, `--red`).
 */
export const LIGHT_PALETTE = Object.freeze({ blue: "#3574f0", orange: "#e66d17", green: "#208a3c", red: "#db3b4b", purple: "#a571e6", yellow: "#c7a100" });
/** The fixed colors of a dark page, with the same names and the same roles as [LIGHT_PALETTE]. */
export const DARK_PALETTE = Object.freeze({ blue: "#548af7", orange: "#f2924e", green: "#57965c", red: "#f75464", purple: "#b189f5", yellow: "#d6ae58" });

/**
 * The page and text colors without a host value. `fitCanvas` writes the same colors as literals, because it reads no
 * name outside its body.
 */
const LIGHT_PAGE = Object.freeze({ background: "#ffffff", foreground: "#1f2023" });
const DARK_PAGE = Object.freeze({ background: "#1e1f22", foreground: "#dfe1e5" });

const SANS = "var(--font-sans, system-ui, sans-serif)";
const MONO = "var(--font-mono, ui-monospace, monospace)";

/**
 * The tooltip of `data-tooltip` in an engine with anchor positioning: a fixed box on its element, 4px above it, or 4px
 * below it when the viewport has no room above. A box wider than the room beside its element stays 4px inside the
 * viewport. The absolute box of the base rule is clipped by the viewport of the frame and by each scrolled container,
 * so the tooltip of a button in the first row of a page showed only its lower edge. `anchor-scope` gives each element
 * its own `--air-tooltip`, so a box never anchors on another element with a tooltip. An engine without these features
 * keeps the absolute box above its element.
 */
const ANCHORED_TOOLTIP = "@supports (position-area:top) and (anchor-scope:all){"
  + ":where([data-tooltip]){anchor-name:--air-tooltip;anchor-scope:--air-tooltip;}"
  + ":where([data-tooltip]:hover,[data-tooltip]:focus-visible)::after{position:fixed;position-anchor:--air-tooltip;position-area:top;inset:auto;transform:none;margin:4px;position-try-fallbacks:flip-block;}"
  + "}";

const SVG_CHECK = "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 12 12'%3E%3Cpath fill='none' stroke='%23000' stroke-width='1.9' stroke-linecap='round' stroke-linejoin='round' d='M2.2 6.2 4.8 8.8 9.8 3.2'/%3E%3C/svg%3E\")";
const SVG_DASH = "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 12 12'%3E%3Cpath fill='none' stroke='%23000' stroke-width='2' stroke-linecap='round' d='M2.8 6h6.4'/%3E%3C/svg%3E\")";
const SVG_CLOSE = "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'%3E%3Cpath fill='%23000' fill-rule='evenodd' d='M11.49 4.49a.5.5 0 0 0-.72-.01L8 7.29 5.23 4.48a.5.5 0 1 0-.71.7L7.3 8l-2.78 2.82a.5.5 0 1 0 .71.7L8 8.71l2.77 2.81a.5.5 0 0 0 .71-.7L8.7 8l2.78-2.82a.5.5 0 0 0 .01-.69Z'/%3E%3C/svg%3E\")";
const SVG_TREE_CHEVRON = "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'%3E%3Cpath fill='none' stroke='%23000' stroke-width='1' stroke-linecap='round' stroke-linejoin='round' d='M6 11.5 9.5 8 6 4.5'/%3E%3C/svg%3E\")";

/** @param {string} strokeEncoded */
function svgSelectChevron(strokeEncoded) {
  return `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'%3E%3Cpath fill='none' stroke='${strokeEncoded}' stroke-width='1' stroke-linecap='round' stroke-linejoin='round' d='M11.5 6.25 8 9.75 4.5 6.25'/%3E%3C/svg%3E")`;
}

/** @param {string} strokeEncoded */
function svgSearchIcon(strokeEncoded) {
  return `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'%3E%3Ccircle cx='7' cy='7' r='4.5' fill='none' stroke='${strokeEncoded}' stroke-width='1'/%3E%3Cpath fill='none' stroke='${strokeEncoded}' stroke-width='1' stroke-linecap='round' d='M10.2 10.2 13.5 13.5'/%3E%3C/svg%3E")`;
}

/** @param {boolean} dark */
function svgBannerInfo(dark) {
  return `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'%3E%3Ccircle cx='8' cy='8' r='7' fill='${dark ? "%23548af7" : "%234682fa"}'/%3E%3Cpath fill='%23fff' d='M7 11a1 1 0 1 0 2 0V8.5a1 1 0 1 0-2 0V11Zm1-7a1 1 0 1 0 0 2 1 1 0 0 0 0-2Z'/%3E%3C/svg%3E")`;
}

/** @param {boolean} dark */
function svgBannerSuccess(dark) {
  return `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'%3E%3Ccircle cx='8' cy='8' r='7' fill='${dark ? "%2357965c" : "%2355a76a"}'/%3E%3Cpath fill='none' stroke='%23fff' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' d='M4.5 8 7 10.5 11.5 6'/%3E%3C/svg%3E")`;
}

/** @param {boolean} dark */
function svgBannerWarning(dark) {
  return `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'%3E%3Cpath fill='${dark ? "%23f2c55c" : "%23ffaf0f"}' d='M1.28 10.86 6.3 1.99a1.95 1.95 0 0 1 3.4 0l5.02 8.87A2.1 2.1 0 0 1 12.9 14H3.1a2.1 2.1 0 0 1-1.82-3.14Z'/%3E%3Cpath fill='${dark ? "%235e4d33" : "%23fff"}' d='M9 5a1 1 0 1 0-2 0v2.5a1 1 0 1 0 2 0V5Zm-1 7a1 1 0 1 0 0-2 1 1 0 0 0 0 2Z'/%3E%3C/svg%3E")`;
}

/** @param {boolean} dark */
function svgBannerError(dark) {
  return `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'%3E%3Ccircle cx='8' cy='8' r='7' fill='${dark ? "%23db5c5c" : "%23e55765"}'/%3E%3Cpath fill='%23fff' d='M9 5a1 1 0 1 0-2 0v2.5a1 1 0 1 0 2 0V5Zm-1 7a1 1 0 1 0 0-2 1 1 0 0 0 0 2Z'/%3E%3C/svg%3E")`;
}

/** @param {boolean} dark @param {boolean} focused */
function svgSliderThumb(dark, focused) {
  const fill = dark ? "%23aeb1b8" : "%23ffffff";
  const border = focused ? (dark ? "%23548af7" : "%233574f0") : (dark ? "%234e5157" : "%239da0a8");
  const d = "M4 2h10l1 1v8l-6 6-6-6V3l1-1Z";
  const halo = focused
    ? `%3Cpath fill='none' stroke='${border}' stroke-opacity='0.45' stroke-width='4' stroke-linejoin='round' d='${d}'/%3E`
    : "";
  return `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 18 20'%3E${halo}%3Cpath fill='${fill}' stroke='${border}' stroke-width='1' stroke-linejoin='round' d='${d}'/%3E%3C/svg%3E")`;
}

/**
 * The series colors of a chart, in series order: blue, orange, green, purple, red, and yellow. A series takes the Air
 * chart color of its hue: series 1 takes `--air-chart-1` (blue), series 2 `--air-chart-3` (orange), series 3
 * `--air-chart-5` (green), and series 4 `--air-chart-4` (purple). The Air extension has no red and no yellow, so series
 * 5 and 6 are always fixed. Each fallback is the fixed color of the same hue.
 *
 * @param {boolean} dark
 * @returns {string[]}
 */
export function seriesColors(dark) {
  const palette = dark ? DARK_PALETTE : LIGHT_PALETTE;
  return [
    `var(--air-chart-1, ${palette.blue})`,
    `var(--air-chart-3, ${palette.orange})`,
    `var(--air-chart-5, ${palette.green})`,
    `var(--air-chart-4, ${palette.purple})`,
    palette.red,
    palette.yellow,
  ];
}

/**
 * The link color: the IDE link color, which the host sends as `--color-text-info`, then the Air accent, then the
 * fixed blue.
 *
 * @param {boolean} dark
 * @returns {string}
 */
export function linkColor(dark) {
  return `var(--color-text-info, var(--air-color-accent, ${(dark ? DARK_PALETTE : LIGHT_PALETTE).blue}))`;
}

/** @param {boolean} dark */
function schemeCss(dark) {
  return `:where(:root){color-scheme:${dark ? "dark" : "light"};}`;
}

/**
 * Visible IDE-styled scrollbars for overflowing frames and inner scroll containers.
 * On macOS, unstyled Chromium overlay scrollbars stay hidden at rest.
 *
 * @param {boolean} dark
 */
function scrollbarRulesCss(dark) {
  const fg = `var(--color-text-primary, ${(dark ? DARK_PAGE : LIGHT_PAGE).foreground})`;
  const thumb = `color-mix(in srgb, ${fg} ${dark ? 24 : 26}%, transparent)`;
  const thumbHover = `color-mix(in srgb, ${fg} ${dark ? 40 : 42}%, transparent)`;
  const thumbActive = `color-mix(in srgb, ${fg} ${dark ? 54 : 56}%, transparent)`;
  return [
    `:where(*)::-webkit-scrollbar{width:10px;height:10px;background:transparent;}`,
    `:where(*)::-webkit-scrollbar-track{background:transparent;}`,
    `:where(*)::-webkit-scrollbar-thumb{background:${thumb};border:2px solid transparent;border-radius:9999px;background-clip:padding-box;min-width:28px;min-height:28px;}`,
    `:where(*)::-webkit-scrollbar-thumb:hover{background:${thumbHover};}`,
    `:where(*)::-webkit-scrollbar-thumb:active{background:${thumbActive};}`,
    `:where(*)::-webkit-scrollbar-corner{background:transparent;}`,
    `:where(*)::-webkit-scrollbar-button{display:none;}`,
  ].join("");
}

/**
 * The element rules of the defaults. Every selector uses `:where(...)`, so any rule of the page wins.
 *
 * @param {boolean} dark
 * @param {boolean} withLink
 */
function elementRulesCss(dark, withLink) {
  const page = dark ? DARK_PAGE : LIGHT_PAGE;
  return [
    `:where(html){color:var(--color-text-primary, ${page.foreground});font-family:${SANS};font-size:var(--font-text-md-size, 13px);line-height:var(--font-text-md-line-height, 1.5);${dark ? "-webkit-font-smoothing:antialiased;" : ""}}`,
    withLink ? `:where(a){color:${linkColor(dark)};}` : "",
    `:where(pre,code,kbd,samp){font-family:${MONO};}`,
    scrollbarRulesCss(dark),
  ].join("");
}

/**
 * The minimal element defaults of a page. Its selectors use `:where(...)`, so any rule of the page wins.
 * `color-scheme` makes scrollbars and unstyled native widgets follow the mode.
 *
 * @param {boolean} dark
 * @returns {string}
 */
export function elementDefaultsCss(dark) {
  return schemeCss(dark) + elementRulesCss(dark, true);
}

/**
 * The theme aliases of the controls kit and of a Visualize fragment, such as `--background`, `--primary`,
 * `--control-bg`, and `--viz-series-1`. An alias with an IDE counterpart reads its standard or Air variable first,
 * then falls back to [CONTROL_FALLBACKS] or a fixed mode value.
 *
 * The kit defines no `--font-sans` and no `--font-mono`: these names are standard variables already, and the host sets
 * them.
 *
 * @param {boolean} dark
 */
function aliasesCss(dark) {
  const palette = dark ? DARK_PALETTE : LIGHT_PALETTE;
  const page = dark ? DARK_PAGE : LIGHT_PAGE;
  const controlFallbacks = dark ? CONTROL_FALLBACKS.dark : CONTROL_FALLBACKS.light;
  /** @param {number} percent */
  const mix = (percent) => `color-mix(in srgb, var(--foreground) ${percent}%, var(--background))`;
  /** @type {Record<string, string>} */
  const variables = {
    "--background": `var(--color-background-primary, ${page.background})`,
    "--foreground": `var(--color-text-primary, ${page.foreground})`,
    "--card": `var(--color-background-secondary, ${mix(4)})`,
    "--card-foreground": "var(--foreground)",
    "--popover": `var(--color-background-secondary, ${mix(6)})`,
    "--popover-foreground": "var(--foreground)",
    "--muted": mix(8),
    "--muted-foreground": `var(--color-text-secondary, ${mix(62)})`,
    "--icon-foreground": dark
      ? "color-mix(in srgb, var(--foreground) 94%, var(--background))"
      : "color-mix(in srgb, var(--foreground) 17%, var(--muted-foreground))",
    "--disabled-foreground": `var(--color-text-disabled, ${mix(42)})`,
    "--border": `var(--color-border-primary, ${mix(16)})`,
    "--radius": "var(--border-radius-md, 4px)",
    "--divider": dark
      ? "color-mix(in srgb, var(--border) 34%, var(--air-color-code-background, var(--background)))"
      : "color-mix(in srgb, var(--border) 36%, var(--background))",
    "--input": `var(--color-border-primary, ${mix(20)})`,
    "--ring": `var(--color-ring-primary, var(--air-color-accent, ${palette.blue}))`,
    "--primary": `var(--air-color-accent, ${palette.blue})`,
    "--primary-foreground": "var(--air-color-accent-foreground, #ffffff)",
    "--primary-hover": `var(--air-color-accent-hover, color-mix(in srgb, var(--primary) 88%, ${dark ? "#ffffff" : "#000000"}))`,
    "--primary-pressed": `var(--air-color-accent-pressed, color-mix(in srgb, var(--primary) 80%, ${dark ? "#ffffff" : "#000000"}))`,
    "--primary-disabled": "var(--air-color-accent-disabled, color-mix(in srgb, var(--primary) 40%, transparent))",
    "--secondary": mix(10),
    "--secondary-foreground": "var(--foreground)",
    "--accent": "color-mix(in srgb, var(--primary) 16%, var(--background))",
    "--accent-foreground": "var(--foreground)",
    "--destructive": `var(--color-text-danger, ${palette.red})`,
    "--danger-ring": "var(--color-ring-danger, var(--destructive))",
    "--control-bg": `var(--air-control-bg, ${controlFallbacks["--air-control-bg"]})`,
    "--button-bg": `var(--air-button-bg, ${controlFallbacks["--air-button-bg"]})`,
    "--button-border": `var(--air-button-border, ${controlFallbacks["--air-button-border"]})`,
    "--action-hover": `var(--air-action-hover-bg, ${controlFallbacks["--air-action-hover-bg"]})`,
    "--action-pressed": `var(--air-action-pressed-bg, ${controlFallbacks["--air-action-pressed-bg"]})`,
    "--selection-bg": `var(--air-selection-bg, ${controlFallbacks["--air-selection-bg"]})`,
    "--selection-fg": `var(--air-selection-fg, ${controlFallbacks["--air-selection-fg"]})`,
    "--selection-inactive-bg": dark
      ? "color-mix(in srgb, var(--foreground) 14%, var(--background))"
      : "color-mix(in srgb, var(--foreground) 9%, var(--background))",
    "--tab-underline": `var(--air-tab-underline, ${controlFallbacks["--air-tab-underline"]})`,
    "--blue": palette.blue,
    "--orange": palette.orange,
    "--green": palette.green,
    "--red": palette.red,
    "--purple": palette.purple,
    "--yellow": palette.yellow,
    "--font-size-base": "var(--font-text-md-size, 13px)",
  };
  seriesColors(dark).forEach((color, index) => {
    variables[`--viz-series-${index + 1}`] = color;
  });
  const body = Object.entries(variables)
    .map(([name, value]) => `${name}:${value};`)
    .join("");
  return `:where(:root){${body}}`;
}

/**
 * The whole IDE UI kit for an agent HTML page: the color scheme, the element defaults, the theme aliases, the native
 * and composite IDE control rules, and the Visualize base classes, in this order.
 *
 * Every rule uses `:where(...)` so any explicit selector of the page wins without `!important`.
 *
 * @param {boolean} dark
 * @returns {string}
 */
export function htmlKitCss(dark) {
  return schemeCss(dark) + elementRulesCss(dark, false) + aliasesCss(dark) + kitRulesCss(dark);
}

/** @param {boolean} dark */
function kitRulesCss(dark) {
  const palette = dark ? DARK_PALETTE : LIGHT_PALETTE;
  const chevronStroke = dark ? "%236f737a" : "%23818594";
  const searchStroke = dark ? "%23ced0d6" : "%236c707e";
  const chevronBg = svgSelectChevron(chevronStroke);
  const searchBg = svgSearchIcon(searchStroke);
  const switchTrackOff = dark
    ? "color-mix(in srgb, var(--foreground) 20%, var(--background))"
    : "color-mix(in srgb, var(--foreground) 27%, var(--background))";
  const switchTrackHover = dark
    ? "color-mix(in srgb, var(--foreground) 28%, var(--background))"
    : "color-mix(in srgb, var(--foreground) 35%, var(--background))";
  const switchDisabledBg = dark
    ? "transparent"
    : "color-mix(in srgb, var(--foreground) 5%, var(--background))";
  const sliderThumb = svgSliderThumb(dark, false);
  const sliderThumbFocus = svgSliderThumb(dark, true);
  const segmentedActiveBg = dark ? "color-mix(in srgb, var(--foreground) 9%, var(--control-bg))" : "var(--control-bg)";
  const bannerBase = dark ? "var(--air-color-code-background, var(--background))" : "var(--control-bg)";
  const bannerMix = dark ? 15 : 8;
  const bannerWarnTone = dark ? "color-mix(in srgb, var(--color-ring-warning, #d69a3a) 50%, #c9720e)" : "#f2a81d";
  const toneBgMix = dark ? 18 : 12;
  const warnFallback = dark ? palette.yellow : "#a46704";
  const checkboxUncheckedBg = dark ? "color-mix(in srgb, var(--foreground) 6%, var(--control-bg))" : "var(--control-bg)";
  const checkboxBorder = "color-mix(in srgb, var(--foreground) 15%, var(--input))";
  const link = linkColor(dark);
  // At the 13px default font size, these steps give 28px, 26px, 24px, 22px, 36px, and 20px, and grow with the IDE zoom.
  const controlMinHeight = "calc(var(--font-size-base) + 15px)";
  const compactMinHeight = "calc(var(--font-size-base) + 13px)";
  const iconButtonMinSize = "calc(var(--font-size-base) + 11px)";
  const toggleRowMinHeight = "calc(var(--font-size-base) + 9px)";
  const tabMinHeight = "calc(var(--font-size-base) + 23px)";
  const chipMinHeight = "calc(var(--font-text-sm-size, 11px) + 9px)";
  const flatChipMinHeight = "calc(var(--font-text-sm-size, 11px) + 6px)";
  const activeSelectedRow = ':is(details.ide-tree>summary[aria-selected="true"],[role="treeitem"][aria-selected="true"],tr[aria-selected="true"],tr.is-selected,.item-row[aria-selected="true"],.item-row.is-selected):not([data-inactive="true"] *)';

  return `
:where(html,body){margin:0;background:transparent;}
:where(body.air-visualize){color:var(--foreground);font-family:${SANS};font-size:var(--font-size-base);line-height:var(--font-text-md-line-height, 1.5);padding:4px 2px;}
*,*::before,*::after{box-sizing:border-box;}
:where(h1,h2,h3,h4){margin:0 0 8px;font-weight:var(--font-weight-semibold, 600);line-height:1.3;}
:where(h1){font-size:var(--font-heading-xl-size, 1.6em);}:where(h2){font-size:var(--font-heading-lg-size, 1.35em);}:where(h3){font-size:var(--font-text-lg-size, 1.15em);}:where(h4){font-size:var(--font-heading-md-size, 1em);}
:where(p){margin:0 0 8px;}
:where(a){color:${link};}
:where(hr){border:0;border-top:1px solid var(--border);margin:12px 0;}
:where(code,pre){font-family:${MONO};font-size:0.92em;}
:where(:not(pre)>code){padding:1px 4px;border-radius:var(--border-radius-sm, 3px);background:color-mix(in srgb, var(--foreground) 8%, transparent);}
:where(pre){background:var(--muted);padding:8px 10px;border-radius:var(--border-radius-lg, 4px);overflow:auto;}

:where(label:has(>input[type="checkbox"]),label:has(>input[type="radio"])){display:inline-flex;align-items:center;gap:8px;min-height:${toggleRowMinHeight};cursor:pointer;user-select:none;line-height:1.3;}
:where(label:has(>input:disabled)){color:var(--disabled-foreground);cursor:default;}

:where(button,input[type="button"],input[type="submit"],input[type="reset"],.btn){display:inline-flex;align-items:center;justify-content:center;gap:6px;min-width:72px;min-height:${controlMinHeight};padding:4px 14px;border:1px solid var(--button-border);border-radius:var(--border-radius-lg, 4px);background:var(--button-bg);color:var(--foreground);font:inherit;font-size:var(--font-size-base);font-weight:var(--font-weight-normal, 400);line-height:1.2;white-space:nowrap;text-decoration:none;vertical-align:middle;cursor:pointer;user-select:none;}
:where(button:not([type="submit"]):not([role="tab"]):not([role="option"]):not(.btn-primary):not(.btn-icon):not(.btn-ghost):not(.btn-link):not(.ide-filter):not(.ide-chip):hover:not(:disabled),input[type="button"]:hover:not(:disabled),input[type="reset"]:hover:not(:disabled),.btn:not(.btn-primary):not(.btn-icon):not(.btn-ghost):not(.btn-link):not(.ide-filter):not(.ide-chip):hover:not(:disabled)){border-color:color-mix(in srgb, var(--foreground) 24%, var(--button-border));}
:where(button:not([type="submit"]):not([role="tab"]):not([role="option"]):not(.btn-primary):not(.btn-icon):not(.btn-ghost):not(.btn-link):not(.ide-filter):not(.ide-chip):active:not(:disabled),input[type="button"]:active:not(:disabled),input[type="reset"]:active:not(:disabled),.btn:not(.btn-primary):not(.btn-icon):not(.btn-ghost):not(.btn-link):not(.ide-filter):not(.ide-chip):active:not(:disabled)){background:color-mix(in srgb, var(--foreground) 7%, var(--button-bg));}

:where(button[type="submit"],input[type="submit"],.btn-primary){background:var(--primary);color:var(--primary-foreground);border-color:var(--primary);font-weight:var(--font-weight-normal, 400);}
:where(button[type="submit"]:hover:not(:disabled),input[type="submit"]:hover:not(:disabled),.btn-primary:hover:not(:disabled)){background:var(--primary-hover);border-color:var(--primary-hover);}
:where(button[type="submit"]:active:not(:disabled),input[type="submit"]:active:not(:disabled),.btn-primary:active:not(:disabled)){background:var(--primary-pressed);border-color:var(--primary-pressed);}

:where(button:disabled,input[type="button"]:disabled,input[type="submit"]:disabled,input[type="reset"]:disabled,.btn:disabled){background:transparent;border-color:var(--color-border-disabled, color-mix(in srgb, var(--border) 55%, transparent));color:var(--disabled-foreground);cursor:default;}

:where(.btn-ghost){min-width:0;background:transparent;border-color:transparent;padding:0 8px;}
:where(.btn-ghost:hover:not(:disabled)){background:var(--action-hover);border-color:transparent;}
:where(.btn-ghost:active:not(:disabled),.btn-ghost[aria-pressed="true"]:not(:disabled),.btn-ghost.is-selected:not(:disabled)){background:var(--action-pressed);border-color:transparent;}
:where(.btn-ghost:disabled){background:transparent;border-color:transparent;color:var(--disabled-foreground);}
:where(.btn-link){display:inline;min-width:0;min-height:0;padding:0;border:0;border-radius:var(--border-radius-sm, 3px);background:transparent;color:${link};font-weight:var(--font-weight-normal, 400);white-space:normal;text-align:left;vertical-align:baseline;}
:where(.btn-link:hover:not(:disabled)){text-decoration:underline;text-underline-offset:2px;}
:where(.btn-link:active:not(:disabled)){opacity:0.8;}
:where(.btn-link:disabled){background:transparent;border-color:transparent;color:var(--disabled-foreground);}
:where(.btn-block){display:flex;width:100%;}

:where(.btn-icon){min-width:${iconButtonMinSize};min-height:${iconButtonMinSize};padding:0;background:transparent;border-color:transparent;border-radius:var(--border-radius-md, 4px);color:var(--icon-foreground);flex-shrink:0;}
:where(button>svg,.btn>svg){width:16px;height:16px;flex-shrink:0;}
:where(.btn-icon:hover:not(:disabled)){background:var(--action-hover);border-color:transparent;}
:where(.btn-icon:active:not(:disabled),.btn-icon[aria-pressed="true"],.btn-icon.is-selected){background:var(--action-pressed);border-color:transparent;}
:where(.btn-icon:disabled){background:transparent;border-color:transparent;color:var(--disabled-foreground);opacity:0.55;}

:where(button[aria-pressed="true"]:not(.btn-primary):not(.btn-icon):not(.btn-ghost):not(.btn-link):not(.segmented button):not(:disabled):not(.ide-filter):not(.ide-chip),.is-selected:not([role="tab"]):not([role="option"]):not([role="treeitem"]):not(tr):not(.item-row):not(.btn-primary):not(.btn-icon):not(.btn-ghost):not(.btn-link):not(.ide-filter):not(.ide-chip):not(:disabled)){background:var(--action-pressed);color:var(--foreground);border-color:color-mix(in srgb, var(--foreground) 24%, var(--button-border));}

:where([role="toolbar"]){display:inline-flex;flex-wrap:wrap;align-items:center;gap:4px;min-width:0;}
:where([role="toolbar"]>hr){width:1px;height:18px;margin:0 4px;border:0;background:color-mix(in srgb, var(--border) 65%, transparent);align-self:center;flex-shrink:0;}
:where([role="toolbar"][aria-orientation="vertical"]){flex-direction:column;flex-wrap:nowrap;align-items:center;gap:2px;}
:where([role="toolbar"][aria-orientation="vertical"]>hr){width:18px;height:1px;margin:4px 0;}
:where(.ide-filter){display:inline-flex;align-items:center;gap:3px;min-width:0;min-height:calc(var(--font-size-base) + 11px);padding:2px 7px;border:0;border-radius:var(--border-radius-md, 4px);background:transparent;color:var(--foreground);font:inherit;font-size:var(--font-size-base);font-weight:var(--font-weight-normal, 400);line-height:1.2;white-space:nowrap;cursor:pointer;}
:where(.ide-filter:hover:not(:disabled)){background:var(--action-hover);border-color:transparent;}
:where(.ide-filter:active:not(:disabled)){background:var(--action-pressed);border-color:transparent;}
:where(.ide-filter[aria-pressed="true"],.ide-filter.is-active){background:var(--action-hover);color:var(--foreground);border-color:transparent;}
:where(.ide-filter:disabled){background:transparent;border-color:transparent;color:var(--disabled-foreground);cursor:default;}
:where(.ide-filter .ide-filter-key){color:var(--muted-foreground);}
:where(.ide-filter>svg){width:16px;height:16px;flex-shrink:0;color:var(--icon-foreground);}

:where(input:not([type="checkbox"]):not([type="radio"]):not([type="range"]):not([type="button"]):not([type="submit"]):not([type="reset"]):not([type="file"]):not([type="color"])){min-height:${controlMinHeight};min-width:0;max-width:100%;padding:3px 8px;font:inherit;font-size:var(--font-size-base);line-height:1.25;color:var(--foreground);background-color:var(--control-bg);border:1px solid var(--input);border-radius:var(--border-radius-md, 4px);vertical-align:middle;}
:where(input::placeholder,textarea::placeholder){color:var(--muted-foreground);opacity:1;}
:where(input[type="search"]){appearance:none;padding:3px 6px 3px 30px;background-image:${searchBg};background-repeat:no-repeat;background-position:8px center;background-size:16px 16px;}
:where(input[type="search"])::-webkit-search-cancel-button{-webkit-appearance:none;appearance:none;width:16px;height:16px;margin-left:2px;background-color:var(--color-text-tertiary, var(--muted-foreground));-webkit-mask:${SVG_CLOSE} center/16px 16px no-repeat;mask:${SVG_CLOSE} center/16px 16px no-repeat;cursor:pointer;}
:where(textarea){min-height:54px;min-width:0;max-width:100%;padding:6px 8px;font:inherit;font-size:var(--font-text-md-size, 13px);line-height:1.3;color:var(--foreground);background-color:var(--control-bg);border:1px solid var(--input);border-radius:var(--border-radius-md, 4px);resize:vertical;}
:where(input:not([type="checkbox"]):not([type="radio"]):not([type="range"]):not([type="button"]):not([type="submit"]):not([type="reset"]):hover:not(:disabled):not(:focus-visible):not([aria-invalid="true"]),textarea:hover:not(:disabled):not(:focus-visible):not([aria-invalid="true"]),select:hover:not(:disabled):not(:focus-visible):not([aria-invalid="true"]),details.ide-select:not([open])>summary:hover){border-color:color-mix(in srgb, var(--foreground) 24%, var(--input));}
:where(input:not([type="checkbox"]):not([type="radio"]):not([type="range"]):not([type="button"]):not([type="submit"]):not([type="reset"]):disabled,textarea:disabled,select:disabled){background-color:color-mix(in srgb, var(--control-bg) 60%, var(--background));border-color:var(--color-border-disabled, color-mix(in srgb, var(--border) 55%, transparent));color:var(--disabled-foreground);cursor:default;}

:where(select){appearance:none;min-height:${controlMinHeight};min-width:0;max-width:100%;padding:3px 28px 3px 8px;font:inherit;font-size:var(--font-size-base);line-height:1.25;color:var(--foreground);background-color:var(--control-bg);background-image:${chevronBg};background-repeat:no-repeat;background-position:right 6px center;background-size:16px 16px;border:1px solid var(--input);border-radius:var(--border-radius-md, 4px);vertical-align:middle;cursor:pointer;}
:where(details.ide-select){position:relative;display:inline-block;min-width:116px;max-width:100%;vertical-align:middle;}
:where(details.ide-select>summary){list-style:none;display:flex;align-items:center;min-height:${controlMinHeight};padding:3px 28px 3px 8px;background-color:var(--control-bg);background-image:${chevronBg};background-repeat:no-repeat;background-position:right 6px center;background-size:16px 16px;color:var(--foreground);border:1px solid var(--input);border-radius:var(--border-radius-md, 4px);font-size:var(--font-size-base);line-height:1.25;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;cursor:pointer;user-select:none;}
:where(details.ide-select>summary)::-webkit-details-marker{display:none;}
:where(details.ide-select[open]>summary){border-color:var(--ring);outline:2px solid var(--ring);outline-offset:-1px;}
:where(details.ide-select>[role="listbox"]){position:absolute;top:calc(100% + 3px);left:0;min-width:100%;z-index:30;padding:4px;background:var(--popover);color:var(--popover-foreground);border:1px solid var(--border);border-radius:var(--border-radius-lg, 6px);box-shadow:var(--shadow-md, 0 4px 12px rgba(0,0,0,0.16));display:flex;flex-direction:column;gap:1px;}
:where(details.ide-select [role="option"]){display:flex;align-items:center;justify-content:flex-start;width:100%;min-width:0;min-height:${compactMinHeight};padding:3px 8px;border:0;border-radius:var(--border-radius-sm, 3px);background:transparent;color:var(--foreground);font-weight:var(--font-weight-normal, 400);text-align:left;cursor:pointer;}
:where(details.ide-select [role="option"]:hover:not(:disabled)){background:var(--action-hover);}
:where(details.ide-select [role="option"][aria-selected="true"]){background:var(--selection-bg);color:var(--selection-fg);}

:where(input[type="checkbox"]:not([role="switch"])){appearance:none;width:16px;height:16px;margin:0;flex-shrink:0;display:inline-grid;place-content:center;background-color:${checkboxUncheckedBg};border:1px solid ${checkboxBorder};border-radius:var(--border-radius-sm, 3px);vertical-align:middle;cursor:pointer;}
:where(input[type="checkbox"]:not([role="switch"]):hover:not(:disabled):not(:checked):not(:indeterminate)){border-color:color-mix(in srgb, var(--foreground) 32%, var(--input));}
:where(input[type="checkbox"]:not([role="switch"]):checked,input[type="checkbox"]:not([role="switch"]):indeterminate){background-color:var(--primary);border-color:var(--primary);}
:where(input[type="checkbox"]:not([role="switch"]):checked)::after{content:"";width:12px;height:12px;background-color:var(--primary-foreground);-webkit-mask:${SVG_CHECK} center/contain no-repeat;mask:${SVG_CHECK} center/contain no-repeat;}
:where(input[type="checkbox"]:not([role="switch"]):indeterminate)::after{content:"";width:12px;height:12px;background-color:var(--primary-foreground);-webkit-mask:${SVG_DASH} center/contain no-repeat;mask:${SVG_DASH} center/contain no-repeat;}
:where(input[type="checkbox"]:not([role="switch"]):disabled){background-color:color-mix(in srgb, var(--foreground) 6%, var(--background));border-color:var(--color-border-disabled, color-mix(in srgb, var(--border) 55%, transparent));cursor:default;}
:where(input[type="checkbox"]:not([role="switch"]):disabled:checked,input[type="checkbox"]:not([role="switch"]):disabled:indeterminate){background-color:color-mix(in srgb, var(--foreground) 10%, var(--background));border-color:var(--color-border-disabled, color-mix(in srgb, var(--border) 55%, transparent));}
:where(input[type="checkbox"]:not([role="switch"]):disabled:checked)::after,:where(input[type="checkbox"]:not([role="switch"]):disabled:indeterminate)::after{background-color:var(--disabled-foreground);}

:where(input[type="radio"]){appearance:none;width:16px;height:16px;margin:0;flex-shrink:0;display:inline-grid;place-content:center;background-color:${checkboxUncheckedBg};border:1px solid ${checkboxBorder};border-radius:var(--border-radius-full, 9999px);vertical-align:middle;cursor:pointer;}
:where(input[type="radio"]:hover:not(:disabled):not(:checked)){border-color:color-mix(in srgb, var(--foreground) 32%, var(--input));}
:where(input[type="radio"]:checked){background-color:var(--primary);border-color:var(--primary);}
:where(input[type="radio"]:checked)::after{content:"";width:6px;height:6px;border-radius:50%;background-color:var(--primary-foreground);}
:where(input[type="radio"]:disabled){background-color:color-mix(in srgb, var(--foreground) 6%, var(--background));border-color:var(--color-border-disabled, color-mix(in srgb, var(--border) 55%, transparent));cursor:default;}
:where(input[type="radio"]:disabled:checked){background-color:color-mix(in srgb, var(--foreground) 10%, var(--background));border-color:var(--color-border-disabled, color-mix(in srgb, var(--border) 55%, transparent));}
:where(input[type="radio"]:disabled:checked)::after{background-color:var(--disabled-foreground);}

:where(input[type="checkbox"][role="switch"]){appearance:none;width:26px;height:16px;margin:0;padding:0;flex-shrink:0;display:inline-flex;align-items:center;background-color:${switchTrackOff};border:1px solid transparent;border-radius:var(--border-radius-full, 9999px);vertical-align:middle;cursor:pointer;}
:where(input[type="checkbox"][role="switch"])::after{content:"";width:8px;height:8px;margin-left:3px;border-radius:50%;border:2px solid #ffffff;background:transparent;}
:where(input[type="checkbox"][role="switch"]:hover:not(:disabled):not(:checked)){background-color:${switchTrackHover};}
:where(input[type="checkbox"][role="switch"]:checked){background-color:var(--primary);border-color:transparent;}
:where(input[type="checkbox"][role="switch"]:checked:hover:not(:disabled)){background-color:var(--primary-hover);}
:where(input[type="checkbox"][role="switch"]:checked)::after{width:10px;height:10px;margin-left:12px;border:0;background-color:var(--primary-foreground);}
:where(input[type="checkbox"][role="switch"]:disabled){background-color:${switchDisabledBg};border-color:var(--color-border-disabled, color-mix(in srgb, var(--border) 55%, transparent));cursor:default;}
:where(input[type="checkbox"][role="switch"]:disabled)::after{border-color:var(--disabled-foreground);background:transparent;}
:where(input[type="checkbox"][role="switch"]:disabled:checked)::after{border:0;background-color:var(--disabled-foreground);}

:where(input[type="range"]){appearance:none;height:22px;margin:0;padding:0;border:0;background:transparent;vertical-align:middle;cursor:pointer;}
:where(input[type="range"])::-webkit-slider-runnable-track{height:4px;border-radius:2px;background:color-mix(in srgb, var(--foreground) 20%, var(--background));}
:where(input[type="range"])::-webkit-slider-thumb{appearance:none;width:18px;height:20px;margin-top:-8px;border:0;border-radius:0;background:${sliderThumb} center/18px 20px no-repeat;box-shadow:none;}
:where(input[type="range"])::-moz-range-track{height:4px;border-radius:2px;background:color-mix(in srgb, var(--foreground) 20%, var(--background));}
:where(input[type="range"])::-moz-range-thumb{width:18px;height:20px;border:0;border-radius:0;background:${sliderThumb} center/18px 20px no-repeat;box-shadow:none;}
:where(input[type="range"]:disabled){cursor:default;opacity:0.5;}

:where(progress){appearance:none;display:inline-block;width:100%;height:4px;border:0;border-radius:var(--border-radius-full, 9999px);background:color-mix(in srgb, var(--foreground) 16%, var(--background));overflow:hidden;vertical-align:middle;}
:where(progress)::-webkit-progress-bar{background:color-mix(in srgb, var(--foreground) 16%, var(--background));border-radius:var(--border-radius-full, 9999px);}
:where(progress)::-webkit-progress-value{background:var(--primary);border-radius:var(--border-radius-full, 9999px);}
:where(progress)::-moz-progress-bar{background:var(--primary);border-radius:var(--border-radius-full, 9999px);}
:where(.progress){height:4px;border-radius:var(--border-radius-full, 9999px);background:color-mix(in srgb, var(--foreground) 16%, var(--background));overflow:hidden;}
:where(.progress>*){height:100%;background:var(--primary);border-radius:var(--border-radius-full, 9999px);}

:where([role="tablist"]){display:flex;flex-wrap:wrap;align-items:stretch;gap:0;border-bottom:1px solid var(--divider);}
:where([role="tab"]){position:relative;min-width:0;min-height:${tabMinHeight};padding:0 13px 2px;border:0;border-radius:0;background:transparent;color:var(--foreground);font-weight:var(--font-weight-normal, 400);cursor:pointer;}
:where([role="tab"]:hover:not(:disabled)){color:var(--foreground);background:color-mix(in srgb, var(--foreground) 6%, transparent);}
:where([role="tab"][aria-selected="true"]){color:var(--foreground);background:transparent;}
:where([role="tab"][aria-selected="true"])::after{content:"";position:absolute;left:0;right:0;bottom:0;height:3px;border-radius:3px;background:var(--tab-underline);}
:where([role="tab"]:disabled){color:var(--disabled-foreground);background:transparent;cursor:default;}

:where(.segmented){display:inline-flex;flex-wrap:wrap;align-items:center;border:1px solid var(--button-border);border-radius:var(--border-radius-lg, 4px);background:transparent;padding:0;}
:where(.segmented button){min-width:0;min-height:${compactMinHeight};padding:3px 12px;border:1px solid transparent;border-radius:calc(var(--border-radius-lg, 4px) - 1px);background:transparent;color:var(--foreground);font-weight:var(--font-weight-normal, 400);}
:where(.segmented button:hover:not(:disabled):not([aria-pressed="true"]):not([aria-selected="true"])){background:var(--action-hover);}
:where(.segmented button[aria-pressed="true"],.segmented button[aria-selected="true"]){min-height:${controlMinHeight};margin:-1px;background:${segmentedActiveBg};border-color:color-mix(in srgb, var(--foreground) 20%, var(--button-border));border-radius:var(--border-radius-lg, 4px);color:var(--foreground);font-weight:var(--font-weight-medium, 500);z-index:1;}
:where(.segmented button:disabled){color:var(--disabled-foreground);border-color:transparent;background:transparent;}
:where(.nav-pills){display:flex;flex-wrap:wrap;gap:4px;}
:where(.nav-pills .nav-link){padding:4px 10px;border-radius:var(--border-radius-lg, 4px);color:var(--foreground);text-decoration:none;}
:where(.nav-pills .nav-link.active){background:var(--muted);}
:where(.ide-header){display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:4px 8px;min-width:0;min-height:${tabMinHeight};padding:0 6px 0 0;border-bottom:1px solid var(--divider);flex-shrink:0;}
:where(.ide-header [role="tablist"]){align-self:stretch;border-bottom:0;}
:where(.ide-bar){display:flex;flex-wrap:wrap;align-items:center;gap:4px 6px;min-width:0;min-height:calc(var(--font-size-base) + 17px);padding:4px 8px;border-bottom:1px solid var(--divider);flex-shrink:0;}

:where(table){border-collapse:collapse;width:100%;font-size:var(--font-text-md-size, 13px);}
:where(th,td){text-align:left;padding:4px 8px;line-height:1.35;vertical-align:top;border-bottom:1px solid color-mix(in srgb, var(--border) 55%, transparent);color:var(--foreground);}
:where(th){font-weight:var(--font-weight-semibold, 600);vertical-align:middle;border-bottom-color:var(--border);background:color-mix(in srgb, var(--foreground) 3%, transparent);}
:where(tbody tr:last-child td){border-bottom:0;}
:where(table a){text-decoration:none;}
:where(table a:hover){text-decoration:underline;text-underline-offset:2px;}
:where(tbody tr:hover){background:color-mix(in srgb, var(--foreground) 4%, transparent);}
:where(tr[aria-selected="true"],tr.is-selected){background:var(--selection-bg);color:var(--selection-fg);}
:where(tr[aria-selected="true"] td,tr.is-selected td){color:var(--selection-fg);border-bottom-color:transparent;}
:where(table[data-inactive="true"] tr[aria-selected="true"],table[data-inactive="true"] tr.is-selected){background:var(--selection-inactive-bg);color:var(--foreground);}
:where(table[data-inactive="true"] tr[aria-selected="true"] td,table[data-inactive="true"] tr.is-selected td){color:var(--foreground);}
:where(table.table-compact th){height:calc(var(--font-size-base) + 11px);padding:0 8px;font-size:var(--font-text-sm-size, 11px);font-weight:var(--font-weight-normal, 400);color:var(--muted-foreground);background:transparent;border-bottom:1px solid var(--divider);line-height:1.25;}
:where(table.table-compact td){padding:0 8px;height:calc(var(--font-size-base) + 11px);vertical-align:middle;border-bottom:0;line-height:1.25;}
:where(.table-responsive){overflow-x:auto;max-width:100%;}

:where(details:not(.ide-select)>summary){list-style:none;display:inline-flex;align-items:center;gap:2px;min-height:calc(var(--font-size-base) + 6px);padding:1px 4px;border-radius:var(--border-radius-md, 4px);color:var(--foreground);cursor:pointer;user-select:none;}
:where(details:not(.ide-select)>summary)::-webkit-details-marker{display:none;}
:where(details:not(.ide-select)>summary)::before{content:"";width:16px;height:16px;flex-shrink:0;background-color:var(--muted-foreground);-webkit-mask:${SVG_TREE_CHEVRON} center/16px 16px no-repeat;mask:${SVG_TREE_CHEVRON} center/16px 16px no-repeat;transition:transform 120ms ease;}
:where(details[open]:not(.ide-select)>summary)::before{transform:rotate(90deg);}
:where(details:not(.ide-select)>summary:hover,[role="treeitem"]:hover){background:var(--action-hover);}
:where(details.ide-tree){min-width:0;}
:where(details.ide-tree>summary){display:flex;min-height:calc(var(--font-size-base) + 11px);padding:0 6px 0 2px;gap:6px;border-radius:6px;line-height:1.25;}
:where(details.ide-tree>:not(summary)){padding-left:0;}
:where([role="treeitem"]){display:flex;align-items:center;gap:4px;min-height:calc(var(--font-size-base) + 11px);padding:0 6px 0 4px;border-radius:6px;color:var(--foreground);line-height:1.25;cursor:pointer;user-select:none;}
:where(details.ide-tree>summary>input[type="checkbox"],[role="treeitem"]>input[type="checkbox"]){margin-inline-end:2px;}
:where([role="tree"]:has(details.ide-tree)>[role="treeitem"]){padding-left:24px;}
:where(details.ide-tree [role="treeitem"]){padding-left:42px;}
:where(details.ide-tree details.ide-tree>summary){padding-left:21px;}
:where(details.ide-tree details.ide-tree [role="treeitem"]){padding-left:61px;}
:where(details.ide-tree details.ide-tree details.ide-tree>summary){padding-left:40px;}
:where(details.ide-tree details.ide-tree details.ide-tree [role="treeitem"]){padding-left:80px;}
:where(details.ide-tree>summary>svg,[role="treeitem"]>svg){width:16px;height:16px;flex-shrink:0;color:var(--icon-foreground);}
:where([role="treeitem"][aria-selected="true"],details.ide-tree>summary[aria-selected="true"]){background:var(--selection-bg);color:var(--selection-fg);}
:where([data-inactive="true"] [role="treeitem"][aria-selected="true"],[data-inactive="true"] details.ide-tree>summary[aria-selected="true"],[data-inactive="true"] [role="option"][aria-selected="true"]){background:var(--selection-inactive-bg);color:var(--foreground);}

:where(.banner){--banner-tone:var(--color-ring-info, ${palette.blue});display:grid;grid-template-columns:16px minmax(0,1fr);align-items:start;column-gap:8px;row-gap:6px;padding:10px 12px;border-radius:var(--border-radius-xl, 8px);border:1px solid color-mix(in srgb, var(--banner-tone) 32%, ${bannerBase});background:color-mix(in srgb, var(--banner-tone) ${bannerMix}%, ${bannerBase});color:var(--foreground);line-height:1.4;}
:where(.banner:has(>button,>a)){grid-template-columns:16px minmax(0,1fr) auto;}
:where(.banner)::before{content:"";grid-column:1;grid-row:1;width:16px;height:16px;margin-top:max(0px,calc((1.4em - 16px) / 2));background:${svgBannerInfo(dark)} center/16px 16px no-repeat;}
:where(.banner>*){grid-column:2;min-width:0;overflow-wrap:break-word;}
:where(.banner>button,.banner>a){grid-column:3;align-self:center;justify-self:start;}
:where(.banner-info){--banner-tone:var(--color-ring-info, ${palette.blue});}
:where(.banner-success){--banner-tone:var(--color-ring-success, ${palette.green});}
:where(.banner-success)::before{background-image:${svgBannerSuccess(dark)};}
:where(.banner-warning){--banner-tone:${bannerWarnTone};background:color-mix(in srgb, var(--banner-tone) ${dark ? 20 : 9}%, ${bannerBase});border-color:color-mix(in srgb, var(--banner-tone) ${dark ? 40 : 48}%, ${bannerBase});}
:where(.banner-warning)::before{background-image:${svgBannerWarning(dark)};}
:where(.banner-error,.banner-danger){--banner-tone:var(--color-ring-danger, ${palette.red});}
:where(.banner-error,.banner-danger)::before{background-image:${svgBannerError(dark)};}
:where(.banner-actions){grid-column:2 / -1;display:flex;flex-wrap:wrap;align-items:center;gap:12px;}
:where(.banner .btn-ghost){min-height:${chipMinHeight};padding:1px 4px;color:${link};font-weight:var(--font-weight-medium, 500);}
:where(.banner-actions .btn-ghost){min-height:auto;padding:0;font-weight:var(--font-weight-normal, 400);}

:where(.badge){display:inline-flex;align-items:center;justify-content:center;gap:4px;min-width:calc(var(--font-text-sm-size, 11px) + 11px);min-height:${chipMinHeight};padding:2px 7px;border-radius:var(--border-radius-full, 9999px);border:1px solid var(--border);background:var(--control-bg);color:var(--foreground);font-size:var(--font-text-sm-size, 11px);font-weight:var(--font-weight-medium, 500);line-height:1.2;white-space:nowrap;}
:where(.badge-info){background:var(--color-background-info, color-mix(in srgb, ${palette.blue} ${toneBgMix}%, transparent));border-color:var(--color-border-info, color-mix(in srgb, ${palette.blue} 25%, transparent));color:var(--color-text-info, ${palette.blue});}
:where(.badge-success){background:var(--color-background-success, color-mix(in srgb, ${palette.green} ${toneBgMix}%, transparent));border-color:var(--color-border-success, color-mix(in srgb, ${palette.green} 25%, transparent));color:var(--color-text-success, ${palette.green});}
:where(.badge-warning){background:var(--color-background-warning, color-mix(in srgb, ${warnFallback} ${dark ? 18 : 14}%, transparent));border-color:var(--color-border-warning, color-mix(in srgb, ${warnFallback} 28%, transparent));color:var(--color-text-warning, ${warnFallback});}
:where(.badge-error,.badge-danger){background:var(--color-background-danger, color-mix(in srgb, ${palette.red} ${toneBgMix}%, transparent));border-color:var(--color-border-danger, color-mix(in srgb, ${palette.red} 25%, transparent));color:var(--color-text-danger, ${palette.red});}
:where(.ide-chip){display:inline-flex;align-items:center;gap:4px;min-width:0;min-height:${flatChipMinHeight};padding:1px 6px;border:0;border-radius:var(--border-radius-sm, 3px);background:color-mix(in srgb, var(--foreground) 8%, transparent);color:var(--foreground);font:inherit;font-size:var(--font-text-sm-size, 11px);font-weight:var(--font-weight-normal, 400);line-height:1.2;white-space:nowrap;flex-shrink:0;}
:where(.ide-chip:has(>.ide-chip-stripe)){padding-left:4px;}
:where(.ide-chip-stripe){width:4px;height:9px;border-radius:1px;flex-shrink:0;background:currentColor;}
:where(.ide-chip-info){background:var(--color-background-info, color-mix(in srgb, ${palette.blue} ${toneBgMix}%, transparent));color:var(--color-text-info, ${palette.blue});}
:where(.ide-chip-success){background:var(--color-background-success, color-mix(in srgb, ${palette.green} ${toneBgMix}%, transparent));color:var(--color-text-success, ${palette.green});}
:where(.ide-chip-warning){background:var(--color-background-warning, color-mix(in srgb, ${warnFallback} ${dark ? 18 : 14}%, transparent));color:var(--color-text-warning, ${warnFallback});}
:where(.ide-chip-error,.ide-chip-danger){background:var(--color-background-danger, color-mix(in srgb, ${palette.red} ${toneBgMix}%, transparent));color:var(--color-text-danger, ${palette.red});}
:where(button.ide-chip,a.ide-chip){cursor:pointer;text-decoration:none;}
:where(button.ide-chip:hover:not(:disabled),a.ide-chip:hover){background:color-mix(in srgb, currentColor 16%, transparent);}
:where(button.ide-chip:active:not(:disabled),button.ide-chip[aria-pressed="true"]:not(:disabled)){background:color-mix(in srgb, currentColor 22%, transparent);}
:where(button.ide-chip:disabled){background:transparent;color:var(--disabled-foreground);cursor:default;}
:where(kbd){display:inline-flex;align-items:center;justify-content:center;min-width:${chipMinHeight};min-height:${chipMinHeight};padding:2px 5px;border-radius:var(--border-radius-sm, 3px);border:1px solid var(--border);box-shadow:inset 0 -1px 0 var(--border);background:var(--control-bg);color:var(--foreground);font-family:${SANS};font-size:var(--font-text-sm-size, 11px);font-weight:var(--font-weight-medium, 500);line-height:1.2;}

:where(button:focus-visible,input:focus-visible,select:focus-visible,textarea:focus-visible,summary:focus-visible,[role="treeitem"]:focus-visible){outline:2px solid var(--ring);outline-offset:-1px;border-color:var(--ring);}
:where([role="tab"]:focus-visible){outline:none;border-color:transparent;background:color-mix(in srgb, var(--ring) 15%, transparent);}
:where(button[type="submit"]:focus-visible,input[type="submit"]:focus-visible,.btn-primary:focus-visible,input[type="checkbox"]:focus-visible,input[type="radio"]:focus-visible){outline:2px solid var(--ring);outline-offset:1px;}
:where(input[type="range"]:focus-visible){outline:none;}
:where(input[type="range"]:focus-visible)::-webkit-slider-thumb{background-image:${sliderThumbFocus};}
:where(input[type="range"]:focus-visible)::-moz-range-thumb{background-image:${sliderThumbFocus};}

:where(input[aria-invalid="true"],select[aria-invalid="true"],textarea[aria-invalid="true"]){border-color:var(--danger-ring);}
:where(input[aria-invalid="true"]:focus-visible,select[aria-invalid="true"]:focus-visible,textarea[aria-invalid="true"]:focus-visible){border-color:var(--danger-ring);outline-color:var(--danger-ring);}
:where(input[type="checkbox"][aria-invalid="true"],input[type="radio"][aria-invalid="true"]){border-color:var(--danger-ring);}
:where(input[type="checkbox"][aria-invalid="true"]:focus-visible,input[type="radio"][aria-invalid="true"]:focus-visible){outline-color:var(--danger-ring);}

:where(.item-list){display:flex;flex-direction:column;border:1px solid var(--border);border-radius:var(--border-radius-lg, 4px);overflow:hidden;}
:where(.item-row){display:flex;flex-direction:column;gap:3px;padding:7px 10px;border-bottom:1px solid color-mix(in srgb, var(--border) 55%, transparent);color:var(--foreground);min-width:0;}
:where(.item-row:last-child){border-bottom:0;}
:where(.item-row:hover){background:color-mix(in srgb, var(--foreground) 4%, transparent);}
:where(.item-row[aria-selected="true"],.item-row.is-selected){background:var(--selection-bg);color:var(--selection-fg);border-bottom-color:transparent;}
:where(.item-meta){display:flex;flex-wrap:wrap;align-items:center;gap:4px 8px;min-width:0;font-size:var(--font-text-sm-size, 0.85em);color:var(--muted-foreground);}
:where(.item-row[aria-selected="true"] .item-meta,.item-row.is-selected .item-meta){color:var(--selection-fg);opacity:0.85;}
:where(.card){background:var(--card);color:var(--card-foreground);border:1px solid var(--border);border-radius:var(--border-radius-xl, 8px);padding:12px 14px;}
:where(.viz-grid){display:grid;grid-template-columns:repeat(auto-fit,minmax(160px,1fr));gap:12px;}
:where(.viz-row){display:flex;flex-wrap:wrap;align-items:center;gap:8px 12px;}
:where(.viz-stat){display:flex;flex-direction:column;gap:2px;}
:where(.viz-stat-value){font-size:1.5em;font-weight:var(--font-weight-medium, 500);}
:where(.text-small){font-size:var(--font-text-sm-size, 0.85em);}
:where(.text-muted){color:var(--muted-foreground);}
:where(.truncate){display:block;min-width:0;max-width:100%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;}
:where(.tabular-nums){font-variant-numeric:tabular-nums;}
:where(.cursor-interaction){cursor:pointer;}
:where(.viz-dotted-background){background-image:radial-gradient(var(--border) 1px,transparent 1px);background-size:12px 12px;}
:where(svg){color:currentColor;}
:where([data-lucide]){display:inline-block;width:16px;height:16px;}
:where(.ide-row-actions){margin-left:auto;display:inline-flex;align-items:center;gap:2px;flex-shrink:0;}
:where(.ide-row-actions .btn-icon){min-width:${toggleRowMinHeight};min-height:${toggleRowMinHeight};opacity:0.6;}
:where(:is(details.ide-tree>summary,[role="treeitem"],tr,.item-row):is(:hover,:focus-within,[aria-selected="true"],.is-selected) .ide-row-actions .btn-icon:not(:disabled)){opacity:1;}
:where(details.ide-tree>summary[aria-selected="true"]:not([data-inactive="true"] *))::before{background-color:var(--selection-fg);}
:where(:is(details.ide-tree>summary,[role="treeitem"])[aria-selected="true"]:not([data-inactive="true"] *)>svg){color:var(--selection-fg);}
:where(${activeSelectedRow} .text-muted){color:var(--selection-fg);opacity:0.85;}
:where(${activeSelectedRow} .btn-icon){color:var(--selection-fg);}
:where(${activeSelectedRow} .btn-icon:hover:not(:disabled)){background:color-mix(in srgb, var(--selection-fg) 16%, transparent);}
:where(${activeSelectedRow} .btn-icon:active:not(:disabled),${activeSelectedRow} .btn-icon[aria-pressed="true"],${activeSelectedRow} .btn-icon.is-selected){background:color-mix(in srgb, var(--selection-fg) 24%, transparent);}
:where(${activeSelectedRow} .badge){background:color-mix(in srgb, var(--selection-fg) 14%, transparent);border-color:color-mix(in srgb, var(--selection-fg) 28%, transparent);color:var(--selection-fg);}
:where(${activeSelectedRow} .ide-chip){background:color-mix(in srgb, var(--selection-fg) 14%, transparent);color:var(--selection-fg);}
:where(${activeSelectedRow} :is(button.ide-chip:hover:not(:disabled),a.ide-chip:hover)){background:color-mix(in srgb, var(--selection-fg) 22%, transparent);}
:where(${activeSelectedRow} :is(button.ide-chip:active:not(:disabled),button.ide-chip[aria-pressed="true"]:not(:disabled))){background:color-mix(in srgb, var(--selection-fg) 28%, transparent);}
:where(${activeSelectedRow} :is(.btn-icon,button.ide-chip,a.ide-chip):focus-visible){outline-color:var(--selection-fg);border-color:var(--selection-fg);}
:where([data-tooltip]){position:relative;}
:where([data-tooltip]:hover,[data-tooltip]:focus-visible)::after{content:attr(data-tooltip);position:absolute;left:50%;bottom:calc(100% + 4px);transform:translateX(-50%);white-space:nowrap;background:var(--popover);color:var(--popover-foreground);border:1px solid var(--border);box-shadow:var(--shadow-sm);border-radius:var(--border-radius-md, 4px);padding:3px 7px;font-size:var(--font-text-sm-size, 11px);line-height:1.3;pointer-events:none;z-index:40;}
${ANCHORED_TOOLTIP}
:where([hidden]:not([hidden="until-found" i])){display:none;}
`;
}

/**
 * Fits the canvas of a page to its own background. A page runtime calls it when the document is ready, at `load`, and
 * after a theme change.
 *
 * A page that paints its own background keeps the browser defaults of that background: its color scheme, and its text
 * color where it sets none. Form controls then draw their text in the right color. A page without its own background
 * gets the host theme. When the host is dark and such a page sets a dark text color, the function gives it a light
 * canvas, so a report that was written for a light page stays readable. The mirror case holds for a light host.
 *
 * The function writes only inline styles of the root. Before it writes a property, it keeps the inline value and the
 * priority that the page gave that property in `data-air-canvas` of the root. Each call first undoes the earlier call:
 * it gives each property its kept value and priority back, and it removes a property only when the page had no value
 * for it. When the page changed a property after the earlier call, the property keeps the value of the page. So a call
 * at `load` and a call after a theme change start from the styles of the page.
 *
 * The function reads no name outside its body, so a host can also put its source text, `String(fitCanvas)`, into a
 * script of a sandboxed document.
 *
 * @param {Document} document the document of the page
 * @param {boolean} hostDark whether the host theme is dark
 * @returns {void}
 */
export function fitCanvas(document, hostDark) {
  const view = document.defaultView;
  const root = document.documentElement;
  const body = document.body;
  if (view === null || body === null) {
    return;
  }
  const kept = root.dataset["airCanvas"];
  if (kept !== undefined) {
    delete root.dataset["airCanvas"];
    // The page can write the attribute too, so a value that is not a plain object of the written shape is ignored.
    /** @type {unknown} */
    let parsed = null;
    try {
      parsed = JSON.parse(kept);
    } catch {
      parsed = null;
    }
    const entries = typeof parsed === "object" && parsed !== null && !Array.isArray(parsed) ? Object.entries(parsed) : [];
    for (const [name, entry] of entries) {
      if (typeof entry !== "object" || entry === null || typeof entry.written !== "string" || root.style.getPropertyValue(name) !== entry.written) {
        continue;
      }
      const value = typeof entry.value === "string" ? entry.value : "";
      if (value === "") {
        root.style.removeProperty(name);
      } else {
        root.style.setProperty(name, value, typeof entry.priority === "string" ? entry.priority : "");
      }
    }
  }
  /** @param {string} color a computed color, `rgb(r, g, b)` or `rgba(r, g, b, a)` */
  const luma = (color) => {
    const match = /rgba?\((\d+),\s*(\d+),\s*(\d+)(?:,\s*([\d.]+))?\)/.exec(color);
    if (match === null || (match[4] !== undefined && parseFloat(match[4]) === 0)) {
      return null;
    }
    return 0.299 * Number(match[1]) + 0.587 * Number(match[2]) + 0.114 * Number(match[3]);
  };
  /** @param {Record<string, string>} styles the inline styles of the root, by the property name */
  const fit = (styles) => {
    /** @type {Record<string, {value: string, priority: string, written: string}>} */
    const entries = {};
    for (const [name, value] of Object.entries(styles)) {
      const page = { value: root.style.getPropertyValue(name), priority: root.style.getPropertyPriority(name) };
      root.style.setProperty(name, value);
      entries[name] = { ...page, written: root.style.getPropertyValue(name) };
    }
    root.dataset["airCanvas"] = JSON.stringify(entries);
  };
  const own = luma(view.getComputedStyle(body).backgroundColor) ?? luma(view.getComputedStyle(root).backgroundColor);
  if (own !== null) {
    const dark = own < 128;
    fit(dark === hostDark ? { "color-scheme": dark ? "dark" : "light" } : { "color-scheme": dark ? "dark" : "light", color: dark ? "#dfe1e5" : "#1f2023" });
    return;
  }
  const text = luma(view.getComputedStyle(body).color);
  if (text === null) {
    return;
  }
  if (hostDark && text < 128) {
    fit({ "color-scheme": "light", "background-color": "#ffffff" });
  } else if (!hostDark && text >= 128) {
    fit({ "color-scheme": "dark", "background-color": "#1e1f22" });
  }
}
