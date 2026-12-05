import { useI18n } from "../i18n";
import { formatBytes, formatNumber } from "../lib/format";
import type { Activity, Session, TestState } from "../types";
import { Icon } from "./icons";
import { MenuButton } from "./Menu";
import type { MenuEntry } from "./Menu";

/** One line for counts, the test state, the running command or its result, encoding and profile. */
export function StatusBar({
  session,
  itemsLabel,
  test,
  activity,
  onShowProblems,
  onReveal,
  onOpenArchive,
  encodingLabel,
  encodingItems,
  profileLabel,
  profileItems,
}: {
  session: Session | null;
  itemsLabel: string;
  test: TestState;
  activity: Activity;
  onShowProblems: () => void;
  onReveal: (path: string) => void;
  onOpenArchive: (path: string) => void;
  encodingLabel: string;
  encodingItems: MenuEntry[];
  profileLabel: string;
  profileItems: MenuEntry[];
}) {
  const { t, tn } = useI18n();
  return (
    <footer className="status-bar">
      {session && (
        <>
          <span className="status-seg">{itemsLabel}</span>
          <span className="status-sep" aria-hidden="true" />
          <span className="status-seg">
            {t("status.archive", {
              files: tn("count.files", session.archive.fileCount),
              unpacked: formatBytes(session.archive.uncompressedPayload),
              disk: formatBytes(session.archive.archiveSize),
            })}
          </span>
          <span className="status-sep" aria-hidden="true" />
          <TestSegment test={test} onShowProblems={onShowProblems} />
        </>
      )}
      {activity && (
        <>
          {session && <span className="status-sep" aria-hidden="true" />}
          <ActivitySegment activity={activity} onShowProblems={onShowProblems} onReveal={onReveal} onOpenArchive={onOpenArchive} />
        </>
      )}
      <span className="spacer" />
      <MenuButton className="status-button" label={encodingLabel} title={t("status.encodingTitle")} items={encodingItems} placement="above" />
      <MenuButton className="status-button" label={profileLabel} title={t("status.profileTitle")} items={profileItems} placement="above" />
    </footer>
  );
}

function TestSegment({ test, onShowProblems }: { test: TestState; onShowProblems: () => void }) {
  const { t, tn } = useI18n();
  if (test.kind === "none") return <span className="status-seg">{t("status.notTested")}</span>;
  if (test.kind === "running") {
    return (
      <span className="status-seg strong" role="status">
        {t("status.testing")}
        <span className="progress indeterminate" aria-hidden="true">
          <span />
        </span>
      </span>
    );
  }
  const { outcome } = test;
  return (
    <button type="button" className="status-button" onClick={onShowProblems} title={t("status.showProblems")}>
      <Icon name={outcome.valid ? "check" : "error"} size={12} className={outcome.valid ? "ok" : "error"} />
      {outcome.valid ? t("status.testPassed") : t("status.testFailed", { errors: tn("count.errors", outcome.errorCount) })}
    </button>
  );
}

function ActivitySegment({
  activity,
  onShowProblems,
  onReveal,
  onOpenArchive,
}: {
  activity: NonNullable<Activity>;
  onShowProblems: () => void;
  onReveal: (path: string) => void;
  onOpenArchive: (path: string) => void;
}) {
  const { t, tn } = useI18n();
  if (activity.kind === "running") {
    const { progress } = activity;
    const percent = progress && progress.total ? Math.round((progress.completed / progress.total) * 100) : null;
    const label =
      progress && progress.total > 0
        ? t("status.progress", {
            label: activity.label,
            done: formatNumber(progress.completed),
            total: formatNumber(progress.total),
          })
        : activity.label;
    return (
      <span className="status-seg strong" role="status">
        {label}
        <span
          className={`progress ${percent === null ? "indeterminate" : ""}`}
          role="progressbar"
          aria-label={activity.label}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={percent ?? undefined}
        >
          <span style={percent === null ? undefined : { width: `${percent}%` }} />
        </span>
      </span>
    );
  }
  if (activity.kind === "extracted") {
    const vars = { files: tn("count.files", activity.files), size: formatBytes(activity.bytes) };
    const summary = activity.decoded
      ? t("status.extractedDecoded", { ...vars, decoded: tn("count.decoded", activity.decoded) })
      : t("status.extracted", vars);
    return (
      <span className="status-seg strong">
        <Icon name={activity.errors ? "warning" : "check"} size={12} className={activity.errors ? "warn" : "ok"} />
        {activity.errors ? (
          <button type="button" className="status-link" onClick={onShowProblems}>
            {t("status.withErrors", { summary, errors: tn("count.errors", activity.errors) })}
          </button>
        ) : (
          summary
        )}
        <button type="button" className="status-link" onClick={() => onReveal(activity.folder)}>
          {t("status.openFolder")}
        </button>
      </span>
    );
  }
  if (activity.kind === "built") {
    return (
      <span className="status-seg strong">
        <Icon name="check" size={12} className="ok" />
        {t("status.built", { label: activity.label, files: tn("count.files", activity.count) })}
        <button type="button" className="status-link" onClick={() => onOpenArchive(activity.path)}>
          {t("status.openArchive")}
        </button>
      </span>
    );
  }
  return (
    <span className="status-seg strong error-text" title={activity.message}>
      <Icon name="error" size={12} className="error" />
      {t("status.failed", { label: activity.label, message: activity.message })}
    </span>
  );
}
