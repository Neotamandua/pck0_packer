import { expect, it } from "vitest";
import { decodedSibling, fileName, formatBytes, formatHex } from "./format";
import { parseTheme } from "./theme";

it("formats byte values compactly", () => {
  expect(formatBytes(0)).toBe("0 B");
  expect(formatBytes(1024)).toBe("1.00 KB");
  expect(formatBytes(5 * 1024 * 1024)).toBe("5.00 MB");
});

it("formats offsets", () => {
  expect(formatHex(687242)).toBe("0x000A7C8A");
});

it("extracts file names from both separator styles", () => {
  expect(fileName("C:\\archives\\archive.package")).toBe("archive.package");
  expect(fileName("/tmp/archive.package")).toBe("archive.package");
});

it("derives a decoded-scripts folder next to the extraction folder", () => {
  expect(decodedSibling(String.raw`C:\Work\lua64\raw`)).toBe(String.raw`C:\Work\lua64\decoded`);
  expect(decodedSibling(String.raw`C:\Work\lua64\RAW\ `.trim())).toBe(String.raw`C:\Work\lua64\decoded`);
  expect(decodedSibling("/home/me/out")).toBe("/home/me/out-decoded");
  expect(decodedSibling("  ")).toBe("");
});

it("falls back to the system theme for unknown stored values", () => {
  expect(parseTheme("dark")).toBe("dark");
  expect(parseTheme("light")).toBe("light");
  expect(parseTheme(null)).toBe("system");
  expect(parseTheme("blue")).toBe("system");
});
