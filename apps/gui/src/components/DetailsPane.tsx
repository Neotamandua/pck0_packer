import { useEffect, useState } from "react";
import { useI18n } from "../i18n";
import type { MessageKey } from "../i18n/en";
import { api, errorMessage } from "../lib/api";
import { fileName, formatBytes, formatHex, formatNumber, parentPath } from "../lib/format";
import type { DetailsTab, EntryPreview, EntryRow, Problem, Session, TestState } from "../types";
import type { Selection } from "./FileList";
import { Icon } from "./icons";

const MAX_TEXT = 200_000;
const PREVIEW_LIMIT = 1024 * 1024;

function typeBadge(path: string) {
  const ext = /\.([a-z0-9]{1,4})$/i.exec(path)?.[1];
  return ext ? ext.toUpperCase() : "FILE";
}

export function DetailsPane({
  session,
  selection,
  tab,
  onTab,
  problems,
  test,
  onOpenProblem,
  onExtractFile,
}: {
  session: Session;
  selection: Selection;
  tab: DetailsTab;
  onTab: (tab: DetailsTab) => void;
  problems: Problem[];
  test: TestState;
  onOpenProblem: (problem: Problem) => void;
  onExtractFile: () => void;
}) {
  const { t, tn } = useI18n();
  const entry = selection?.kind === "file" ? selection.entry : null;
  const [copied, setCopied] = useState(false);
  useEffect(() => setCopied(false), [entry?.index]);

  const copyPath = async () => {
    if (!entry) return;
    try {
      await navigator.clipboard.writeText(entry.path);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    } catch {
      setCopied(false);
    }
  };

  const tabs: { id: DetailsTab; label: MessageKey }[] = [
    { id: "preview", label: "tab.preview" },
    { id: "properties", label: "tab.properties" },
    { id: "problems", label: "tab.problems" },
  ];

  return (
    <section className="panel details-pane" aria-label={t("details.label")}>
      <div className="details-header">
        <div className="segmented" role="tablist" aria-label={t("details.label")}>
          {tabs.map((item) => (
            <button
              key={item.id}
              type="button"
              role="tab"
              id={`tab-${item.id}`}
              aria-selected={tab === item.id}
              aria-controls="details-body"
              onClick={() => onTab(item.id)}
            >
              {t(item.label)}
              {item.id === "problems" && problems.length > 0 && (
                <span className={`count-badge ${problems.some((p) => p.severity === "error") ? "error" : "warn"}`}>
                  {formatNumber(problems.length)}
                </span>
              )}
            </button>
          ))}
        </div>
        <span className="spacer" />
        {entry && (
          <>
            <span className="type-badge" aria-hidden="true">{typeBadge(entry.path)}</span>
            <span className="details-title" title={entry.path}>
              <b>{fileName(entry.path)}</b>
              <span className="muted">{t("details.in", { folder: parentPath(entry.path) || t("details.root") })}</span>
            </span>
            <button type="button" className="ghost-button" onClick={copyPath}>
              {copied ? t("details.copied") : t("details.copyPath")}
            </button>
            <button type="button" className="ghost-button" onClick={onExtractFile}>
              {t("details.extractFile")}
            </button>
          </>
        )}
        {selection?.kind === "folder" && (
          <span className="details-title">
            <b>{selection.folder.name}</b>
            <span className="muted"> · {tn("count.files", selection.folder.files)}</span>
          </span>
        )}
      </div>

      <div className="details-body" id="details-body" role="tabpanel" aria-labelledby={`tab-${tab}`}>
        {tab === "preview" && <PreviewView session={session} entry={entry} />}
        {tab === "properties" && <PropertiesView entry={entry} session={session} />}
        {tab === "problems" && <ProblemsView problems={problems} test={test} onOpen={onOpenProblem} />}
      </div>
    </section>
  );
}

