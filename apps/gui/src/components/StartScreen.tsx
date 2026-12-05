import { useI18n } from "../i18n";
import { fileName, formatBytes, parentPath } from "../lib/format";
import { describeTime } from "../lib/recent";
import type { RecentArchive } from "../lib/recent";
import { Icon } from "./icons";

/** Shown while no archive is open: a drop target and the recent archives. */
export function StartScreen({
  recents,
  dragActive,
  busy,
  onOpenRecent,
  onClearRecent,
}: {
  recents: RecentArchive[];
  dragActive: boolean;
  busy: boolean;
  onOpenRecent: (path: string) => void;
  onClearRecent: () => void;
}) {
  const { t, language } = useI18n();
  return (
    <main className="start-screen">
      <section className={`drop-zone ${dragActive ? "active" : ""}`} aria-labelledby="drop-title">
        <span className="drop-icon" aria-hidden="true">
          <Icon name="box" size={22} />
        </span>
        <h1 id="drop-title">{t("start.title")}</h1>
        <p className="muted">{t("start.drop")}</p>
      </section>

      {recents.length > 0 && (
        <section aria-labelledby="recent-title" className="recent">
          <div className="recent-head">
            <h2 id="recent-title">{t("start.recent")}</h2>
            <button type="button" className="text-button" onClick={onClearRecent}>
              {t("start.clear")}
            </button>
          </div>
          <ul className="panel recent-list">
            {recents.map((item) => (
              <li key={item.path}>
                <button type="button" disabled={busy} onClick={() => onOpenRecent(item.path)} title={item.path}>
                  <Icon name="box" size={18} className="accent" />
                  <span className="recent-name">
                    <b>{fileName(item.path)}</b>
                    <span className="muted">{parentPath(item.path)}</span>
                  </span>
                  {item.profile && <span className="chip">{fileName(item.profile)}</span>}
                  <span className="muted recent-size">{formatBytes(item.size)}</span>
                  <span className="muted recent-time">{describeTime(item.openedAt, t, language)}</span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
    </main>
  );
}
