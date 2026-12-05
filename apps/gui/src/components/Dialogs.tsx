import { useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { useI18n } from "../i18n";
import { api } from "../lib/api";
import { decodedSibling } from "../lib/format";
import type { ExtractionDefaults } from "../types";

function Modal({ title, children, onClose }: { title: string; children: ReactNode; onClose: () => void }) {
  const dialog = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    dialog.current?.querySelector<HTMLElement>("[data-autofocus], button, input")?.focus();
    return () => previous?.focus();
  }, []);
  return (
    <div className="modal-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div
        ref={dialog}
        className="modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="modal-title"
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            event.stopPropagation();
            onClose();
          }
        }}
      >
        <h2 id="modal-title">{title}</h2>
        {children}
      </div>
    </div>
  );
}

/** For errors that stop a command before it starts, such as an unreadable archive. */
export function MessageBox({ title, text, onClose }: { title: string; text: string; onClose: () => void }) {
  const { t } = useI18n();
  return (
    <Modal title={title} onClose={onClose}>
      <p className="modal-text">{text}</p>
      <div className="modal-actions">
        <button type="button" className="primary-button" data-autofocus onClick={onClose}>
          {t("dialog.ok")}
        </button>
      </div>
    </Modal>
  );
}

export interface BatchRequest {
  source: string;
  /** The chosen profile, or the one detected for the folder. */
  profile: string;
  output: string;
  analysisDir: string | null;
  assetsRoot: string | null;
}

/** Extract every archive below a folder into one destination. */
export function BatchExtractDialog({
  profile,
  onClose,
  onStart,
}: {
  /** null detects the profile for the chosen folder; "" is Generic. */
  profile: string | null;
  onClose: () => void;
  onStart: (request: BatchRequest) => void;
}) {
  const { t } = useI18n();
  const [source, setSource] = useState("");
  const [output, setOutput] = useState("");
  const outputEdited = useRef(false);
  /** Defaults for one source and profile; value is null when the lookup failed. */
  const [lookup, setLookup] = useState<{ source: string; profile: string | null; value: ExtractionDefaults | null }>();
  const [decode, setDecode] = useState(true);

  useEffect(() => {
    if (!source) return;
    let cancelled = false;
    const done = (value: ExtractionDefaults | null) => {
      if (cancelled) return;
      setLookup({ source, profile, value });
      if (value && !outputEdited.current) setOutput(value.suggestedOutput ?? "");
    };
    api.defaults(source, profile ?? "").then(done, () => done(null));
    return () => {
      cancelled = true;
    };
  }, [source, profile]);

  // Run waits for the current source's lookup, so a previous source's defaults are never used.
  const ready = lookup?.source === source && lookup.profile === profile;
  const defaults = ready ? lookup.value : null;

  // With no profile chosen, the one detected for the folder is used (it always has Lua).
  const detected = profile === null ? defaults?.suggestedProfile : null;
  const effectiveProfile = profile ?? detected ?? "";
  const canDecode = Boolean((defaults?.profileHasLua || detected) && defaults?.assetsRoot);
  const choose = async (setter: (v: string) => void, title: string) => {
    const picked = await open({ directory: true, title });
    if (typeof picked === "string") setter(picked);
  };
  const editOutput = (value: string) => {
    outputEdited.current = true;
    setOutput(value);
  };

  return (
    <Modal title={t("batch.title")} onClose={onClose}>
      <form
        className="modal-form"
        onSubmit={(event) => {
          event.preventDefault();
          if (!source || !output || !ready) return;
          onStart({
            source,
            profile: effectiveProfile,
            output,
            analysisDir: decode && canDecode ? decodedSibling(output) : null,
            assetsRoot: decode && canDecode ? (defaults?.assetsRoot ?? null) : null,
          });
        }}
      >
        <label className="inline-field">
          <span>{t("batch.source")}</span>
          <input value={source} readOnly placeholder={t("batch.sourcePlaceholder")} />
          <button type="button" className="soft-button" data-autofocus onClick={() => choose(setSource, t("batch.sourceDialog"))}>{t("batch.choose")}</button>
        </label>
        <label className="inline-field">
          <span>{t("batch.to")}</span>
          <input value={output} onChange={(e) => editOutput(e.target.value)} placeholder={t("batch.toPlaceholder")} />
          <button type="button" className="soft-button" onClick={() => choose(editOutput, t("batch.to"))}>{t("batch.choose")}</button>
        </label>
        <label className="switch-row">
          <span>
            <span className="switch-title">{t("extract.decode")}</span>
            <span className="muted hint">
              {!source
                ? t("batch.chooseFirst")
                : canDecode
                  ? t("batch.keyFrom", { folder: defaults?.assetsRoot ?? "" })
                  : t("batch.needsLua")}
            </span>
          </span>
          <input className="switch" type="checkbox" role="switch" checked={decode && canDecode} disabled={!canDecode} onChange={(e) => setDecode(e.target.checked)} />
        </label>
        <p className="muted hint">{t("batch.hint")}</p>
        <div className="modal-actions">
          <button type="button" className="ghost-button" onClick={onClose}>{t("extract.cancel")}</button>
          <button type="submit" className="primary-button" disabled={!source || !output || !ready}>{t("batch.run")}</button>
        </div>
      </form>
    </Modal>
  );
}
