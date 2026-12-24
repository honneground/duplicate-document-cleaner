import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "@cleaner-core/App.tsx";
import { loadSettings } from "@cleaner-core/settings.ts";
import { applyMaterialTheme } from "@cleaner-core/theme.ts";
import { getWebCapabilities, isTauriRuntime } from "@cleaner-core/webEngine.ts";
import "@cleaner-core/style.css";
import { DOCUMENT_CLEANER_CONFIG } from "./config.ts";

// Apply Material 3 Expressive tokens synchronously before first paint to avoid unstyled flash.
const initialSettings = loadSettings(DOCUMENT_CLEANER_CONFIG);
applyMaterialTheme(initialSettings.seedColor, initialSettings.themeMode);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App config={DOCUMENT_CLEANER_CONFIG} />
  </StrictMode>
);

if (
  typeof window !== "undefined" &&
  !isTauriRuntime() &&
  !getWebCapabilities().isMobileBrowser
) {
  if (!document.querySelector('link[rel="manifest"]')) {
    const manifestLink = document.createElement("link");
    manifestLink.rel = "manifest";
    manifestLink.href = "./manifest.webmanifest";
    document.head.appendChild(manifestLink);
  }
  if ("serviceWorker" in navigator) {
    window.addEventListener("load", () => {
      navigator.serviceWorker.register("./sw.js").catch(() => {});
    });
  }
}