function PreviewView({ session, entry }: { session: Session; entry: EntryRow | null }) {
  const { t } = useI18n();
  const [preview, setPreview] = useState<EntryPreview | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);
  const [mode, setMode] = useState<"main" | "hex">("main");

  useEffect(() => {
    setPreview(null);
    setError("");
    setMode("main");
    if (!entry) return;
    let cancelled = false;
    setLoading(true);
    const timer = window.setTimeout(() => {
      api
        .readEntry(session, entry.index)
        .then((result) => {
          if (cancelled) return;
          setPreview(result);
          if (result.kind === "binary" && result.strings.length === 0) setMode("hex");
        })
        .catch((e) => {
          if (!cancelled) setError(errorMessage(e));
        })
        .finally(() => {
          if (!cancelled) setLoading(false);
        });
    }, 120);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [session, entry?.index]);

  if (!entry) return <p className="pane-empty">{t("preview.select")}</p>;
  if (error) return <p className="pane-empty error-text">{error}</p>;
  if (!preview) return <p className="pane-empty">{loading ? t("preview.reading") : ""}</p>;

  const mainLabel = preview.kind === "text" ? t("preview.text") : t("preview.strings");
  const mainContent =
    preview.kind === "text" ? (preview.text ?? "").slice(0, MAX_TEXT) : preview.strings.join("\n");
  const notes = [
    preview.note ? t(`note.${preview.note}` as MessageKey, { detail: preview.noteDetail ?? "" }) : null,
    preview.kind === "lua" && preview.luaDecoded ? t("preview.luaDecoded") : null,
    preview.truncated
      ? t("preview.truncated", { shown: formatBytes(PREVIEW_LIMIT), size: formatBytes(preview.size) })
      : null,
  ].filter(Boolean);
  const modeLabel = mode === "hex" ? t("preview.hex") : mainLabel;

  return (
    <div className="preview">
      <div className="preview-bar">
        <span className="muted preview-note">{notes.join(" ")}</span>
        <div className="segmented small" role="group" aria-label={t("preview.mode")}>
          <button type="button" aria-pressed={mode === "main"} onClick={() => setMode("main")}>{mainLabel}</button>
          <button type="button" aria-pressed={mode === "hex"} onClick={() => setMode("hex")}>{t("preview.hex")}</button>
        </div>
      </div>
      <pre className="code-view" tabIndex={0} aria-label={t("preview.label", { mode: modeLabel })}>
        {mode === "hex"
          ? preview.hex
          : mainContent || (preview.kind === "lua" ? t("preview.noLuaStrings") : t("preview.noStrings"))}
      </pre>
    </div>
  );
}

function PropertiesView({ entry, session }: { entry: EntryRow | null; session: Session }) {
  const { t } = useI18n();
  if (!entry) return <p className="pane-empty">{t("props.select")}</p>;
  const ratio = entry.size ? `${((entry.packedSize / entry.size) * 100).toFixed(1)}%` : "–";
  const rows: [MessageKey, string, boolean?][] = [
    ["props.name", fileName(entry.path)],
    ["props.entry", t("props.entryValue", { n: formatNumber(entry.index + 1), total: formatNumber(session.archive.fileCount) })],
    ["props.folder", parentPath(entry.path) || t("props.root")],
    ["props.offset", formatHex(entry.offset), true],
    ["props.size", t("props.sizeValue", { size: formatBytes(entry.size), bytes: formatNumber(entry.size) })],
    ["props.reserved", String(entry.unknown)],
    ["props.packed", `${formatBytes(entry.packedSize)} · ${ratio}`],
    ["props.secondOffset", String(entry.patchTargetOffset)],
    ["props.modified", entry.timestamp],
    ["props.patchTarget", entry.patchTargetPath ?? t("props.none")],
  ];
  return (
    <div className="properties">
      <dl className="property-grid">
        {rows.map(([label, value, mono]) => (
          <div key={label}>
            <dt>{t(label)}</dt>
            <dd className={mono ? "mono" : undefined}>{value}</dd>
          </div>
        ))}
      </dl>
      <div className="raw-name">
        <span className="muted">{entry.decoded ? t("props.rawName") : t("props.rawUndecodable")}</span>
        <code>{entry.rawNameHex}</code>
      </div>
    </div>
  );
}

function ProblemsView({
  problems,
  test,
  onOpen,
}: {
  problems: Problem[];
  test: TestState;
  onOpen: (problem: Problem) => void;
}) {
  const { t, tn } = useI18n();
  let summary = t("problems.notTested");
  if (test.kind === "running") summary = t("problems.testing");
  if (test.kind === "done") {
    const o = test.outcome;
    summary = o.valid
      ? t("problems.passed", { time: test.at, n: formatNumber(o.entriesDecompressed) }) +
        (o.warningCount ? t("problems.warningsNote") : "")
      : t("problems.failed", { time: test.at, errors: tn("count.errors", o.errorCount) });
    const listed = o.messages.length;
    const total = o.errorCount + o.warningCount;
    if (listed < total) summary += t("problems.partial", { listed: formatNumber(listed), total: formatNumber(total) });
  }
  return (
    <div className="problems">
      <p className="muted problems-summary">{summary}</p>
      {problems.length === 0 ? (
        test.kind === "done" && <p className="pane-empty">{t("problems.none")}</p>
      ) : (
        <ul className="problem-list">
          {problems.map((problem) => (
            <li key={problem.id}>
              <button type="button" onClick={() => onOpen(problem)} disabled={problem.entry === null} title={problem.text}>
                <Icon name={problem.severity === "error" ? "error" : "warning"} size={14} className={problem.severity} />
                <span className="problem-source">{t(`source.${problem.source}`)}</span>
                <span className="problem-path">{problem.path ?? problem.text}</span>
                {problem.path && <span className="muted problem-text">{problem.text}</span>}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
