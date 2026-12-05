import { useDeferredValue, useEffect, useRef, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { BatchExtractDialog, MessageBox } from "./components/Dialogs";
import type { BatchRequest } from "./components/Dialogs";
import { DetailsPane } from "./components/DetailsPane";
import { ExtractPopover } from "./components/ExtractPopover";
import type { ExtractRequest } from "./components/ExtractPopover";
import { FileList } from "./components/FileList";
import type { Selection } from "./components/FileList";
import { FolderTree } from "./components/FolderTree";
import { Icon } from "./components/icons";
import { MenuBar } from "./components/Menu";
import type { MenuEntry, MenuSpec } from "./components/Menu";
import { StartScreen } from "./components/StartScreen";
import { StatusBar } from "./components/StatusBar";
import { LANGUAGE_NAMES, useI18n } from "./i18n";
import type { Language, LanguageChoice } from "./i18n";
import type { MessageKey } from "./i18n/en";
import { api, errorMessage } from "./lib/api";
import { fileName, formatBytes } from "./lib/format";
import { clearRecent, recentArchives, rememberArchive, rememberOutput } from "./lib/recent";
import { applyTheme, storedTheme } from "./lib/theme";
import type { ThemeChoice } from "./lib/theme";
import { useFolderListing } from "./lib/useFolderListing";
import type {
  Activity,
  DetailsTab,
  ExtractScope,
  Problem,
  Session,
  SortKey,
  SortState,
  TestState,
} from "./types";

const ENCODINGS: { value: string; label: string; long: MessageKey }[] = [
  { value: "gbk", label: "GBK", long: "encoding.gbk" },
  { value: "utf-8", label: "UTF-8", long: "encoding.utf8" },
  { value: "big5", label: "Big5", long: "encoding.big5" },
  { value: "windows-1254", label: "Windows-1254", long: "encoding.win1254" },
];
const THEMES: { value: ThemeChoice; label: MessageKey }[] = [
  { value: "system", label: "theme.system" },
  { value: "light", label: "theme.light" },
  { value: "dark", label: "theme.dark" },
];
const LANGUAGES: Language[] = ["en", "zh-CN"];
const DEFAULT_SORT: SortState = { key: "path", descending: false };
/** Columns whose first click sorts largest or newest first. */
const DESCENDING_FIRST: ReadonlySet<SortKey> = new Set(["size", "packed", "ratio", "modified"]);

const parentFolder = (folder: string) => folder.split("/").slice(0, -1).join("/");
const lastSegment = (folder: string) => folder.split("/").at(-1) ?? folder;
const clock = () => new Date().toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });

