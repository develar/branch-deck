import { useEffect, useEffectEvent, useState } from "react"
import type { KeyboardEvent } from "react"
import { FieldWrites } from "@/lib/field-writes"
import type { WriteAnswer, WriteFailure } from "@/lib/field-writes"
import { onSettingFieldKey } from "@/lib/setting-field"
import { saveBeforeClose } from "@/lib/settings-close"
import type { SettingNotSaved } from "@/lib/settings-close"
import { getSelectedProject } from "@/stores/repository"

export interface ConfigDraft {
  readonly value: string
  readonly onChange: (value: string) => void
  readonly onBlur: () => void
  readonly onKeyDown: (event: KeyboardEvent<HTMLInputElement>) => void
  /** Puts `typing` into the field and saves it at once, as Enter does (a group of Safe Push When Approved clicked) */
  readonly apply: (typing: string) => void
  /** What is wrong with the typing, said under the field: nothing was written yet, so no "Cannot …" */
  readonly error: string | null
}

/**
 * The typing of a text field of the git config (the branch prefix and the GitHub repository of a repository, the push
 * size limit): saved on Enter, when the field is left, when the window loses the focus (`saveOnLeave`) and when it
 * closes (`saveBeforeClose`, at once beside a write that runs; Escape closes it), never on a key. `shown` is the value
 * the field shows without typing;
 * `normalize` makes the typing what the backend takes, `invalidReason` refuses it in place as the backend would; `write`
 * gets the value, null for empty; `notSaved` is what the main window says when the close cannot finish the save. The
 * typing is written only for the repository it began in (`path`, empty for the global config alone): a switch of the
 * repository writes nothing
 */
export function useConfigDraft({
  path,
  shown,
  normalize,
  invalidReason,
  write,
  notSaved,
}: {
  path: string
  shown: string
  normalize: (typing: string) => string
  invalidReason: (value: string) => string | null
  write: (value: string | null) => Promise<WriteAnswer>
  notSaved: SettingNotSaved
}): ConfigDraft {
  const [draft, setDraft] = useState<string | null>(null)
  // one write of one change, whichever of a blur, Enter and the close of the window saves it (`FieldWrites`)
  const [writes] = useState(() => new FieldWrites())
  const typed = draft === null ? null : normalize(draft)
  const error = typed === null || typed === "" ? null : invalidReason(typed)
  useEffect(() => {
    if (draft === null) {
      writes.typingCleared()
    }
  }, [draft, writes])

  const saveValue = (value: string | null, now: boolean): Promise<WriteFailure | null> => {
    // another repository was selected meanwhile: its page replaces this one, nothing is written
    if (value === null || (value !== "" && invalidReason(value) !== null) || (getSelectedProject()?.path ?? "") !== path) {
      return Promise.resolve(null)
    }
    // whether there is anything to write is the writes' to say: while one runs, the field shows the value before it
    return writes.save(
      value,
      shown,
      () => write(value === "" ? null : value),
      // an edit typed while the write ran stays, and is written after it
      written => setDraft(current => (current !== null && normalize(current) === written ? null : current)),
      now,
    )
  }
  const save = (now: boolean): Promise<WriteFailure | null> => saveValue(typed, now)

  // a window closed while the field holds valid typing saves it first, at once
  const saveOnClose = useEffectEvent(() => save(true))
  const notSavedOnClose = useEffectEvent(() => notSaved)
  useEffect(() => saveBeforeClose(saveOnClose, notSavedOnClose), [])

  return {
    value: draft ?? shown,
    onChange: setDraft,
    onBlur: () => void save(false),
    onKeyDown: event => onSettingFieldKey(event, () => void save(false), error !== null),
    apply: typing => {
      setDraft(typing)
      void saveValue(normalize(typing), false)
    },
    error,
  }
}
