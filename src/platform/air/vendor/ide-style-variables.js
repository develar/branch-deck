// The style variables of the IDE theme: the one mapping of the IDE values to the standard MCP Apps variables of
// `hostContext.styles`, and to the Air extension variables (`--air-*`).
//
// The host page of an app view uses it as it is, because an app view always has the IDE theme. The GenUI renderer
// imports it too (`web-bundle/src/host/style-variables.ts`), with its preset mapping beside it. The `air-html` fence of
// the Session View imports it for the variables of its frames, and it commits its built pages, so a change here needs
// `npm run build` there too. `InlineHtmlPagesTest` fails until that build runs. The module is plain JavaScript with
// no import, so the page entry of `air-ide` serves it with no build.

/** The IDE UI font size at the default zoom. */
export const DEFAULT_FONT_SIZE = 13;
/** The smallest text size of the ramp. A smaller size is not legible in the IDE. */
const MIN_FONT_SIZE = 10;
const BODY_FALLBACK = "system-ui, sans-serif";
const CODE_FALLBACK = "ui-monospace, monospace";

/**
 * The fonts that the renderer archive carries. JCEF and the system browser do not see the fonts of the JetBrains
 * Runtime. Every stack names the bundled font after its first family, so a family that the OS lacks falls back to it.
 */
export const BUNDLED_BODY_FAMILY = "Inter Variable";
export const BUNDLED_CODE_FAMILY = "JetBrains Mono Variable";

/**
 * The size and the line height of each text and heading step, as a ratio of the `md` size. These are the values of
 * `examples/basic-host/src/host-styles.ts` of ext-apps 2.0.3, where `md` is `1rem`.
 */
const REFERENCE_RAMP = {
  text: { xs: [0.75, "1.4"], sm: [0.875, "1.4"], md: [1, "1.5"], lg: [1.125, "1.5"] },
  heading: { xs: [0.75, "1.4"], sm: [0.875, "1.4"], md: [1, "1.4"], lg: [1.25, "1.3"], xl: [1.5, "1.25"], "2xl": [1.875, "1.2"], "3xl": [2.25, "1.1"] },
};

/**
 * The corner radii when the IDE sends none. The IDE draws a component and a button with an arc of 8, which is a
 * diameter, so the radius is 4px. A card or a popup takes `xl`. The IDE has no `full` radius, so it is always fixed.
 */
export const RADII = Object.freeze({ xs: "2px", sm: "3px", md: "4px", lg: "4px", xl: "8px", full: "9999px" });

/** The shadows when the IDE sends none. A dark theme needs a darker shadow to show on a dark background. */
const SHADOWS = {
  light: { sm: "0 1px 2px rgba(0, 0, 0, 0.06)", md: "0 4px 8px rgba(0, 0, 0, 0.08)", lg: "0 8px 24px rgba(0, 0, 0, 0.12)" },
  dark: { sm: "0 1px 2px rgba(0, 0, 0, 0.3)", md: "0 4px 8px rgba(0, 0, 0, 0.35)", lg: "0 8px 24px rgba(0, 0, 0, 0.45)" },
};

/** @type {Readonly<Record<string, string>>} */
export const FONT_WEIGHTS = Object.freeze({
  "--font-weight-normal": "400",
  "--font-weight-medium": "500",
  "--font-weight-semibold": "600",
  "--font-weight-bold": "700",
});

/**
 * @typedef {object} IdeTheme The theme of the IDE: the mode and the IDE values of `VALUE_KEYS` of `theme.ts`.
 * @property {boolean} dark
 * @property {Record<string, string | undefined>} values
 */

/**
 * Inserts `bundled` after the first family of the stack. A stack that names `bundled` already stays as it is.
 * The IDE sends a stack whose first entry is the quoted IDE family, for example `"Inter", system-ui, sans-serif`.
 *
 * @param {string} stack
 * @param {string} bundled
 * @returns {string}
 */
