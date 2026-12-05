export type ThemeChoice = "system" | "light" | "dark";

const STORAGE_KEY = "pck0-workbench-theme";
const DARK_QUERY = "(prefers-color-scheme: dark)";

export function parseTheme(value: string | null | undefined): ThemeChoice {
  return value === "light" || value === "dark" ? value : "system";
}

export function storedTheme(): ThemeChoice {
  try {
    return parseTheme(window.localStorage.getItem(STORAGE_KEY));
  } catch {
    return "system";
  }
}

export function resolvedTheme(choice: ThemeChoice): "light" | "dark" {
  if (choice !== "system") return choice;
  return window.matchMedia(DARK_QUERY).matches ? "dark" : "light";
}

/**
 * Apply and remember a theme. "system" follows the operating system until the
 * returned cleanup runs, so it suits a React effect.
 */
export function applyTheme(choice: ThemeChoice): () => void {
  const root = document.documentElement;
  root.dataset.theme = resolvedTheme(choice);
  try {
    window.localStorage.setItem(STORAGE_KEY, choice);
  } catch {
    // Without storage the choice simply lasts for this session.
  }
  if (choice !== "system") return () => {};
  const query = window.matchMedia(DARK_QUERY);
  const follow = (event: MediaQueryListEvent) => {
    root.dataset.theme = event.matches ? "dark" : "light";
  };
  query.addEventListener("change", follow);
  return () => query.removeEventListener("change", follow);
}
