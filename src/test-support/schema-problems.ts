// The problems of a frame or a file of a corpus against a JSON Schema: a token `${name}` of a line stands for any value,
// so an error at one, and the errors of a branch that did not apply (`oneOf`, `if`, `anyOf`), are none. A schema of
// `acceptingTokens` takes a token in each place of a value, also in a branch of a `oneOf`. The contract tests of the IDE
// (src/platform/air/contract.test.ts) and of the backend (src/platform/backend/contract.test.ts)
import type { ErrorObject, ValidateFunction } from "ajv/dist/2020.js"

/** The pattern of a token `${name}` of a line */
const TOKEN = "^\\$\\{[^}]+\\}$"

/** The keywords whose value is a map of schemas, each the schema of a value */
const VALUE_MAPS = ["$defs", "properties", "patternProperties"]

/** The keywords whose value is a list of schemas, each the schema of the whole value */
const BRANCH_LISTS = ["allOf", "anyOf", "oneOf"]

/** The keywords whose value is the schema of a value */
const VALUES = ["additionalProperties", "items", "unevaluatedProperties", "unevaluatedItems"]

/** The keywords that name a schema, which stay on the schema that takes a token */
const IDENTITY = ["$id", "$schema", "$anchor", "$dynamicAnchor"]

/** The JSON pointer of the child `key` of the node at `pointer` */
const child = (pointer: string, key: string | number) => `${pointer}/${String(key).replaceAll("~", "~0").replaceAll("/", "~1")}`

/**
 * The rewrite of a schema into one that takes a token: `moved` maps the JSON pointer of each subschema it visits to its
 * pointer in the new schema, so a `$ref` into a subschema of another reaches it at its new place
 */
class TokenRewrite {
  readonly moved = new Map<string, string>()

  /** `schema` at `from`, put at `to`, that takes a token too */
  value(schema: unknown, from: string, to: string): unknown {
    if (schema === null || typeof schema !== "object" || Array.isArray(schema)) {
      return schema
    }
    const entries = Object.entries(schema)
    const outer = Object.fromEntries(entries.filter(([key]) => IDENTITY.includes(key)))
    const inner = Object.fromEntries(entries.filter(([key]) => !IDENTITY.includes(key)))
    return { ...outer, anyOf: [{ type: "string", pattern: TOKEN }, this.node(inner, from, child(child(to, "anyOf"), 1))] }
  }

  /** `schema` at `from`, put at `to`, with each subschema of a value that takes a token */
  node(schema: Record<string, unknown>, from: string, to: string): Record<string, unknown> {
    this.moved.set(from, to)
    const result: Record<string, unknown> = { ...schema }
    for (const key of VALUE_MAPS) {
      const map = schema[key]
      if (map !== null && typeof map === "object") {
        result[key] = Object.fromEntries(Object.entries(map).map(([name, value]) => [name, this.value(value, child(child(from, key), name), child(child(to, key), name))]))
      }
    }
    for (const key of BRANCH_LISTS) {
      const list = schema[key]
      if (Array.isArray(list)) {
        result[key] = list.map((branch: unknown, index) =>
          branch !== null && typeof branch === "object" ? this.node(branch as Record<string, unknown>, child(child(from, key), index), child(child(to, key), index)) : branch,
        )
      }
    }
    if (Array.isArray(schema.prefixItems)) {
      result.prefixItems = schema.prefixItems.map((item: unknown, index) => this.value(item, child(child(from, "prefixItems"), index), child(child(to, "prefixItems"), index)))
    }
    for (const key of VALUES) {
      if (key in schema) {
        result[key] = this.value(schema[key], child(from, key), child(to, key))
      }
    }
    for (const key of ["then", "else"]) {
      const branch = schema[key]
      if (branch !== null && typeof branch === "object") {
        result[key] = this.node(branch as Record<string, unknown>, child(from, key), child(to, key))
      }
    }
    return result
  }

  /** The new pointer of `pointer`: the new place of its longest prefix that moved, with the rest after it */
  target(pointer: string): string {
    for (let prefix = pointer; ; prefix = prefix.slice(0, prefix.lastIndexOf("/"))) {
      const to = this.moved.get(prefix)
      if (to !== undefined) {
        return to + pointer.slice(prefix.length)
      }
      if (prefix === "") {
        return pointer
      }
    }
  }

  /** `value` with each local `$ref` to the new place of its target */
  refs(value: unknown): unknown {
    if (Array.isArray(value)) {
      return value.map(item => this.refs(item))
    }
    if (value === null || typeof value !== "object") {
      return value
    }
    return Object.fromEntries(
      Object.entries(value).map(([key, item]) => [key, key === "$ref" && typeof item === "string" && item.startsWith("#/") ? `#${this.target(item.slice(1))}` : this.refs(item)]),
    )
  }
}

/**
 * `schema` that takes a token `${name}` in each place of a value, as the check of idea-1 does
 * (`Schema::check_with_placeholders` of `air-genui`), so a token in a branch of a `oneOf` leaves that branch valid
 */
export function acceptingTokens<T extends object>(schema: T): T {
  const rewrite = new TokenRewrite()
  return rewrite.refs(rewrite.node(schema as Record<string, unknown>, "", "")) as T
}

/** Whether `error` is of the branch of a token that `acceptingTokens` adds */
function tokenBranch(error: ErrorObject): boolean {
  return (error.keyword === "pattern" && (error.params as { pattern?: string }).pattern === TOKEN) || (error.keyword === "type" && error.schemaPath.endsWith("/anyOf/0/type"))
}

/** The value at the JSON pointer `pointer` of `data` */
function at(data: unknown, pointer: string): unknown {
  return pointer
    .split("/")
    .slice(1)
    .reduce<unknown>(
      (value, key) => (value === null || typeof value !== "object" ? undefined : (value as Record<string, unknown>)[key.replaceAll("~1", "/").replaceAll("~0", "~")]),
      data,
    )
}

/** The errors of `validate` on `data` that are no token, one line each */
export function schemaProblems(validate: ValidateFunction, data: unknown): string[] {
  if (validate(data)) {
    return []
  }
  const token = (error: ErrorObject) => {
    const value = at(data, error.instancePath)
    return typeof value === "string" && /^\$\{[^}]+\}$/.test(value)
  }
  return (validate.errors ?? [])
    .filter(error => !token(error) && !tokenBranch(error) && !["oneOf", "if", "anyOf"].includes(error.keyword))
    .map(error => `${error.instancePath} ${error.message} ${JSON.stringify(error.params)}`)
}