export function fontStack(stack, bundled) {
  const families = stack.split(",").map((family) => family.trim());
  if (families.some((family) => family.replace(/^(["'])(.*)\1$/, "$2") === bundled)) {
    return stack;
  }
  const [first, ...rest] = families;
  return [first, `"${bundled}"`, ...rest].filter((family) => family !== undefined && family !== "").join(", ");
}

/**
 * The number of a positive size in `px`, for example 13 for `13px`. Returns undefined for any other value.
 *
 * @param {string | undefined} value
 * @returns {number | undefined}
 */
export function pxValue(value) {
  const match = value === undefined ? null : /^\s*(\d+(?:\.\d+)?)px\s*$/.exec(value);
  const size = match?.[1] === undefined ? 0 : Number(match[1]);
  return size > 0 ? size : undefined;
}

/**
 * The value, or undefined for an absent or blank value.
 *
 * @param {string | undefined} value
 * @returns {string | undefined}
 */
export function nonEmpty(value) {
  return value === undefined || value.trim() === "" ? undefined : value;
}

/**
 * The text and the heading steps of the reference ramp over the body size `md`.
 *
 * @param {number} md
 * @returns {Record<string, string>}
 */
export function textRamp(md) {
  /** @param {number} ratio */
  const step = (ratio) => `${Math.max(MIN_FONT_SIZE, Math.round(md * ratio))}px`;
  const { text, heading } = REFERENCE_RAMP;
  return {
    "--font-text-xs-size": step(text.xs[0]),
    "--font-text-sm-size": step(text.sm[0]),
    // The body text is `md` itself, also below the minimum of the ramp.
    "--font-text-md-size": `${md}px`,
    "--font-text-lg-size": step(text.lg[0]),
    "--font-heading-xs-size": step(heading.xs[0]),
    "--font-heading-sm-size": step(heading.sm[0]),
    "--font-heading-md-size": step(heading.md[0]),
    "--font-heading-lg-size": step(heading.lg[0]),
    "--font-heading-xl-size": step(heading.xl[0]),
    "--font-heading-2xl-size": step(heading["2xl"][0]),
    "--font-heading-3xl-size": step(heading["3xl"][0]),
    "--font-text-xs-line-height": text.xs[1],
    "--font-text-sm-line-height": text.sm[1],
    "--font-text-md-line-height": text.md[1],
    "--font-text-lg-line-height": text.lg[1],
    "--font-heading-xs-line-height": heading.xs[1],
    "--font-heading-sm-line-height": heading.sm[1],
    "--font-heading-md-line-height": heading.md[1],
    "--font-heading-lg-line-height": heading.lg[1],
    "--font-heading-xl-line-height": heading.xl[1],
    "--font-heading-2xl-line-height": heading["2xl"][1],
    "--font-heading-3xl-line-height": heading["3xl"][1],
  };
}

/**
 * Maps the IDE values to the standard MCP Apps variables. Every `McpUiStyleVariableKey` gets a value when the IDE sends
 * its colors. A color variable without its IDE value is absent, and the app uses its own default. A radius, a shadow,
 * and a font size without an IDE value get the fixed default.
 *
 * @param {IdeTheme} theme
 * @returns {Record<string, string>}
 */
export function ideStyleVariables(theme) {
  /** @param {string} key */
  const value = (key) => nonEmpty(theme.values[key]);
  /**
   * @param {string} key
   * @param {string} fallback
   */
  const radius = (key, fallback) => {
    const size = pxValue(value(key));
    return size === undefined ? fallback : `${size}px`;
  };
  const background = value("background");
  const foreground = value("foreground");
  const secondary = value("secondaryForeground");
  const disabled = value("disabledForeground");
  const info = value("info");
  const success = value("success");
  const warning = value("warning");
  const error = value("error");
  const border = value("componentBorder");
  const md = pxValue(value("fontSize")) ?? DEFAULT_FONT_SIZE;
  const shadows = theme.dark ? SHADOWS.dark : SHADOWS.light;

  return withoutAbsent({
    "--color-background-primary": background,
    "--color-background-secondary": value("surface"),
    "--color-background-tertiary": mix(foreground, 6),
    "--color-background-inverse": foreground,
    "--color-background-ghost": "transparent",
    "--color-background-info": mix(info, 12),
    "--color-background-danger": mix(error, 12),
    "--color-background-success": mix(success, 12),
    "--color-background-warning": mix(warning, 16),
    "--color-background-disabled": mix(disabled, 12),

    "--color-text-primary": foreground,
    "--color-text-secondary": secondary,
    "--color-text-tertiary": disabled,
    "--color-text-inverse": background,
    "--color-text-info": info,
    "--color-text-danger": error,
    "--color-text-success": success,
    "--color-text-warning": warning,
    "--color-text-disabled": disabled,
    "--color-text-ghost": mix(secondary, 50),

    "--color-border-primary": border,
    "--color-border-secondary": border,
    "--color-border-tertiary": mix(foreground, 6),
    "--color-border-inverse": mix(background, 30),
    "--color-border-ghost": "transparent",
    // The stock status variants of shadcn: border-<tone>/20.
    "--color-border-info": mix(info, 20),
    "--color-border-danger": mix(error, 20),
    "--color-border-success": mix(success, 20),
    "--color-border-warning": mix(warning, 20),
    "--color-border-disabled": mix(border, 50),

    "--color-ring-primary": value("focusBorder"),
    "--color-ring-secondary": secondary,
    "--color-ring-inverse": background,
    "--color-ring-info": info,
    "--color-ring-danger": error,
    "--color-ring-success": success,
    "--color-ring-warning": warning,

    "--font-sans": fontStack(value("fontFamily") ?? BODY_FALLBACK, BUNDLED_BODY_FAMILY),
    "--font-mono": fontStack(value("codeFontFamily") ?? CODE_FALLBACK, BUNDLED_CODE_FAMILY),
    ...FONT_WEIGHTS,
    ...textRamp(md),

    "--border-radius-xs": radius("radiusXs", RADII.xs),
    "--border-radius-sm": radius("radiusSm", RADII.sm),
    "--border-radius-md": radius("radiusMd", RADII.md),
    "--border-radius-lg": radius("radiusLg", RADII.lg),
    "--border-radius-xl": radius("radiusXl", RADII.xl),
    "--border-radius-full": RADII.full,
    "--border-width-regular": "1px",

    "--shadow-hairline": foreground === undefined ? undefined : `0 0 0 1px ${mix(foreground, 8)}`,
    "--shadow-sm": value("shadowSm") ?? shadows.sm,
    "--shadow-md": value("shadowMd") ?? shadows.md,
    "--shadow-lg": value("shadowLg") ?? shadows.lg,
  });
}

/**
 * The variables of [ideStyleVariables] that carry a status tone: the background, the text, the border and the ring of
 * `info`, `danger`, `success` and `warning`. The value `neutral` of the field `styles` of an app file leaves them out.
 *
 * @type {ReadonlyArray<string>}
 */
export const STATUS_STYLE_VARIABLES = /* @__PURE__ */ Object.freeze([
  "--color-background-info",
  "--color-background-danger",
  "--color-background-success",
  "--color-background-warning",
  "--color-text-info",
  "--color-text-danger",
  "--color-text-success",
  "--color-text-warning",
  "--color-border-info",
  "--color-border-danger",
  "--color-border-success",
  "--color-border-warning",
  "--color-ring-info",
  "--color-ring-danger",
  "--color-ring-success",
  "--color-ring-warning",
]);

/**
 * The value of the field `styles` of an app file, `air-app.schema.json`: which style variables of the IDE the views
 * of the app get. `all` gives every variable, `neutral` every variable but [STATUS_STYLE_VARIABLES], and `none` no
 * variable.
 *
 * @typedef {"all" | "neutral" | "none"} AppStyles
 */

/** The values of [AppStyles]. */
export const APP_STYLES = /* @__PURE__ */ Object.freeze(["all", "neutral", "none"]);

/**
 * The variables of [variables] that the value [styles] of the field `styles` gives a view.
 *
 * @param {Readonly<Record<string, string>>} variables
 * @param {AppStyles} styles
 * @returns {Record<string, string>}
 */
export function appStyleVariables(variables, styles) {
  switch (styles) {
    case "all":
      return { ...variables };
    case "neutral":
      return Object.fromEntries(Object.entries(variables).filter(([name]) => !STATUS_STYLE_VARIABLES.includes(name)));
    case "none":
      return {};
  }
}

/**
 * The fallback values of the control variables when the host sends none, by mode.
 *
 * @type {Readonly<{light: Readonly<Record<string, string>>, dark: Readonly<Record<string, string>>}>}
 */
export const CONTROL_FALLBACKS = Object.freeze({
  light: Object.freeze({
    "--air-control-bg": "var(--background)",
    "--air-button-bg": "var(--background)",
    "--air-button-border": "var(--border)",
    "--air-action-hover-bg": "color-mix(in srgb, var(--foreground) 8%, transparent)",
    "--air-action-pressed-bg": "color-mix(in srgb, var(--foreground) 14%, transparent)",
    "--air-selection-bg": "color-mix(in srgb, var(--primary) 22%, var(--background))",
    "--air-selection-fg": "var(--foreground)",
    "--air-tab-underline": "var(--primary)",
  }),
  dark: Object.freeze({
    "--air-control-bg": "color-mix(in srgb, var(--foreground) 5%, var(--background))",
    "--air-button-bg": "color-mix(in srgb, var(--foreground) 9%, var(--background))",
    "--air-button-border": "var(--border)",
    "--air-action-hover-bg": "color-mix(in srgb, var(--foreground) 8%, transparent)",
    "--air-action-pressed-bg": "color-mix(in srgb, var(--foreground) 14%, transparent)",
    "--air-selection-bg": "color-mix(in srgb, var(--primary) 22%, var(--background))",
    "--air-selection-fg": "var(--foreground)",
    "--air-tab-underline": "var(--primary)",
  }),
});

/**
 * The IDE values of the Air extension variables. Each slot is the IDE value name, the variable, and the fallback IDE
 * value: the code font size is `editorFontSize`, and `codeFontSize` when the IDE does not send `editorFontSize`.
 *
 * @type {ReadonlyArray<readonly [string, string, string?]>}
 */
export const AIR_VALUE_SLOTS = Object.freeze([
  ["accent", "--air-color-accent"],
  ["accentForeground", "--air-color-accent-foreground"],
  ["accentHover", "--air-color-accent-hover"],
  ["accentPressed", "--air-color-accent-pressed"],
  ["accentDisabled", "--air-color-accent-disabled"],
  ["chart1", "--air-chart-1"],
  ["chart2", "--air-chart-2"],
  ["chart3", "--air-chart-3"],
  ["chart4", "--air-chart-4"],
  ["chart5", "--air-chart-5"],
  ["codeBackground", "--air-color-code-background"],
  ["editorFontSize", "--air-font-code-size", "codeFontSize"],
  ["controlBackground", "--air-control-bg"],
  ["buttonBackground", "--air-button-bg"],
  ["buttonBorder", "--air-button-border"],
  ["actionHover", "--air-action-hover-bg"],
  ["actionPressed", "--air-action-pressed-bg"],
  ["selectionBackground", "--air-selection-bg"],
  ["selectionForeground", "--air-selection-fg"],
  ["tabUnderline", "--air-tab-underline"],
].map((slot) => Object.freeze(/** @type {[string, string, string?]} */ (slot))));

/**
 * Maps the IDE values to the Air extension variables of `AIR_VALUE_SLOTS`. Each variable is its IDE value as it is, or
 * its fallback IDE value. A variable without either value is absent.
 *
 * @param {IdeTheme} theme
 * @returns {Record<string, string>}
 */
export function ideAirVariables(theme) {
  /** @type {Record<string, string | undefined>} */
  const variables = {};
  for (const [key, variable, fallback] of AIR_VALUE_SLOTS) {
    variables[variable] = nonEmpty(theme.values[key]) ?? (fallback === undefined ? undefined : nonEmpty(theme.values[fallback]));
  }
  return /** @type {Record<string, string>} */ (withoutAbsent(variables));
}

/**
 * The variables without the absent ones: `postMessage` keeps a key with an `undefined` value.
 *
 * @template {string} K
 * @param {Partial<Record<K, string | undefined>>} variables
 * @returns {Partial<Record<K, string>>}
 */
export function withoutAbsent(variables) {
  return /** @type {Partial<Record<K, string>>} */ (Object.fromEntries(Object.entries(variables).filter(([, it]) => it !== undefined)));
}

/**
 * The color `color` at `percent` % over a transparent background, or undefined without a color.
 *
 * @param {string | undefined} color
 * @param {number} percent
 * @returns {string | undefined}
 */
export function mix(color, percent) {
  return color === undefined ? undefined : `color-mix(in srgb, ${color} ${percent}%, transparent)`;
}
