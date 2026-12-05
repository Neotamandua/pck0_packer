import { Channel, invoke } from "@tauri-apps/api/core";
import type {
  ArchiveSummary,
  EntryPreview,
  EntryRow,
  ExtractionDefaults,
  ExtractionProgress,
  ExtractionReport,
  FolderPage,
  Session,
  SortState,
  VerificationOutcome,
} from "../types";

/** Typed wrappers around the Tauri commands in src-tauri/src/commands.rs. */
const archiveArgs = (s: Session) => ({
  path: s.archive.path,
  encoding: s.encoding,
  profile: s.profile || null,
});

export const api = {
  listProfiles: () => invoke<string[]>("list_profiles"),

  inspect: (path: string, encoding: string, profile: string) =>
    invoke<ArchiveSummary>("inspect_archive", { path, encoding, profile: profile || null }),

  defaults: (path: string, profile: string) =>
    invoke<ExtractionDefaults>("extraction_defaults", { path, profile: profile || null }),

  listFolder: (
    s: Session,
    folder: string,
    query: string,
    offset: number,
    limit: number,
    sort: SortState,
  ) =>
    invoke<FolderPage>("list_folder", {
      ...archiveArgs(s),
      folder,
      query,
      offset,
      limit,
      sort: sort.key,
      descending: sort.descending,
    }),

  getEntry: (s: Session, index: number) =>
    invoke<EntryRow>("get_entry", { ...archiveArgs(s), index }),

  readEntry: (s: Session, index: number) =>
    invoke<EntryPreview>("read_entry", { ...archiveArgs(s), index }),

  verify: (s: Session) => invoke<VerificationOutcome>("verify_archive", archiveArgs(s)),

  extract: (
    args: {
      path: string;
      outputDirectory: string;
      encoding: string;
      profile: string;
      batch?: boolean;
      jobs?: number;
      analysisDir?: string | null;
      assetsRoot?: string | null;
      unluac?: string | null;
      selection?: number[] | null;
      folder?: string | null;
    },
    onProgress: (progress: ExtractionProgress) => void,
  ) => {
    const progress = new Channel<ExtractionProgress>();
    progress.onmessage = onProgress;
    return invoke<ExtractionReport>("extract_archive", {
      ...args,
      profile: args.profile || null,
      batch: args.batch ?? false,
      jobs: args.jobs ?? 0,
      analysisDir: args.analysisDir ?? null,
      assetsRoot: args.assetsRoot ?? null,
      unluac: args.unluac ?? null,
      selection: args.selection ?? null,
      folder: args.folder ?? null,
      progress,
    });
  },

  pack: (inputDirectory: string, outputPath: string, encoding: string, profile: string, deterministic: boolean) =>
    invoke<number>("pack_directory", {
      inputDirectory,
      outputPath,
      encoding,
      deterministic,
      profile: profile || null,
    }),

  repack: (s: Session, inputDirectory: string, outputPath: string, deterministic: boolean) =>
    invoke<number>("repack_directory", {
      originalPath: s.archive.path,
      inputDirectory,
      outputPath,
      encoding: s.encoding,
      deterministic,
      profile: s.profile || null,
    }),

  reveal: (path: string) => invoke<void>("reveal_path", { path }),
};

export function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  return "An unexpected error occurred.";
}
