/** Recently opened archives and per-archive extraction folders, kept in localStorage. */
export interface RecentArchive {
  path: string;
  size: number;
  files: number;
  profile: string;
  openedAt: number;
}

const RECENT_KEY = "pck0-workbench-recent";
const OUTPUT_KEY = "pck0-workbench-outputs";
const MAX_RECENT = 8;

function read<T>(key: string, fallback: T): T {
  try {
    const value = window.localStorage.getItem(key);
    return value ? (JSON.parse(value) as T) : fallback;
  } catch {
    return fallback;
  }
}

function write(key: string, value: unknown) {
  try {
    window.localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Without storage the lists last for this session only.
  }
}

export function recentArchives(): RecentArchive[] {
  const list = read<RecentArchive[]>(RECENT_KEY, []);
  return Array.isArray(list) ? list.filter((item) => typeof item?.path === "string") : [];
}

export function rememberArchive(item: RecentArchive): RecentArchive[] {
  const list = [item, ...recentArchives().filter((r) => r.path !== item.path)].slice(0, MAX_RECENT);
  write(RECENT_KEY, list);
  return list;
}

export function clearRecent(): RecentArchive[] {
  write(RECENT_KEY, []);
  return [];
}

export function rememberedOutput(archivePath: string): string | null {
  const map = read<Record<string, string>>(OUTPUT_KEY, {});
  return typeof map[archivePath] === "string" ? map[archivePath] : null;
}

export function rememberOutput(archivePath: string, folder: string) {
  write(OUTPUT_KEY, { ...read<Record<string, string>>(OUTPUT_KEY, {}), [archivePath]: folder });
}

/** "Today 12:41", "Yesterday", "3 Dec" (worded by `t`, dates in the given locale). */
export function describeTime(
  time: number,
  t: (key: "time.today" | "time.yesterday", vars?: Record<string, string>) => string,
  locale?: string,
  now = Date.now(),
): string {
  const date = new Date(time);
  const today = new Date(now);
  const sameDay = (a: Date, b: Date) => a.toDateString() === b.toDateString();
  if (sameDay(date, today)) {
    return t("time.today", { time: date.toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" }) });
  }
  const yesterday = new Date(today);
  yesterday.setDate(today.getDate() - 1);
  if (sameDay(date, yesterday)) return t("time.yesterday");
  return date.toLocaleDateString(locale, { day: "numeric", month: "short" });
}
