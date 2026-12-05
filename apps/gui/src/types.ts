export type SortKey = "index" | "path" | "size" | "packed" | "offset" | "ratio" | "modified";

export interface SortState {
  key: SortKey;
  descending: boolean;
}

export interface ArchiveSummary {
  path: string;
  fileCount: number;
  archiveSize: number;
  compressedPayload: number;
  uncompressedPayload: number;
  filenameEncoding: string;
  marker: number;
  patchEntries: number;
}

export interface EntryRow {
  index: number;
  path: string;
  decoded: boolean;
  rawNameHex: string;
  patchTargetPath: string | null;
  patchTargetOffset: number;
  offset: number;
  size: number;
  packedSize: number;
  unknown: number;
  timestamp: string;
}

export interface FolderRow {
  name: string;
  /** Archive folder path, segments joined with "/". */
  path: string;
  /** Files anywhere below the folder. */
  files: number;
  hasSubfolders: boolean;
}

export interface FolderPage {
  folders: FolderRow[];
  items: EntryRow[];
  filtered: number;
}

export interface VerificationMessage {
  severity: "error" | "warning";
  text: string;
  entry: number | null;
  path: string | null;
}

export interface VerificationOutcome {
  valid: boolean;
  entriesChecked: number;
  entriesDecompressed: number;
  errorCount: number;
  warningCount: number;
  messages: VerificationMessage[];
}

export interface ExtractionDefaults {
  suggestedOutput: string | null;
  assetsRoot: string | null;
  suggestedProfile: string | null;
  profileHasLua: boolean;
}

export interface EntryPreview {
  kind: "text" | "lua" | "binary";
  text: string | null;
  strings: string[];
  hex: string;
  size: number;
  truncated: boolean;
  luaDecoded: boolean;
  note: "too_large" | "decode_failed" | "key_failed" | "no_lua_profile" | "no_key_source" | null;
  noteDetail: string | null;
}

export interface ExtractionProgress {
  completed: number;
  total: number;
  archive: string;
  archive_number: number;
  archive_count: number;
}

export interface ExtractionReport {
  archives: number;
  files_extracted: number;
  bytes_extracted: number;
  files_analyzed: number;
  errors: string[];
}

/** One open archive and the settings it was read with. */
export interface Session {
  archive: ArchiveSummary;
  encoding: string;
  /** Profile selector: "" (generic), a bundled id or a JSON path. */
  profile: string;
  profileDetected: boolean;
  profileHasLua: boolean;
  /** Folder holding the game executable with the Lua key, if found. */
  assetsRoot: string | null;
  suggestedOutput: string | null;
}

export interface Problem {
  id: number;
  source: "Test" | "Extract";
  severity: "error" | "warning";
  text: string;
  path: string | null;
  entry: number | null;
}

export type TestState =
  | { kind: "none" }
  | { kind: "running" }
  | { kind: "done"; outcome: VerificationOutcome; at: string };

/** The status bar's activity segment: a running command or its outcome. */
export type Activity =
  | null
  | { kind: "running"; label: string; progress: { completed: number; total: number } | null }
  | { kind: "extracted"; files: number; bytes: number; decoded: number; errors: number; folder: string }
  | { kind: "built"; label: string; path: string; count: number }
  | { kind: "failed"; label: string; message: string };

export type ExtractScope = "all" | "folder" | "selected";

export type DetailsTab = "preview" | "properties" | "problems";
