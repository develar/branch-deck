import type { ThemeRegistration } from "shiki"

/**
 * The colours of a syntax theme by role. The colours of the IntelliJ New UI editor schemes (Light, Dark) are the
 * `--syntax-*` tokens of `src/index.css`; `ROLE_THEME` gives each role an id instead of a colour
 */
interface EditorPalette {
  foreground: string
  keyword: string
  string: string
  escape: string
  number: string
  comment: string
  functionDeclaration: string
  field: string
  annotation: string
  tag: string
  attribute: string
  label: string
  docComment: string
  docTag: string
  docTagValue: string
  namedArgument: string
  macro: string
  lifetime: string
  typeParameter: string
  selfValue: string
  enumVariant: string
  questionOperator: string
  defaultLabel: string
  tagBracket: string
  componentTag: string
  regexp: string
  method: string
  localVariable: string
  globalVariable: string
  parameter: string
  globalFunction: string
  predefinedSymbol: string
  specialName: string
}

/** TextMate scopes by palette role; a later rule wins over an earlier one for the same token */
function tokenColors(palette: EditorPalette): ThemeRegistration["tokenColors"] {
  return [
    // the font style of a comment is the scheme's, in CSS (`.t5`): italic in the light one only
    { scope: ["comment", "punctuation.definition.comment", "string.quoted.docstring"], settings: { foreground: palette.comment } },
    {
      scope: ["comment.block.documentation", "comment.block.javadoc", "comment.line.documentation", "comment.block.documentation punctuation.definition.comment"],
      settings: { foreground: palette.docComment },
    },
    {
      scope: [
        "storage.type.class.jsdoc",
        "keyword.other.documentation.javadoc",
        "storage.type.class.javadoc",
        "punctuation.definition.block.tag.jsdoc",
        "punctuation.definition.block.tag.javadoc",
      ],
      settings: { foreground: palette.docTag },
    },
    { scope: ["variable.other.jsdoc", "variable.parameter.javadoc"], settings: { foreground: palette.docTagValue } },
    { scope: ["string", "punctuation.definition.string", "markup.inline.raw", "markup.fenced_code"], settings: { foreground: palette.string } },
    { scope: ["constant.character.escape", "constant.other.placeholder", "constant.character.format.placeholder"], settings: { foreground: palette.escape } },
    { scope: ["constant.numeric"], settings: { foreground: palette.number } },
    {
      scope: ["keyword", "storage.type", "storage.modifier", "constant.language", "variable.language", "support.type.primitive", "markup.heading"],
      settings: { foreground: palette.keyword },
    },
    // operators and accessors are plain text in IntelliJ
    { scope: ["keyword.operator", "punctuation"], settings: { foreground: palette.foreground } },
    { scope: ["entity.name.function", "support.function"], settings: { foreground: palette.functionDeclaration } },
    // IntelliJ colours a declaration, not a call: the scopes of a call in the TypeScript, Java and Rust grammars
    {
      scope: [
        "entity.name.function.call",
        "meta.function-call entity.name.function",
        "meta.function-call support.function",
        "meta.method-call entity.name.function",
        "meta.method-call support.function",
      ],
      settings: { foreground: palette.foreground },
    },
    // RustRover colours a call as the function: `meta.function.call` of the Rust grammar keeps `entity.name.function`
    { scope: ["entity.name.function.macro", "support.function.macro"], settings: { foreground: palette.macro } },
    { scope: ["entity.name.type.lifetime", "storage.modifier.lifetime", "punctuation.definition.lifetime"], settings: { foreground: palette.lifetime } },
    { scope: ["variable.language.self.rust"], settings: { foreground: palette.selfValue } },
    { scope: ["keyword.operator.question.rust"], settings: { foreground: palette.questionOperator } },
    { scope: ["entity.name.label", "punctuation.definition.label"], settings: { foreground: palette.label } },
    // a package, an import and a class used as a type are plain text in IntelliJ; a primitive (`storage.type.primitive`)
    // and `var` (`storage.type.local`) stay keywords
    {
      scope: ["storage.modifier.package", "storage.modifier.import", "storage.type.java", "storage.type.generic.java", "storage.type.object.array.java"],
      settings: { foreground: palette.foreground },
    },
    {
      scope: [
        "variable.other.property",
        "variable.other.member",
        "variable.other.constant.property",
        "support.variable.property",
        "support.type.property-name",
        "variable.other.enummember",
      ],
      settings: { foreground: palette.field },
    },
    {
      scope: [
        "entity.name.type.annotation",
        "storage.type.annotation",
        "meta.annotation",
        "punctuation.definition.annotation",
        "meta.decorator",
        "entity.name.function.decorator",
        "punctuation.decorator",
        "meta.attribute.rust",
        "meta.attribute.rust punctuation",
      ],
      settings: { foreground: palette.annotation },
    },
    // the brackets of a tag are the text colour in the light scheme, the tag colour in the dark one (`XML_TAG`)
    { scope: ["entity.name.tag"], settings: { foreground: palette.tag } },
    { scope: ["punctuation.definition.tag"], settings: { foreground: palette.tagBracket } },
    { scope: ["support.class.component"], settings: { foreground: palette.componentTag } },
    // a regular expression of JavaScript (`JS.REGEXP`), in HTML or Vue
    { scope: ["string.regexp.js", "string.regexp.ts"], settings: { foreground: palette.regexp } },
    { scope: ["entity.other.attribute-name"], settings: { foreground: palette.attribute } },
    // a built-in of Python (`len`, `ValueError`), PyCharm's `PY.BUILTIN_NAME`, and a name of its data model
    // (`__init__`), its `PY.PREDEFINED_USAGE`: after `support.function`, which would make them declarations
    {
      scope: ["support.function.builtin.python", "support.type.exception.python", "support.type.python"],
      settings: { foreground: palette.predefinedSymbol },
    },
    { scope: ["support.function.magic.python", "support.variable.magic.python"], settings: { foreground: palette.specialName } },
    { scope: ["markup.bold", "markup.heading"], settings: { fontStyle: "bold" } },
    { scope: ["markup.italic"], settings: { fontStyle: "italic" } },
  ]
}

