import { expect, it } from "vitest";
import { en } from "./en";
import type { MessageKey } from "./en";
import { parseLanguageChoice, resolveLanguage, translate, translateCount } from "./index";
import { zhCN } from "./zh-CN";

const placeholders = (text: string) => [...text.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();

it("gives every Chinese string the same placeholders as the English one", () => {
  for (const key of Object.keys(en) as MessageKey[]) {
    expect(zhCN[key], key).toBeTruthy();
    expect(placeholders(zhCN[key]), key).toEqual(placeholders(en[key]));
  }
});

it("fills placeholders and picks singular forms in English only", () => {
  expect(translate("en", "activity.opening", { name: "lua64.package" })).toBe("Opening lua64.package");
  expect(translateCount("en", "count.files", 1)).toBe("1 file");
  expect(translateCount("en", "count.files", 3)).toBe("3 files");
  expect(translateCount("zh-CN", "count.files", 1)).toBe("1 个文件");
  expect(translateCount("zh-CN", "extract.runCount", 30)).toBe("解压 30 个文件");
});

it("follows a Chinese system language unless a language is chosen", () => {
  expect(resolveLanguage("system", "zh-CN")).toBe("zh-CN");
  expect(resolveLanguage("system", "zh-TW")).toBe("zh-CN");
  expect(resolveLanguage("system", "de-DE")).toBe("en");
  expect(resolveLanguage("en", "zh-CN")).toBe("en");
  expect(parseLanguageChoice("klingon")).toBe("system");
});
