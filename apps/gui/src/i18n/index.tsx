import { createContext, useContext, useEffect, useMemo, useState } from "react";
import type { ReactNode } from "react";
import { formatNumber } from "../lib/format";
import { en } from "./en";
import type { MessageKey } from "./en";
import { zhCN } from "./zh-CN";

export type Language = "en" | "zh-CN";
export type LanguageChoice = "system" | Language;
export type Vars = Record<string, string | number>;
export type Translate = (key: MessageKey, vars?: Vars) => string;
/** Translate a count: uses the key's `_one` form when `n` is 1, with `{n}` filled in. */
export type TranslateCount = (key: MessageKey, n: number, vars?: Vars) => string;

const TABLES: Record<Language, Record<MessageKey, string>> = { en, "zh-CN": zhCN };
/** Names of the languages, each in its own language. */
export const LANGUAGE_NAMES: Record<Language, string> = { en: "English", "zh-CN": "简体中文" };
const STORAGE_KEY = "pck0-workbench-language";

export function parseLanguageChoice(value: string | null | undefined): LanguageChoice {
  return value === "en" || value === "zh-CN" ? value : "system";
}

/** Chinese system languages (zh, zh-CN, zh-TW, zh-Hans…) get Simplified Chinese. */
export function resolveLanguage(choice: LanguageChoice, systemLanguage: string): Language {
  if (choice !== "system") return choice;
  return systemLanguage.toLowerCase().startsWith("zh") ? "zh-CN" : "en";
}

export function translate(language: Language, key: MessageKey, vars: Vars = {}): string {
  const template = TABLES[language][key] ?? en[key];
  return template.replace(/\{(\w+)\}/g, (match, name: string) =>
    name in vars ? String(vars[name]) : match,
  );
}

export function translateCount(
  language: Language,
  key: MessageKey,
  n: number,
  vars: Vars = {},
  format: (n: number) => string = String,
): string {
  const singular = `${key}_one` as MessageKey;
  const chosen = n === 1 && singular in en ? singular : key;
  return translate(language, chosen, { ...vars, n: format(n) });
}

function storedChoice(): LanguageChoice {
  try {
    return parseLanguageChoice(window.localStorage.getItem(STORAGE_KEY));
  } catch {
    return "system";
  }
}

interface I18n {
  language: Language;
  choice: LanguageChoice;
  setChoice: (choice: LanguageChoice) => void;
  t: Translate;
  tn: TranslateCount;
}

const I18nContext = createContext<I18n | null>(null);

export function I18nProvider({ children }: { children: ReactNode }) {
  const [choice, setChoice] = useState<LanguageChoice>(storedChoice);
  const language = resolveLanguage(choice, navigator.language || "en");

  useEffect(() => {
    document.documentElement.lang = language;
    try {
      window.localStorage.setItem(STORAGE_KEY, choice);
    } catch {
      // Without storage the choice lasts for this session.
    }
  }, [choice, language]);

  const value = useMemo<I18n>(() => {
    // Numbers follow the system's regional format, like the rest of the UI.
    const format = formatNumber;
    return {
      language,
      choice,
      setChoice,
      t: (key, vars) => translate(language, key, vars),
      tn: (key, n, vars) => translateCount(language, key, n, vars, format),
    };
  }, [language, choice]);

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18n {
  const value = useContext(I18nContext);
  if (!value) throw new Error("useI18n needs an I18nProvider");
  return value;
}
