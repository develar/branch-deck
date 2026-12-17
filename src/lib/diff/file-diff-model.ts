import type { Collapse, DiffContent, DiffFileHeader, DiffReading, DiffSource } from "@/lib/bindings"
import type { DiffSubject } from "@/lib/commit-files"

/*
 * The diff of a file as the backend streams it (`get_file_diffs`, the Specta bindings): typed blocks of the diff
 * engine, the texts apart by blob id, no patch text.
 */

export type {
  BlockKind,
  DiffBlock,
  DiffContent,
  DiffMarks,
  DiffReading,
  FileMove,
  LineEndKind,
  LineEnds,
  LineMove,
  LineRun,
  Rename,
  RenameCheck,
  RenameProof,
  RunKind,
  Scope,
  SubjectMarks,
  TextDiff,
  UsedRename,
  WhitespacePolicy,
} from "@/lib/bindings"

/** A changed file with its content, once the stream gave it, and why the views start it collapsed (Rust's `collapse_of`) */
export interface FileDiff extends DiffFileHeader {
  content: DiffContent
  collapse: Collapse | null
  /**
   * What is left to read of its text, as Rust counts it with each event of the stream that changes it (`DiffReading`:
   * its blocks of changed lines and those with a start, past the blocks of the imports alone too); null for a file
   * that is no text, and for a diff the page makes, which no view counts
   */
  reading: DiffReading | null
  /**
   * The paths of the files of its subject, in the order of the stream that gave it (`get_file_diffs`, the order of
   * git): what the marks of the subject name another file by (`FileMove.file`, `UsedRename.file` of
   * `DiffMarks.subject`). The same list for every file of a stream; absent for a diff of no stream
   */
  subjectPaths?: readonly string[]
}

/**
 * What a diff shows: a commit, a range, or the uncommitted changes of the working tree of a repository (a commit and a
 * range are the same diff in every repository that has them, the working trees are not)
 */
export type FileDiffSubject = DiffSubject | { readonly kind: "uncommitted"; readonly repositoryPath: string }

/** The source of the backend for a subject */
export function diffSourceOf(subject: FileDiffSubject): DiffSource {
  switch (subject.kind) {
    case "commit":
      return { kind: "commit", id: subject.id }
    case "range":
      return { kind: "range", base: subject.base, head: subject.head }
    case "uncommitted":
      return { kind: "uncommitted" }
  }
}

/** The id of a subject in the stores: the commit id, `<base>..<head>`, or `uncommitted:<repository path>` */
export function fileDiffSubjectId(subject: FileDiffSubject): string {
  switch (subject.kind) {
    case "commit":
      return subject.id
    case "range":
      return `${subject.base}..${subject.head}`
    case "uncommitted":
      return `uncommitted:${subject.repositoryPath}`
  }
}

/**
 * A synthetic `FileDiff` for a file outside the change, opened on purpose (a declaration target or a ghost review
 * file): never starts collapsed and is excluded from the reading counts
 */
export function outsideFileDiff(options: {
  readonly path: string
  readonly status: "added" | "modified"
  readonly oldId: string | null
  readonly newId: string
  readonly oldLineCount: number
  readonly newLineCount: number
  readonly additions: number
  readonly block: { readonly oldStart: number; readonly oldEnd: number; readonly newStart: number; readonly newEnd: number }
  readonly importBlocks: number[]
  readonly starts: number[]
}): FileDiff {
  return {
    path: options.path,
    oldPath: null,
    status: options.status,
    oldId: options.oldId,
    newId: options.newId,
    // a view of one file opened on purpose: it never starts collapsed
    collapse: null,
    // no file of the counts
    reading: null,
    content: {
      kind: "text",
      oldLineCount: options.oldLineCount,
      newLineCount: options.newLineCount,
      additions: options.additions,
      deletions: 0,
      lineEnds: null,
      finalNewline: null,
      emptyLastLine: { old: true, new: true },
      lineLevelOnly: false,
      blocks: [{ ...options.block, kind: "changed", inlinePairs: false, oldRanges: [], newRanges: [] }],
      oldScopes: [],
      newScopes: [],
      importBlocks: options.importBlocks,
      marks: { runs: [], moves: [], renames: [], starts: options.starts },
    },
  }
}
