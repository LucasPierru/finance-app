import { writable } from "svelte/store";

/** What the user chose. "auto" follows the device's light or dark setting. */
export type ThemeName = "day" | "night" | "auto";

const STORAGE_KEY = "finance_theme";
const DEFAULT_THEME: ThemeName = "auto";
const DARK_QUERY = "(prefers-color-scheme: dark)";

export const themeOptions: Array<{ value: ThemeName; label: string }> = [
  { value: "day", label: "Day" },
  { value: "night", label: "Night" },
  { value: "auto", label: "Same as device" },
];

/** Reads the saved choice. The six themes from before the redesign map to Day or Night. */
function readStoredTheme(): ThemeName {
  const stored = localStorage.getItem(STORAGE_KEY);
  if (stored === "day" || stored === "night" || stored === "auto") return stored;
  if (stored === "light") return "day";
  if (stored) return "night";
  return DEFAULT_THEME;
}

function resolve(theme: ThemeName): "day" | "night" {
  if (theme !== "auto") return theme;
  return window.matchMedia(DARK_QUERY).matches ? "night" : "day";
}

/** The browser bar's colour (and the installed app's status bar) matches the page's canvas. */
const BAR_COLOURS = { day: "#dff1f7", night: "#06222e" } as const;

function applyTheme(theme: ThemeName) {
  if (typeof document === "undefined") return;
  const resolved = resolve(theme);
  document.documentElement.setAttribute("data-theme", resolved);
  // app.html's two media-based tags follow the device; once the app runs, follow the choice.
  for (const meta of document.querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]')) {
    meta.content = BAR_COLOURS[resolved];
  }
}

export const theme = writable<ThemeName>(DEFAULT_THEME);
let current: ThemeName = DEFAULT_THEME;

export function setTheme(nextTheme: ThemeName) {
  current = nextTheme;
  theme.set(nextTheme);
  applyTheme(nextTheme);
  if (typeof window !== "undefined") localStorage.setItem(STORAGE_KEY, nextTheme);
}

/** Applies the saved choice and follows the device while it's "auto". `app.html` already set
 * the attribute before the first paint, so this only keeps it current. */
export function initializeTheme() {
  if (typeof window === "undefined") return;
  current = readStoredTheme();
  theme.set(current);
  applyTheme(current);
  window.matchMedia(DARK_QUERY).addEventListener("change", () => {
    if (current === "auto") applyTheme(current);
  });
}