/**
 * The roles of a token after the default foreground (role 0), in the order of their ids, the same as `Role` of the
 * highlighting of the backend (`psi-syntax:crates/code-symbols/src/highlight/mod.rs`; `roles_match_the_view` of
 * `crates/file-diffs/src/syntax_test.rs` checks them); the class of a role is `t<id>` (`diff-view.css`), its colours
 * `--syntax-*` of `src/index.css`
 */
export const SYNTAX_ROLES = [
  "keyword",
  "string",
  "escape",
  "number",
  "comment",
  "functionDeclaration",
  "field",
  "annotation",
  "tag",
  "attribute",
  "label",
  "docComment",
  "docTag",
  "docTagValue",
  "namedArgument",
  "macro",
  "lifetime",
  "typeParameter",
  "selfValue",
  "enumVariant",
  "questionOperator",
  "defaultLabel",
  "tagBracket",
  "componentTag",
  "regexp",
  "method",
  "localVariable",
  "globalVariable",
  "parameter",
  "globalFunction",
  "predefinedSymbol",
  "specialName",
] as const

/** The colour that stands for a role in `ROLE_THEME`: no real colour, an id */
export function roleColor(role: number): string {
  return `#0000${(role + 1).toString(16).padStart(2, "0").toUpperCase()}`
}

/**
 * One theme of roles for the highlight worker (docs/design/diff-view.md, "One theme of roles"): the scope rules of the
 * Islands themes, each colour a role id. One tokenization serves both schemes; the colours are CSS.
 */
export const ROLE_THEME: ThemeRegistration = {
  name: "bd-syntax-roles",
  type: "light",
  colors: { "editor.foreground": roleColor(0), "editor.background": "#FFFFFF" },
  tokenColors: tokenColors({
    foreground: roleColor(0),
    ...(Object.fromEntries(SYNTAX_ROLES.map((role, index) => [role, roleColor(index + 1)])) as Omit<EditorPalette, "foreground">),
  }),
}
