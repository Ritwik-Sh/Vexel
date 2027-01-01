import type { ThemeMode } from "../types";

export interface ThemeMeta {
  id: Exclude<ThemeMode, "dark" | "light">;
  label: string;
  kind: "dark" | "light";
  swatches: [string, string, string, string];
}

export const THEME_OPTIONS: ThemeMeta[] = [
  {
    id: "tokyo-night",
    label: "Tokyo Night",
    kind: "dark",
    swatches: ["#1a1b26", "#16161e", "#7aa2f7", "#9ece6a"],
  },
  {
    id: "obsidian",
    label: "Obsidian",
    kind: "dark",
    swatches: ["#0b0b0d", "#141418", "#3b82f6", "#7dd3a8"],
  },
  {
    id: "catppuccin-mocha",
    label: "Catppuccin Mocha",
    kind: "dark",
    swatches: ["#1e1e2e", "#181825", "#cba6f7", "#a6e3a1"],
  },
  {
    id: "ayu-dark",
    label: "Ayu Dark",
    kind: "dark",
    swatches: ["#0b0e14", "#0f131a", "#e6b450", "#aad94c"],
  },
  {
    id: "github-dark",
    label: "GitHub Dark",
    kind: "dark",
    swatches: ["#0d1117", "#161b22", "#58a6ff", "#a5d6ff"],
  },
  {
    id: "one-dark",
    label: "One Dark Pro",
    kind: "dark",
    swatches: ["#282c34", "#21252b", "#61afef", "#98c379"],
  },
  {
    id: "dracula",
    label: "Dracula",
    kind: "dark",
    swatches: ["#282a36", "#21222c", "#bd93f9", "#50fa7b"],
  },
  {
    id: "gruvbox-dark",
    label: "Gruvbox Dark",
    kind: "dark",
    swatches: ["#282828", "#1d2021", "#fabd2f", "#b8bb26"],
  },
  {
    id: "github-light",
    label: "GitHub Light",
    kind: "light",
    swatches: ["#ffffff", "#f6f8fa", "#0969da", "#116329"],
  },
  {
    id: "catppuccin-latte",
    label: "Catppuccin Latte",
    kind: "light",
    swatches: ["#eff1f5", "#e6e9ef", "#8839ef", "#40a02b"],
  },
];

export function normalizeThemeId(theme: string): ThemeMeta["id"] {
  if (theme === "dark") return "tokyo-night";
  if (theme === "light") return "github-light";
  const found = THEME_OPTIONS.find((t) => t.id === theme);
  return found ? found.id : "tokyo-night";
}

export function isLightTheme(theme: string): boolean {
  const id = normalizeThemeId(theme);
  return THEME_OPTIONS.find((t) => t.id === id)?.kind === "light";
}
