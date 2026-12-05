import { useEffect, useRef, useState } from "react";
import type { KeyboardEvent, MouseEvent } from "react";
import { api } from "../lib/api";
import { useI18n } from "../i18n";
import { fileName } from "../lib/format";
import type { FolderRow, Session } from "../types";
import { Icon } from "./icons";

const BY_INDEX = { key: "index", descending: false } as const;

interface TreeRow {
  path: string;
  name: string;
  depth: number;
  expandable: boolean;
}

function ancestorsOf(folder: string): string[] {
  const parts = folder ? folder.split("/") : [];
  return ["", ...parts.map((_, i) => parts.slice(0, i + 1).join("/"))];
}

/** The archive's folders, loaded one level at a time as they are expanded. */
export function FolderTree({
  session,
  folder,
  onNavigate,
}: {
  session: Session;
  folder: string;
  onNavigate: (folder: string) => void;
}) {
  const { t } = useI18n();
  const [children, setChildren] = useState<Record<string, FolderRow[]>>({});
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set([""]));
  const requested = useRef(new Set<string>());
  const list = useRef<HTMLDivElement>(null);

  const load = (path: string) => {
    if (requested.current.has(path)) return;
    requested.current.add(path);
    api
      .listFolder(session, path, "", 0, 1, BY_INDEX)
      .then((page) => setChildren((c) => ({ ...c, [path]: page.folders })))
      .catch(() => setChildren((c) => ({ ...c, [path]: [] })));
  };

  // Show the current folder: expand and load every folder above it.
  useEffect(() => {
    const chain = ancestorsOf(folder);
    setExpanded((before) => {
      const next = new Set(before);
      chain.slice(0, -1).forEach((path) => next.add(path));
      return next;
    });
    chain.forEach(load);
    // load only reads refs and the session, which keys this component.
  }, [folder]);

  useEffect(() => {
    expanded.forEach(load);
  }, [expanded]);

  useEffect(() => {
    list.current
      ?.querySelector<HTMLElement>('[aria-selected="true"]')
      ?.scrollIntoView({ block: "nearest" });
  }, [folder, children]);

  const rows: TreeRow[] = [
    { path: "", name: fileName(session.archive.path), depth: 0, expandable: true },
  ];
  const walk = (path: string, depth: number) => {
    if (!expanded.has(path)) return;
    for (const child of Object.prototype.hasOwnProperty.call(children, path) ? children[path] : []) {
      rows.push({ path: child.path, name: child.name, depth, expandable: child.hasSubfolders });
      walk(child.path, depth + 1);
    }
  };
  walk("", 1);

  const toggle = (path: string) =>
    setExpanded((before) => {
      const next = new Set(before);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });

  const focusAt = (index: number) =>
    list.current?.querySelectorAll<HTMLButtonElement>("[role=treeitem]")[index]?.focus();

  const keyDown = (event: KeyboardEvent<HTMLButtonElement>, row: TreeRow, index: number) => {
    const open = expanded.has(row.path);
    const handled = () => event.preventDefault();
    switch (event.key) {
      case "ArrowDown":
        handled();
        focusAt(Math.min(rows.length - 1, index + 1));
        break;
      case "ArrowUp":
        handled();
        focusAt(Math.max(0, index - 1));
        break;
      case "ArrowRight":
        handled();
        if (row.expandable && !open) toggle(row.path);
        else focusAt(Math.min(rows.length - 1, index + 1));
        break;
      case "ArrowLeft":
        handled();
        if (row.expandable && open && row.path) toggle(row.path);
        else focusAt(rows.findIndex((r) => r.path === row.path.split("/").slice(0, -1).join("/")));
        break;
      case "Enter":
      case " ":
        handled();
        onNavigate(row.path);
        break;
    }
  };

  const click = (event: MouseEvent, row: TreeRow) => {
    if ((event.target as HTMLElement).closest(".tree-chevron")) {
      toggle(row.path);
      return;
    }
    onNavigate(row.path);
    if (row.expandable && !expanded.has(row.path)) toggle(row.path);
  };

  return (
    <nav className="folder-tree" aria-label={t("tree.label")}>
      <div role="tree" aria-label={t("tree.archive")} ref={list}>
        {rows.map((row, index) => {
          const selected = row.path === folder;
          const open = expanded.has(row.path);
          return (
            <button
              key={row.path || "/"}
              type="button"
              role="treeitem"
              aria-level={row.depth + 1}
              aria-expanded={row.expandable ? open : undefined}
              aria-selected={selected}
              tabIndex={selected ? 0 : -1}
              className="tree-row"
              style={{ paddingLeft: 6 + row.depth * 14 }}
              onClick={(event) => click(event, row)}
              onKeyDown={(event) => keyDown(event, row, index)}
              title={row.name}
            >
              <span className={`tree-chevron ${open ? "open" : ""} ${row.expandable ? "" : "hidden"}`}>
                <Icon name="chevron" size={10} />
              </span>
              <Icon name={row.depth === 0 ? "box" : "folder"} className="tree-icon" />
              <span className="tree-name">{row.name}</span>
            </button>
          );
        })}
      </div>
    </nav>
  );
}