function App() {
  const { t, tn, choice: languageChoice, setChoice: setLanguageChoice } = useI18n();
  const [theme, setTheme] = useState<ThemeChoice>(storedTheme);
  const [encoding, setEncoding] = useState("gbk");
  /** null: detect the profile for each archive; "" generic; else an id or JSON path. */
  const [profileChoice, setProfileChoice] = useState<string | null>(null);
  const [profiles, setProfiles] = useState<string[]>([]);
  const [session, setSession] = useState<Session | null>(null);
  const [folder, setFolder] = useState("");
  const [query, setQuery] = useState("");
  const deferredQuery = useDeferredValue(query);
  const [sort, setSort] = useState<SortState>(DEFAULT_SORT);
  const [selection, setSelection] = useState<Selection>(null);
  const [tab, setTab] = useState<DetailsTab>("preview");
  const [test, setTest] = useState<TestState>({ kind: "none" });
  const [problems, setProblems] = useState<Problem[]>([]);
  const [activity, setActivity] = useState<Activity>(null);
  const [busy, setBusy] = useState(false);
  const [extractScope, setExtractScope] = useState<ExtractScope | null>(null);
  const [folderFiles, setFolderFiles] = useState<number | null>(null);
  const [batchOpen, setBatchOpen] = useState(false);
  const [message, setMessage] = useState<{ title: string; text: string } | null>(null);
  const [recents, setRecents] = useState(recentArchives);
  const [deterministic, setDeterministic] = useState(true);
  const [dragActive, setDragActive] = useState(false);
  const filterInput = useRef<HTMLInputElement>(null);
  const problemId = useRef(0);
  const sessionRef = useRef<Session | null>(null);
  sessionRef.current = session;

  const listing = useFolderListing(session, folder, deferredQuery, sort);
  const entry = selection?.kind === "file" ? selection.entry : null;

  useEffect(() => applyTheme(theme), [theme]);
  useEffect(() => {
    api.listProfiles().then(setProfiles).catch(() => setProfiles([]));
  }, []);

  useEffect(() => {
    const title = session ? t("window.title", { name: fileName(session.archive.path) }) : t("app.name");
    document.title = title;
    getCurrentWindow().setTitle(title).catch(() => {});
  }, [session, t]);

  // "This folder" in the Extract popover counts every file below the folder.
  useEffect(() => {
    setFolderFiles(null);
    if (!session || !folder) return;
    let cancelled = false;
    api
      .listFolder(session, parentFolder(folder), "", 0, 1, DEFAULT_SORT)
      .then((page) => {
        if (!cancelled) setFolderFiles(page.folders.find((f) => f.path === folder)?.files ?? null);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [session, folder]);

  const openArchive = async (path: string, overrides: { encoding?: string; profileChoice?: string | null } = {}) => {
    if (busy) return;
    const enc = overrides.encoding ?? encoding;
    const choice = "profileChoice" in overrides ? (overrides.profileChoice ?? null) : profileChoice;
    setBusy(true);
    setActivity({ kind: "running", label: t("activity.opening", { name: fileName(path) }), progress: null });
    try {
      let profile = choice ?? "";
      let detected = false;
      if (choice === null) {
        const found = await api.defaults(path, "");
        if (found.suggestedProfile) {
          profile = found.suggestedProfile;
          detected = true;
        }
      }
      const archive = await api.inspect(path, enc, profile);
      const defaults = await api.defaults(path, profile);
      const reopened = sessionRef.current?.archive.path === path;
      setSession({
        archive,
        encoding: enc,
        profile,
        profileDetected: detected,
        profileHasLua: defaults.profileHasLua,
        assetsRoot: defaults.assetsRoot,
        suggestedOutput: defaults.suggestedOutput,
      });
      setSelection(null);
      setTest({ kind: "none" });
      setProblems([]);
      setExtractScope(null);
      if (!reopened) {
        setFolder("");
        setQuery("");
        setSort(DEFAULT_SORT);
      }
      setActivity(null);
      setRecents(
        rememberArchive({ path, size: archive.archiveSize, files: archive.fileCount, profile, openedAt: Date.now() }),
      );
    } catch (e) {
      setActivity(null);
      setMessage({ title: t("error.openFailed", { name: fileName(path) }), text: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  };

  const chooseArchive = async () => {
    if (busy) return;
    const path = await open({
      title: t("dialog.openArchive"),
      filters: [
        { name: t("dialog.archives"), extensions: ["package", "patch"] },
        { name: t("dialog.allFiles"), extensions: ["*"] },
      ],
    });
    if (typeof path === "string") await openArchive(path);
  };

  const closeArchive = () => {
    setSession(null);
    setSelection(null);
    setFolder("");
    setQuery("");
    setTest({ kind: "none" });
    setProblems([]);
    setActivity(null);
    setExtractScope(null);
  };

  const replaceProblems = (source: Problem["source"], next: Omit<Problem, "id" | "source">[]) =>
    setProblems((before) => [
      ...before.filter((p) => p.source !== source),
      ...next.map((p) => ({ ...p, source, id: ++problemId.current })),
    ]);

  const runTest = async () => {
    if (!session || test.kind === "running") return;
    const tested = session;
    setTest({ kind: "running" });
    try {
      const outcome = await api.verify(tested);
      if (sessionRef.current !== tested) return;
      setTest({ kind: "done", outcome, at: clock() });
      replaceProblems(
        "Test",
        outcome.messages.map((m) => ({ severity: m.severity, text: m.text, path: m.path, entry: m.entry })),
      );
      if (!outcome.valid) setTab("problems");
    } catch (e) {
      if (sessionRef.current !== tested) return;
      setTest({ kind: "none" });
      setMessage({ title: t("error.testStopped"), text: errorMessage(e) });
    }
  };

  const startExtract = async (request: ExtractRequest) => {
    if (!session || busy) return;
    setExtractScope(null);
    if ((request.scope === "selected" && !entry) || (request.scope === "folder" && !folder)) return;
    setBusy(true);
    rememberOutput(session.archive.path, request.output);
    const label =
      request.scope === "folder"
        ? t("activity.extractingName", { name: lastSegment(folder) })
        : request.scope === "selected" && entry
          ? t("activity.extractingName", { name: fileName(entry.path) })
          : t("activity.extracting");
    setActivity({ kind: "running", label, progress: null });
    try {
      const report = await api.extract(
        {
          path: session.archive.path,
          outputDirectory: request.output,
          encoding: session.encoding,
          profile: session.profile,
          jobs: request.jobs,
          analysisDir: request.analysisDir,
          assetsRoot: request.assetsRoot,
          unluac: request.unluac,
          selection: request.scope === "selected" && entry ? [entry.index] : null,
          folder: request.scope === "folder" ? folder : null,
        },
        (p) => setActivity({ kind: "running", label, progress: { completed: p.completed, total: p.total } }),
      );
      replaceProblems(
        "Extract",
        report.errors.map((text) => ({ severity: "error", text, path: null, entry: null })),
      );
      setActivity({
        kind: "extracted",
        files: report.files_extracted,
        bytes: report.bytes_extracted,
        decoded: report.files_analyzed,
        errors: report.errors.length,
        folder: request.output,
      });
      if (report.errors.length) setTab("problems");
      if (request.openWhenDone) api.reveal(request.output).catch(() => {});
    } catch (e) {
      setActivity({ kind: "failed", label: t("activity.extractFailed"), message: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  };

  const startBatch = async (request: BatchRequest) => {
    setBatchOpen(false);
    setBusy(true);
    const label = t("activity.extractingBatch", { name: fileName(request.source) });
    setActivity({ kind: "running", label, progress: null });
    try {
      const report = await api.extract(
        {
          path: request.source,
          outputDirectory: request.output,
          encoding: session?.encoding ?? encoding,
          profile: request.profile,
          batch: true,
          analysisDir: request.analysisDir,
          assetsRoot: request.assetsRoot,
        },
        (p) =>
          setActivity({
            kind: "running",
            label: t("activity.batchProgress", { label, n: p.archive_number, total: p.archive_count }),
            progress: { completed: p.completed, total: p.total },
          }),
      );
      replaceProblems(
        "Extract",
        report.errors.map((text) => ({ severity: "error", text, path: null, entry: null })),
      );
      setActivity({
        kind: "extracted",
        files: report.files_extracted,
        bytes: report.bytes_extracted,
        decoded: report.files_analyzed,
        errors: report.errors.length,
        folder: request.output,
      });
    } catch (e) {
      setActivity({ kind: "failed", label: t("activity.extractFailed"), message: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  };

  const runBuild = async (repack: boolean) => {
    if (busy || (repack && !session)) return;
    const input = await open({
      directory: true,
      title: repack ? t("dialog.chooseEdited") : t("dialog.choosePack"),
    });
    if (typeof input !== "string") return;
    const source = session ? fileName(session.archive.path) : "archive.package";
    const dot = source.lastIndexOf(".");
    const rebuilt = dot > 0 ? `${source.slice(0, dot)}-rebuilt${source.slice(dot)}` : `${source}-rebuilt`;
    const output = await save({
      title: repack ? t("dialog.saveRebuilt") : t("dialog.saveNew"),
      defaultPath: repack ? rebuilt : `${fileName(input)}.package`,
      filters: [{ name: t("dialog.archiveType"), extensions: ["package", "patch"] }],
    });
    if (typeof output !== "string") return;
    setBusy(true);
    setActivity({ kind: "running", label: repack ? t("activity.repacking") : t("activity.creating"), progress: null });
    try {
      const count =
        repack && session
          ? await api.repack(session, input, output, deterministic)
          : await api.pack(input, output, session?.encoding ?? encoding, session?.profile ?? profileChoice ?? "", deterministic);
      setActivity({
        kind: "built",
        label: t(repack ? "activity.repackedTo" : "activity.created", { name: fileName(output) }),
        path: output,
        count,
      });
    } catch (e) {
      setActivity({ kind: "failed", label: repack ? t("activity.repackFailed") : t("activity.packFailed"), message: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  };

  const changeEncoding = (value: string) => {
    setEncoding(value);
    if (session) void openArchive(session.archive.path, { encoding: value });
  };

  const changeProfile = (choice: string | null) => {
    setProfileChoice(choice);
    if (session) void openArchive(session.archive.path, { profileChoice: choice });
  };

  const profileFromFile = async () => {
    const file = await open({ title: t("dialog.openProfile"), filters: [{ name: t("dialog.profileType"), extensions: ["json"] }] });
    if (typeof file === "string") changeProfile(file);
  };

  const navigate = (next: string) => {
    setFolder(next);
    setQuery("");
    setSelection(null);
  };

  const openProblem = async (problem: Problem) => {
    if (!session || problem.entry === null) return;
    try {
      const found = await api.getEntry(session, problem.entry);
      if (sessionRef.current !== session) return;
      const parts = found.path.split(/[\\/]/).filter(Boolean);
      setFolder(parts.slice(0, -1).join("/"));
      setQuery("");
      setSelection({ kind: "file", entry: found });
    } catch (e) {
      if (sessionRef.current === session) setMessage({ title: t("error.entryNotFound"), text: errorMessage(e) });
    }
  };

  const copySelectedPath = () => {
    if (entry) navigator.clipboard.writeText(entry.path).catch(() => {});
  };

  const changeSort = (key: SortKey) =>
    setSort((current) =>
      current.key === key ? { key, descending: !current.descending } : { key, descending: DESCENDING_FIRST.has(key) },
    );

  // Shortcuts and drag-and-drop use the latest handlers through a ref.
  const handlers = useRef({ chooseArchive, runTest, openArchive, copySelectedPath });
  handlers.current = { chooseArchive, runTest, openArchive, copySelectedPath };
  const canExtract = Boolean(session) && !busy;
  const canExtractRef = useRef(canExtract);
  canExtractRef.current = canExtract;

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const ctrl = event.ctrlKey || event.metaKey;
      if (!ctrl) return;
      const key = event.key.toLowerCase();
      if (key === "o") {
        event.preventDefault();
        void handlers.current.chooseArchive();
      } else if (key === "e" && canExtractRef.current) {
        event.preventDefault();
        setExtractScope("all");
      } else if (key === "t") {
        event.preventDefault();
        void handlers.current.runTest();
      } else if (key === "f") {
        event.preventDefault();
        filterInput.current?.focus();
        filterInput.current?.select();
      } else if (key === "c" && event.shiftKey) {
        event.preventDefault();
        handlers.current.copySelectedPath();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    getCurrentWebview()
      .onDragDropEvent((event) => {
        const payload = event.payload;
        if (payload.type === "enter" || payload.type === "over") setDragActive(true);
        else if (payload.type === "leave") setDragActive(false);
        else if (payload.type === "drop") {
          setDragActive(false);
          if (payload.paths[0]) void handlers.current.openArchive(payload.paths[0]);
        }
      })
      .then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      })
      .catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  // Menus ------------------------------------------------------------------
  const encodingItems: MenuEntry[] = ENCODINGS.map((e) => ({
    label: t(e.long),
    checked: (session?.encoding ?? encoding) === e.value,
    onSelect: () => changeEncoding(e.value),
  }));
  const activeProfile = session?.profile ?? profileChoice ?? "";
  const profileItems: MenuEntry[] = [
    { label: t("profile.auto"), checked: profileChoice === null, onSelect: () => changeProfile(null) },
    { label: t("profile.generic"), checked: profileChoice === "", onSelect: () => changeProfile("") },
    ...profiles.map((id) => ({ label: id, checked: profileChoice === id, onSelect: () => changeProfile(id) })),
    { kind: "separator" },
    { label: t("profile.fromFile"), onSelect: () => void profileFromFile() },
  ];
  const menus: MenuSpec[] = [
    {
      label: t("menu.file"),
      items: [
        { label: t("menu.open"), shortcut: "Ctrl+O", disabled: busy, onSelect: () => void chooseArchive() },
        { label: t("menu.close"), disabled: !session || busy, onSelect: closeArchive },
        ...(recents.length
          ? ([
              { kind: "separator" },
              { kind: "header", label: t("menu.recent") },
              ...recents.slice(0, 6).map((r) => ({
                label: fileName(r.path),
                disabled: busy,
                onSelect: () => void openArchive(r.path),
              })),
            ] as MenuEntry[])
          : []),
      ],
    },
    {
      label: t("menu.edit"),
      items: [
        { label: t("menu.copyPath"), shortcut: "Ctrl+Shift+C", disabled: !entry, onSelect: copySelectedPath },
        { label: t("menu.filter"), shortcut: "Ctrl+F", disabled: !session, onSelect: () => filterInput.current?.focus() },
      ],
    },
    {
      label: t("menu.view"),
      items: [
        { kind: "header", label: t("menu.language") },
        ...(["system", ...LANGUAGES] as LanguageChoice[]).map((value) => ({
          label: value === "system" ? t("language.system") : LANGUAGE_NAMES[value],
          checked: languageChoice === value,
          onSelect: () => setLanguageChoice(value),
        })),
        { kind: "separator" },
        { kind: "header", label: t("menu.theme") },
        ...THEMES.map((item) => ({ label: t(item.label), checked: theme === item.value, onSelect: () => setTheme(item.value) })),
        { kind: "separator" },
        { kind: "header", label: t("menu.encoding") },
        ...encodingItems,
        { kind: "separator" },
        { kind: "header", label: t("menu.profile") },
        ...profileItems,
      ],
    },
    {
      label: t("menu.archive"),
      items: [
        { label: t("menu.extract"), shortcut: "Ctrl+E", disabled: !canExtract, onSelect: () => setExtractScope("all") },
        { label: t("menu.test"), shortcut: "Ctrl+T", disabled: !session || test.kind === "running", onSelect: () => void runTest() },
        { kind: "separator" },
        { label: t("menu.repack"), disabled: !session || busy, onSelect: () => void runBuild(true) },
        { label: t("menu.newArchive"), disabled: busy, onSelect: () => void runBuild(false) },
        { label: t("menu.batch"), disabled: busy, onSelect: () => setBatchOpen(true) },
        { kind: "separator" },
        { label: t("menu.fixedTimestamps"), checked: deterministic, onSelect: () => setDeterministic(!deterministic) },
      ],
    },
  ];

  // Status bar -------------------------------------------------------------
  const page = listing.page;
  const itemCount = page ? (deferredQuery.trim() ? page.filtered : page.folders.length + page.filtered) : 0;
  const itemsText = tn("count.items", itemCount);
  const itemsLabel = entry ? t("status.selected", { items: itemsText, size: formatBytes(entry.size) }) : itemsText;
  const encodingLabel = ENCODINGS.find((e) => e.value === (session?.encoding ?? encoding))?.label ?? encoding;
  const profileName = (selector: string) => (selector ? fileName(selector) : t("profile.generic"));
  const profileLabel = session
    ? t(session.profileDetected ? "status.profileDetected" : "status.profile", { name: profileName(session.profile) })
    : profileChoice === null
      ? t("status.profileAuto")
      : t("status.profile", { name: profileName(activeProfile) });

  return (
    <div className="app">
      <MenuBar menus={menus} label={t("menu.bar")} />

      <div className="toolbar" role="toolbar" aria-label={t("toolbar.label")}>
        <button type="button" className="tool-button" title={t("toolbar.openTitle")} disabled={busy} onClick={() => void chooseArchive()}>
          <Icon name="open" />
          {t("toolbar.open")}
        </button>
        <div className="extract-anchor">
          <button
            type="button"
            className="tool-button primary"
            data-extract-trigger
            title={t("toolbar.extractTitle")}
            aria-haspopup="dialog"
            aria-expanded={extractScope !== null}
            disabled={!canExtract}
            onClick={() => setExtractScope(extractScope ? null : "all")}
          >
            <Icon name="extract" />
            {t("toolbar.extract")}
          </button>
          {extractScope && session && (
            <ExtractPopover
              key={`${session.archive.path}:${extractScope}`}
              session={session}
              folder={folder}
              folderFiles={folderFiles}
              entry={entry}
              initialScope={extractScope}
              onClose={() => setExtractScope(null)}
              onStart={(request) => void startExtract(request)}
            />
          )}
        </div>
        <button type="button" className="tool-button" title={t("toolbar.testTitle")} disabled={!session || test.kind === "running"} onClick={() => void runTest()}>
          <Icon name="test" />
          {t("toolbar.test")}
        </button>
        <span className="tool-sep" aria-hidden="true" />
        <button type="button" className="tool-button" title={t("toolbar.repackTitle")} disabled={!session || busy} onClick={() => void runBuild(true)}>
          <Icon name="repack" />
          {t("toolbar.repack")}
        </button>
        <button type="button" className="tool-button" title={t("toolbar.newTitle")} disabled={busy} onClick={() => void runBuild(false)}>
          <Icon name="newArchive" />
          {t("toolbar.new")}
        </button>
        <span className="spacer" />
        <label className="filter-field">
          <Icon name="search" size={14} />
          <span className="sr-only">{t("filter.label")}</span>
          <input
            ref={filterInput}
            value={query}
            disabled={!session}
            placeholder={folder ? t("filter.placeholderIn", { folder: lastSegment(folder) }) : t("filter.placeholder")}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Escape" && query) {
                event.preventDefault();
                setQuery("");
              } else if (event.key === "ArrowDown") {
                event.preventDefault();
                document.querySelector<HTMLElement>('.file-table tbody tr[tabindex="0"]')?.focus();
              }
            }}
          />
          <kbd>Ctrl F</kbd>
        </label>
      </div>

      {session ? (
        <div className="workspace">
          <div className="browser-row">
            <FolderTree
              key={`${session.archive.path}|${session.encoding}|${session.profile}`}
              session={session}
              folder={folder}
              onNavigate={navigate}
            />
            <FileList
              session={session}
              folder={folder}
              query={deferredQuery}
              sort={sort}
              onSort={changeSort}
              page={listing.page}
              loading={listing.loading}
              loadingMore={listing.loadingMore}
              onLoadMore={listing.loadMore}
              error={listing.error}
              selection={selection}
              onSelect={setSelection}
              onOpenFolder={navigate}
              onActivateFile={() => setTab("preview")}
              onUp={() => folder && navigate(parentFolder(folder))}
            />
          </div>
          <DetailsPane
            session={session}
            selection={selection}
            tab={tab}
            onTab={setTab}
            problems={problems}
            test={test}
            onOpenProblem={(p) => void openProblem(p)}
            onExtractFile={() => setExtractScope("selected")}
          />
        </div>
      ) : (
        <StartScreen
          recents={recents}
          dragActive={dragActive}
          busy={busy}
          onOpenRecent={(path) => void openArchive(path)}
          onClearRecent={() => setRecents(clearRecent())}
        />
      )}

      <StatusBar
        session={session}
        itemsLabel={itemsLabel}
        test={test}
        activity={activity}
        onShowProblems={() =>
          session
            ? setTab("problems")
            : setMessage({ title: t("tab.problems"), text: problems.map((p) => p.text).join("\n") })
        }
        onReveal={(path) => api.reveal(path).catch((e) => setMessage({ title: t("error.revealFailed"), text: errorMessage(e) }))}
        onOpenArchive={(path) => void openArchive(path)}
        encodingLabel={encodingLabel}
        encodingItems={encodingItems}
        profileLabel={profileLabel}
        profileItems={profileItems}
      />

      {dragActive && session && <div className="drop-overlay" aria-hidden="true">{t("drop.overlay")}</div>}
      {batchOpen && (
        <BatchExtractDialog profile={profileChoice} onClose={() => setBatchOpen(false)} onStart={(r) => void startBatch(r)} />
      )}
      {message && <MessageBox title={message.title} text={message.text} onClose={() => setMessage(null)} />}
    </div>
  );
}

export default App;
