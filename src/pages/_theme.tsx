// default theme setting
// colors follow LuckyForAndroid: purple accent, flat background,
// glass cards (see use-custom-theme.ts)
export const defaultTheme = {
  primary_color: "#6c4cf1",
  secondary_color: "#9d7bff",
  primary_text: "#1c1c1e",
  secondary_text: "#6b6b70",
  info_color: "#0a84ff",
  error_color: "#ff3b30",
  warning_color: "#ff9500",
  success_color: "#34c759",
  font_family: `"Roboto", "Helvetica", "Arial", sans-serif, "Color Emoji Flags"," Color Emoji"`,
};

// dark mode
export const defaultDarkTheme = {
  ...defaultTheme,
  primary_color: "#8b6ff5",
  secondary_color: "#b79cff",
  primary_text: "#ffffff",
  secondary_text: "#aeaeb2",
};
