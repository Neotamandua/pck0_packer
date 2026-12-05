import { useEffect, useRef } from "react";
import type { KeyboardEvent } from "react";
import { useI18n } from "../i18n";
import type { MessageKey } from "../i18n/en";
import { fileName, formatBytes, formatHex, formatNumber } from "../lib/format";
import type { EntryRow, FolderPage, FolderRow, Session, SortKey, SortState } from "../types";
import { Icon } from "./icons";

export type Selection = { kind: "file"; entry: EntryRow } | { kind: "folder"; folder: FolderRow } | null;

type Row =
  | { kind: "folder"; key: string; folder: FolderRow }
  | { kind: "file"; key: string; entry: EntryRow; name: string };

export const selectionKey = (selection: Selection) =>
  !selection ? "" : selection.kind === "file" ? `e${selection.entry.index}` : `f${selection.folder.path}`;

const segments = (path: string) => path.split(/[\\/]/).filter(Boolean);

/** Name of a file relative to the listed folder ("a.lua", or "sub/a.lua" in filter results). */
function relativeName(path: string, folder: string) {
  const parts = segments(path);
  return parts.slice(segments(folder).length).join("/") || fileName(path);
}

const COLUMNS: { key: SortKey; label: MessageKey; className?: string }[] = [
  { key: "path", label: "col.name" },
  { key: "size", label: "col.size", className: "num" },
  { key: "packed", label: "col.packed", className: "num packed-col" },
  { key: "ratio", label: "col.ratio", className: "ratio-col" },
  { key: "modified", label: "col.modified", className: "date-col" },
  { key: "offset", label: "col.offset", className: "num offset-col" },
];

