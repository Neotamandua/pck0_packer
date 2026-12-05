import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { I18nProvider } from "./i18n";
import { resolvedTheme, storedTheme } from "./lib/theme";
import "./styles.css";

// Set the theme before the first paint so a dark window never flashes light.
document.documentElement.dataset.theme = resolvedTheme(storedTheme());

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <I18nProvider>
      <App />
    </I18nProvider>
  </StrictMode>,
);
