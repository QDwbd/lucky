import { useEffect, useMemo } from "react";
import { useRecoilState } from "recoil";
import { createTheme, Theme } from "@mui/material";
import { appWindow } from "@tauri-apps/api/window";
import { convertFileSrc } from "@tauri-apps/api/tauri";
import { atomThemeMode } from "@/services/states";
import { defaultTheme, defaultDarkTheme } from "@/pages/_theme";
import { useVerge } from "@/hooks/use-verge";

export type ThemeMode = "light" | "dark" | "system";

/**
 * custom theme
 *
 * Default look follows LuckyForAndroid: flat background, translucent
 * glass cards with a thin border and large radius, pill buttons.
 * User theme colors / background image / CSS injection still override.
 */
export const useCustomTheme = () => {
  const { verge, patchVerge } = useVerge();
  const { theme_setting } = verge ?? {};
  const [systemMode, setSystemMode] = useRecoilState(atomThemeMode);

  // user selected theme mode: light | dark | system
  const rawMode = theme_setting?.theme_mode;
  const themeMode: ThemeMode =
    rawMode === "light" || rawMode === "dark" ? rawMode : "system";
  const mode: "light" | "dark" =
    themeMode === "system" ? systemMode : themeMode;

  // keep `atomThemeMode` in sync with the effective mode
  // (used by the monaco editors etc.); only follow the OS theme in
  // "system" mode, otherwise an OS change would overwrite a manual pick
  useEffect(() => {
    if (themeMode !== "system") {
      setSystemMode(themeMode);
      return;
    }
    appWindow.theme().then((m) => m && setSystemMode(m));
    const unlisten = appWindow.onThemeChanged((e) => setSystemMode(e.payload));

    return () => {
      unlisten.then((fn) => fn());
    };
  }, [themeMode]);

  // switch the theme mode and persist to the verge config
  const setMode = async (newMode: ThemeMode) => {
    if (!verge) return;
    await patchVerge({
      theme_setting: { ...theme_setting, theme_mode: newMode },
    });
  };

  const theme = useMemo(() => {
    const setting = theme_setting || {};
    const dt = mode === "light" ? defaultTheme : defaultDarkTheme;

    // LuckyForAndroid glass values
    const glassCard =
      mode === "light" ? "rgba(255, 255, 255, 0.35)" : "rgba(40, 40, 48, 0.25)";
    const glassBorder =
      mode === "light" ? "rgba(0, 0, 0, 0.15)" : "rgba(255, 255, 255, 0.24)";
    const background = mode === "light" ? "#fafafa" : "#121212";
    // dialogs/menus sit above content, keep them more opaque than cards
    const paperColor =
      mode === "light" ? "rgba(255, 255, 255, 0.92)" : "rgba(32, 32, 32, 0.92)";

    const glass = {
      backgroundColor: glassCard,
      backgroundImage: "none",
      border: `1px solid ${glassBorder}`,
      borderRadius: 24,
      boxShadow: "none",
      backdropFilter: "blur(20px)",
    };

    const components = {
      MuiPaper: {
        styleOverrides: { root: glass },
      },
      MuiCard: {
        styleOverrides: { root: glass },
      },
      MuiDialog: {
        styleOverrides: {
          paper: {
            backgroundColor: paperColor,
            backgroundImage: "none",
            border: `1px solid ${glassBorder}`,
            borderRadius: 24,
            boxShadow: "0 18px 50px rgba(0, 0, 0, 0.24)",
            backdropFilter: "blur(22px)",
          },
        },
      },
      MuiMenu: {
        styleOverrides: {
          paper: {
            backgroundColor: paperColor,
            backgroundImage: "none",
            border: `1px solid ${glassBorder}`,
            borderRadius: 16,
            boxShadow: "0 12px 32px rgba(0, 0, 0, 0.18)",
            backdropFilter: "blur(22px)",
          },
        },
      },
      MuiButton: {
        styleOverrides: {
          root: { borderRadius: 999, textTransform: "none" as const },
        },
      },
      MuiChip: {
        styleOverrides: { root: { borderRadius: 999 } },
      },
      MuiOutlinedInput: {
        styleOverrides: { root: { borderRadius: 16 } },
      },
    };

    const breakpoints = {
      values: { xs: 0, sm: 650, md: 900, lg: 1200, xl: 1536 },
    };

    let theme: Theme;

    try {
      theme = createTheme({
        breakpoints,
        palette: {
          mode,
          primary: { main: setting.primary_color || dt.primary_color },
          secondary: { main: setting.secondary_color || dt.secondary_color },
          info: { main: setting.info_color || dt.info_color },
          error: { main: setting.error_color || dt.error_color },
          warning: { main: setting.warning_color || dt.warning_color },
          success: { main: setting.success_color || dt.success_color },
          text: {
            primary: setting.primary_text || dt.primary_text,
            secondary: setting.secondary_text || dt.secondary_text,
          },
          background: { default: background, paper: paperColor },
        },
        typography: {
          fontFamily: setting.font_family
            ? `${setting.font_family}, ${dt.font_family}`
            : dt.font_family,
        },
        components,
      });
    } catch {
      // fix #294
      theme = createTheme({
        breakpoints,
        palette: {
          mode,
          primary: { main: dt.primary_color },
          secondary: { main: dt.secondary_color },
          info: { main: dt.info_color },
          error: { main: dt.error_color },
          warning: { main: dt.warning_color },
          success: { main: dt.success_color },
          text: { primary: dt.primary_text, secondary: dt.secondary_text },
          background: { default: background, paper: paperColor },
        },
        typography: { fontFamily: dt.font_family },
        components,
      });
    }

    // css
    const selectColor = "#ffffff";
    const scrollColor =
      mode === "light"
        ? "rgba(108, 76, 241, 0.45)"
        : "rgba(139, 111, 245, 0.5)";

    // the backdrop layer (custom image or the flat default background)
    // is rendered by `.layout__bg` and always keeps its full opacity
    const backgroundImage = setting.background_image
      ? `url("${convertFileSrc(setting.background_image)}")`
      : `linear-gradient(${background}, ${background})`;

    const rootEle = document.documentElement;
    rootEle.style.setProperty("--selection-color", selectColor);
    rootEle.style.setProperty("--scroller-color", scrollColor);
    rootEle.style.setProperty("--primary-main", theme.palette.primary.main);
    rootEle.style.setProperty("--text-primary", theme.palette.text.primary);
    rootEle.style.setProperty("--text-secondary", theme.palette.text.secondary);
    rootEle.style.setProperty("--border-color", glassBorder);
    rootEle.style.setProperty("--glass-card", glassCard);
    rootEle.style.setProperty("--glass-border", glassBorder);
    rootEle.style.setProperty("--background-image", backgroundImage);
    // inject css
    let style = document.querySelector("style#verge-theme");
    if (!style) {
      style = document.createElement("style");
      style.id = "verge-theme";
      document.head.appendChild(style!);
    }
    if (style) {
      style.innerHTML = setting.css_injection || "";
    }

    return theme;
  }, [mode, theme_setting]);

  return { theme, setMode };
};
