import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { useI18n } from "../i18n";
import type { MessageKey } from "../i18n/en";
import { decodedSibling, fileName, formatNumber, parentPath } from "../lib/format";
import { rememberedOutput } from "../lib/recent";
import type { EntryRow, ExtractScope, Session } from "../types";
import { Icon } from "./icons";

export interface ExtractRequest {
  scope: ExtractScope;
  output: string;
  analysisDir: string | null;
  assetsRoot: string | null;
  unluac: string | null;
  jobs: number;
  openWhenDone: boolean;
}

const OPEN_WHEN_DONE_KEY = "pck0-workbench-open-when-done";

/** Extraction settings, shown under the toolbar's Extract button. */
export function ExtractPopover({
  session,
  folder,
  folderFiles,
  entry,
  initialScope,
  onClose,
  onStart,
}: {
  session: Session;
  folder: string;
  folderFiles: number | null;
  entry: EntryRow | null;
  initialScope: ExtractScope;
  onClose: () => void;
  onStart: (request: ExtractRequest) => void;
}) {
  const { t, tn } = useI18n();
  const [scope, setScope] = useState<ExtractScope>(initialScope);
  const [output, setOutput] = useState(
    () => rememberedOutput(session.archive.path) ?? session.suggestedOutput ?? "",
  );
  const [keyFolder, setKeyFolder] = useState("");
  const [unluac, setUnluac] = useState("");
  const [jobs, setJobs] = useState("0");
  const [more, setMore] = useState(false);
  const keySource = keyFolder.trim() || session.assetsRoot;
  const canDecode = session.profileHasLua && Boolean(keySource);
  const [decode, setDecode] = useState(canDecode);
  const [openWhenDone, setOpenWhenDone] = useState(() => {
    try {
      return window.localStorage.getItem(OPEN_WHEN_DONE_KEY) !== "false";
    } catch {
      return true;
    }
  });
  const root = useRef<HTMLFormElement>(null);

  useEffect(() => {
    root.current?.querySelector<HTMLInputElement>('input[name="scope"]:checked')?.focus();
    const outside = (event: MouseEvent) => {
      const target = event.target as HTMLElement;
      if (!root.current?.contains(target) && !target.closest("[data-extract-trigger]")) onClose();
    };
    document.addEventListener("mousedown", outside);
    return () => document.removeEventListener("mousedown", outside);
  }, []);

  const counts: Record<ExtractScope, number | null> = {
    all: session.archive.fileCount,
    folder: folder ? folderFiles : null,
    selected: entry ? 1 : null,
  };
  const options: { id: ExtractScope; label: MessageKey }[] = [
    { id: "all", label: "extract.all" },
    ...(folder ? [{ id: "folder" as const, label: "extract.folder" as const }] : []),
    ...(entry ? [{ id: "selected" as const, label: "extract.selected" as const }] : []),
  ];
  const count = counts[scope];
  const decoding = decode && canDecode;
  const analysisDir = decoding ? decodedSibling(output) : null;

  let decodeHint: string;
  if (!session.profileHasLua) {
    decodeHint = t("extract.noCodec", {
      profile: session.profile ? `“${fileName(session.profile)}”` : t("extract.genericProfile"),
    });
  } else if (!keySource) {
    decodeHint = t("extract.noKey");
  } else {
    decodeHint = t("extract.keyFrom", {
      folder: fileName(keySource),
      target: fileName(analysisDir ?? decodedSibling(output)) || "-decoded",
    });
  }

  const browse = async (setter: (value: string) => void, directory: boolean, title: string) => {
    const picked = await open({ directory, title });
    if (typeof picked === "string") setter(picked);
  };

  const submit = () => {
    if (!output.trim()) return;
    try {
      window.localStorage.setItem(OPEN_WHEN_DONE_KEY, String(openWhenDone));
    } catch {
      // The preference simply resets next time.
    }
    onStart({
      scope,
      output: output.trim(),
      analysisDir,
      assetsRoot: decoding ? keySource : null,
      unluac: decoding && unluac.trim() ? unluac.trim() : null,
      jobs: Number(jobs) || 0,
      openWhenDone,
    });
  };

  const outputParts = output.split(/[\\/]/).filter(Boolean);

  return (
    <form
      ref={root}
      className="popover extract-popover"
      role="dialog"
      aria-label={t("extract.title")}
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
      onKeyDown={(event) => {
        if (event.key === "Escape") {
          event.preventDefault();
          event.stopPropagation();
          onClose();
        }
      }}
    >
      <span className="popover-caret" aria-hidden="true" />
      <div className="popover-content">
      <header className="popover-head">
        <h2>{t("extract.title")}</h2>
        <p className="muted">{t("extract.from", { name: fileName(session.archive.path) })}</p>
      </header>

      <div className="popover-section">
        <span className="field-title" id="extract-files">{t("extract.files")}</span>
        <div className="segmented wide" role="radiogroup" aria-labelledby="extract-files">
          {options.map((option) => (
            <label key={option.id} className={scope === option.id ? "checked" : ""}>
              <input
                type="radio"
                name="scope"
                value={option.id}
                checked={scope === option.id}
                onChange={() => setScope(option.id)}
              />
              {t(option.label)}
              {counts[option.id] !== null && <span className="muted"> · {formatNumber(counts[option.id] ?? 0)}</span>}
            </label>
          ))}
        </div>
        {scope === "folder" && <p className="muted hint">{t("extract.folderHint", { folder })}</p>}
        {scope === "selected" && entry && <p className="muted hint">{entry.path}</p>}
      </div>

      <div className="popover-section">
        <span className="field-title" id="extract-to">{t("extract.to")}</span>
        <div className="path-field" aria-labelledby="extract-to">
          <Icon name="folder" className="accent" />
          <span className="path-text" title={output}>
            {outputParts.length > 1 && <span className="muted">{outputParts.slice(-3, -1).join(" › ")} › </span>}
            {outputParts.at(-1) ?? t("extract.chooseFolder")}
          </span>
          <button type="button" className="soft-button" onClick={() => browse(setOutput, true, t("extract.dialogTo"))}>
            {t("extract.change")}
          </button>
        </div>
        <p className="muted hint">{t("extract.remembered")}</p>
      </div>

      <div className="popover-section switches">
        <label className="switch-row">
          <span>
            <span className="switch-title">{t("extract.decode")}</span>
            <span className="muted hint">{decodeHint}</span>
          </span>
          <input
            className="switch"
            type="checkbox"
            role="switch"
            checked={decoding}
            disabled={!canDecode}
            onChange={(event) => setDecode(event.target.checked)}
          />
        </label>
        <label className="switch-row">
          <span className="switch-title">{t("extract.openWhenDone")}</span>
          <input
            className="switch"
            type="checkbox"
            role="switch"
            checked={openWhenDone}
            onChange={(event) => setOpenWhenDone(event.target.checked)}
          />
        </label>
      </div>

      {more && (
        <div className="popover-section more-options">
          <label className="inline-field">
            <span>{t("extract.keyFolder")}</span>
            <input value={keyFolder} placeholder={session.assetsRoot ?? t("extract.keyFolderPlaceholder")} onChange={(e) => setKeyFolder(e.target.value)} />
            <button type="button" className="soft-button" aria-label={t("extract.keyFolder")} onClick={() => browse(setKeyFolder, true, t("extract.keyFolderPlaceholder"))}>…</button>
          </label>
          <label className="inline-field">
            <span>{t("extract.unluac")}</span>
            <input value={unluac} placeholder={t("extract.unluacPlaceholder")} disabled={!decoding} onChange={(e) => setUnluac(e.target.value)} />
            <button type="button" className="soft-button" aria-label={t("extract.unluac")} disabled={!decoding} onClick={() => browse(setUnluac, false, t("extract.unluac"))}>…</button>
          </label>
          <label className="inline-field">
            <span>{t("extract.workers")}</span>
            <input type="number" min={0} max={64} value={jobs} onChange={(e) => setJobs(e.target.value)} />
            <span className="muted hint">{t("extract.workersHint")}</span>
          </label>
          {analysisDir && <p className="muted hint">{t("extract.decodedCopies", { path: parentPath(analysisDir) ? analysisDir : fileName(analysisDir) })}</p>}
        </div>
      )}

      <footer className="popover-foot">
        <button type="button" className="text-button" aria-expanded={more} onClick={() => setMore(!more)}>
          {more ? t("extract.fewer") : t("extract.more")}
        </button>
        <span className="spacer" />
        <button type="button" className="ghost-button" onClick={onClose}>{t("extract.cancel")}</button>
        <button type="submit" className="primary-button" disabled={!output.trim()}>
          {count === null ? t("extract.run") : tn("extract.runCount", count)}
        </button>
      </footer>
      </div>
    </form>
  );
}