export function FileList({
  session,
  folder,
  query,
  sort,
  onSort,
  page,
  loading,
  loadingMore,
  onLoadMore,
  error,
  selection,
  onSelect,
  onOpenFolder,
  onActivateFile,
  onUp,
}: {
  session: Session;
  folder: string;
  query: string;
  sort: SortState;
  onSort: (key: SortKey) => void;
  page: FolderPage | null;
  loading: boolean;
  loadingMore: boolean;
  onLoadMore: () => void;
  error: string | null;
  selection: Selection;
  onSelect: (selection: Selection) => void;
  onOpenFolder: (path: string) => void;
  onActivateFile: () => void;
  onUp: () => void;
}) {
  const { t, tn } = useI18n();
  const frame = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLTableSectionElement>(null);
  const sentinel = useRef<HTMLDivElement>(null);
  const loadMore = useRef(onLoadMore);
  loadMore.current = onLoadMore;

  const filtering = Boolean(query.trim());
  const rows: Row[] = [
    ...(filtering ? [] : (page?.folders ?? [])).map(
      (f): Row => ({ kind: "folder", key: `f${f.path}`, folder: f }),
    ),
    ...(page?.items ?? []).map(
      (entry): Row => ({ kind: "file", key: `e${entry.index}`, entry, name: relativeName(entry.path, folder) }),
    ),
  ];
  const hasMore = Boolean(page && page.items.length < page.filtered);
  const selected = selectionKey(selection);
  const selectedPosition = rows.findIndex((r) => r.key === selected);

  useEffect(() => {
    const target = sentinel.current;
    if (!target || !frame.current || !hasMore) return;
    const observer = new IntersectionObserver(
      (records) => {
        if (records.some((r) => r.isIntersecting)) loadMore.current();
      },
      { root: frame.current, rootMargin: "0px 0px 400px 0px" },
    );
    observer.observe(target);
    return () => observer.disconnect();
  }, [hasMore, rows.length]);

  useEffect(() => {
    frame.current?.scrollTo({ top: 0 });
  }, [folder, query, sort.key, sort.descending, session]);

  const select = (row: Row) =>
    onSelect(row.kind === "file" ? { kind: "file", entry: row.entry } : { kind: "folder", folder: row.folder });

  const focusRow = (position: number) => {
    if (!rows.length) return;
    const target = Math.max(0, Math.min(rows.length - 1, position));
    const element = body.current?.querySelector<HTMLTableRowElement>(`tr[data-position="${target}"]`);
    element?.focus({ preventScroll: true });
    element?.scrollIntoView({ block: "nearest" });
    select(rows[target]);
  };

  const keyDown = (event: KeyboardEvent<HTMLTableRowElement>, row: Row, position: number) => {
    const moves: Record<string, number> = {
      ArrowDown: position + 1,
      ArrowUp: position - 1,
      PageDown: position + 15,
      PageUp: position - 15,
      Home: 0,
      End: rows.length - 1,
    };
    if (event.key in moves && !event.altKey) {
      event.preventDefault();
      focusRow(moves[event.key]);
    } else if (event.key === "Enter") {
      event.preventDefault();
      if (row.kind === "folder") onOpenFolder(row.folder.path);
      else onActivateFile();
    } else if (event.key === "Backspace" || (event.key === "ArrowUp" && event.altKey)) {
      event.preventDefault();
      onUp();
    }
  };

  const crumbs = segments(folder);

  return (
    <section className="panel files-panel" aria-label={t("files.label")}>
      <div className="files-header">
        <button type="button" className="icon-button" aria-label={t("files.up")} title={t("files.up")} disabled={!folder} onClick={onUp}>
          <Icon name="up" size={14} />
        </button>
        <nav className="crumbs" aria-label={t("files.location")}>
          <button type="button" onClick={() => onOpenFolder("")} aria-current={!folder ? "location" : undefined}>
            {fileName(session.archive.path)}
          </button>
          {crumbs.map((name, i) => {
            const path = crumbs.slice(0, i + 1).join("/");
            return (
              <span key={path} className="crumb">
                <span className="crumb-sep" aria-hidden="true">/</span>
                <button type="button" onClick={() => onOpenFolder(path)} aria-current={path === folder ? "location" : undefined}>
                  {name}
                </button>
              </span>
            );
          })}
        </nav>
        {filtering && page && (
          <span className="match-count" aria-live="polite">
            {loading ? t("files.searching") : tn("count.matches", page.filtered)}
          </span>
        )}
      </div>

      <div className="table-frame" ref={frame}>
        <table className="file-table">
          <thead>
            <tr>
              {COLUMNS.map((column) => {
                const active = sort.key === column.key;
                return (
                  <th
                    key={column.key}
                    scope="col"
                    className={column.className}
                    aria-sort={active ? (sort.descending ? "descending" : "ascending") : "none"}
                  >
                    <button type="button" className="sort-button" onClick={() => onSort(column.key)}>
                      {t(column.label)}
                      <span className="sort-arrow" aria-hidden="true">
                        {active ? (sort.descending ? "↓" : "↑") : ""}
                      </span>
                    </button>
                  </th>
                );
              })}
            </tr>
          </thead>
          <tbody ref={body} className={loading ? "is-loading" : ""}>
            {rows.map((row, position) => {
              const isSelected = position === selectedPosition;
              const focusable = selectedPosition >= 0 ? isSelected : position === 0;
              const common = {
                "data-position": position,
                tabIndex: focusable ? 0 : -1,
                "aria-selected": isSelected,
                onClick: () => select(row),
                onKeyDown: (event: KeyboardEvent<HTMLTableRowElement>) => keyDown(event, row, position),
              };
              if (row.kind === "folder") {
                return (
                  <tr key={row.key} {...common} onDoubleClick={() => onOpenFolder(row.folder.path)}>
                    <td>
                      <span className="name-cell">
                        <Icon name="folder" className="folder-icon" />
                        {row.folder.name}
                      </span>
                    </td>
                    <td className="num muted" colSpan={2}>{tn("count.files", row.folder.files)}</td>
                    <td className="ratio-col" />
                    <td className="date-col" />
                    <td className="num offset-col" />
                  </tr>
                );
              }
              const { entry } = row;
              const ratio = entry.size ? Math.round((entry.packedSize / entry.size) * 100) : 100;
              return (
                <tr key={row.key} {...common} onDoubleClick={onActivateFile}>
                  <td title={entry.path}>
                    <span className="name-cell">
                      <Icon name={/\.lua$/i.test(entry.path) ? "script" : "file"} className="file-icon" />
                      <span className="name-text">{row.name}</span>
                      {!entry.decoded && <span className="badge-warn" title={t("files.undecodable")}>?</span>}
                    </span>
                  </td>
                  <td className="num">{formatBytes(entry.size)}</td>
                  <td className="num muted">{formatBytes(entry.packedSize)}</td>
                  <td className="ratio-col">
                    <span className="ratio">
                      <span className="ratio-track" aria-hidden="true">
                        <span style={{ width: `${Math.min(100, ratio)}%` }} />
                      </span>
                      {ratio}%
                    </span>
                  </td>
                  <td className="date-col muted">{entry.timestamp.slice(0, 16)}</td>
                  <td className="num offset-col mono muted">{formatHex(entry.offset)}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
        {hasMore && (
          <div ref={sentinel} className="list-sentinel" aria-hidden="true">
            {loadingMore
              ? t("files.loadingMore")
              : t("files.loaded", { n: formatNumber(page?.items.length ?? 0), total: formatNumber(page?.filtered ?? 0) })}
          </div>
        )}
        {error && <div className="empty-list error-text" role="alert">{error}</div>}
        {!loading && !error && page && rows.length === 0 && (
          <div className="empty-list">{filtering ? t("files.noMatch", { query: query.trim() }) : t("files.empty")}</div>
        )}
      </div>
    </section>
  );
}
