import logoUrl from "@/assets/image/logo.png";
import { BaseDialog } from "@/components/base";
import { LayoutControl } from "@/components/layout/layout-control";
import { LayoutTraffic } from "@/components/layout/layout-traffic";
import { ThemeToggle } from "@/components/layout/theme-toggle";
import { useCustomTheme } from "@/components/layout/use-custom-theme";
import { NotificationType, useNotification } from "@/hooks/use-notification";
import { useVerge } from "@/hooks/use-verge";
import { getAxios } from "@/services/api";
import { getProxies, mitmStart } from "@/services/cmds";
import { Paper, ThemeProvider, Typography, useTheme } from "@mui/material";
import { emit, listen } from "@tauri-apps/api/event";
import { appWindow } from "@tauri-apps/api/window";
import dayjs from "dayjs";
import "dayjs/locale/ru";
import "dayjs/locale/zh-cn";
import relativeTime from "dayjs/plugin/relativeTime";
import { AnimatePresence } from "framer-motion";
import i18next from "i18next";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { SWRConfig, mutate } from "swr";
import { LayoutItem } from "@/components/layout/layout-item";
import PageTransition from "@/components/layout/page-transition";
import { classNames } from "@/utils";
import { Modals } from "@generouted/react-router/lazy";
import { useNavigate, type Path } from "../router";
import styles from "./_app.module.scss";

dayjs.extend(relativeTime);

export const routes = {
  home: "/home",
  proxies: "/proxies",
  profiles: "/profiles",
  connections: "/connections",
  rules: "/rules",
  logs: "/logs",
  settings: "/settings",
};

export default function App() {
  const { t } = useTranslation();

  const { theme } = useCustomTheme();

  const { verge } = useVerge();
  const { language } = verge || {};

  const navigate = useNavigate();
  const navRef = useRef<HTMLElement>(null);
  // deep-link subscription waiting for the user to confirm the import
  const [pendingSubscribe, setPendingSubscribe] = useState<{
    url: string | null;
    name?: string;
    desc?: string;
  } | null>(null);
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      // Esc inside an input/editor/dialog should not close the window
      const target = e.target as HTMLElement | null;
      if (
        target?.closest(
          'input, textarea, select, [contenteditable="true"], [role="dialog"], [role="presentation"]',
        )
      ) {
        return;
      }
      appWindow.close();
    };
    window.addEventListener("keydown", onKeyDown);

    const unlisteners = [
      listen("verge://refresh-clash-config", async () => {
        // the clash info may be updated
        await getAxios(true);
        mutate("getProxies");
        mutate("getVersion");
        mutate("getClashConfig");
        mutate("getProviders");
      }),

      // update the verge config
      listen("verge://refresh-verge-config", () => mutate("getVergeConfig")),

      // 设置提示监听
      listen("verge://notice-message", ({ payload }) => {
        const [status, msg] = payload as [string, string];
        switch (status) {
          case "set_config::ok":
            useNotification({
              title: i18next.t("Success"),
              body: "Refresh Clash Config",
              type: NotificationType.Success,
            });
            break;
          case "set_config::error":
            useNotification({
              title: i18next.t("Error"),
              body: msg,
              type: NotificationType.Error,
            });
            break;
          default:
            break;
        }
      }),

      listen("verge://mutate-proxies", () => {
        mutate("getProxies");
        mutate("getProviders");
      }),

      listen("scheme-request-received", (req) => {
        const message: string = req.payload as string;
        let url: URL;
        try {
          url = new URL(message);
        } catch {
          return;
        }
        if (url.pathname.endsWith("/"))
          url.pathname = url.pathname.slice(0, -1);
        if (url.pathname.startsWith("//")) url.pathname = url.pathname.slice(1);
        switch (url.pathname) {
          case "/subscribe-remote-profile":
            // a lucky:// link can come from any app or web page:
            // show the full subscription URL and only continue on confirm
            setPendingSubscribe({
              // searchParams values are already decoded
              url: url.searchParams.get("url"),
              name: url.searchParams.get("name") ?? undefined,
              desc: url.searchParams.get("desc") ?? undefined,
            });
            break;
        }
      }),
    ];

    const timer = setTimeout(() => {
      appWindow.show();
      appWindow.unminimize();
      appWindow.setFocus();
      emit("init-complete");
    }, 50);

    return () => {
      window.removeEventListener("keydown", onKeyDown);
      unlisteners.forEach((p) => p.then((fn) => fn()));
      clearTimeout(timer);
    };
  }, []);

  // 「自动选择」组切换节点时通知一声（30 秒轮询，第一次只记基准不通知）
  const autoNodeRef = useRef<string | null>(null);
  useEffect(() => {
    let stopped = false;
    const check = async () => {
      try {
        const proxies = await getProxies();
        const now = proxies.groups?.find((g) => g.name === "自动选择")?.now;
        if (!now || stopped) return;
        if (autoNodeRef.current && autoNodeRef.current !== now) {
          useNotification({
            title: i18next.t("Node Switched"),
            body: `${autoNodeRef.current} → ${now}`,
            type: NotificationType.Success,
          });
        }
        autoNodeRef.current = now;
      } catch {
        // 内核还没起来时忽略
      }
    };
    check();
    const timer = setInterval(check, 30000);
    return () => {
      stopped = true;
      clearInterval(timer);
    };
  }, []);

  // MITM 开关开着的话，启动时自动拉起
  const mitmStartedRef = useRef(false);
  useEffect(() => {
    if (verge?.enable_mitm && !mitmStartedRef.current) {
      mitmStartedRef.current = true;
      mitmStart().catch(() => {});
    }
  }, [verge?.enable_mitm]);

  useEffect(() => {
    if (language) {
      dayjs.locale(language === "zh" ? "zh-cn" : language);
      i18next.changeLanguage(language);
    }
  }, [language]);

  // Show the full nav labels when there is enough room, otherwise switch to
  // icons only. Never show an ellipsis / truncated label.
  useLayoutEffect(() => {
    const nav = navRef.current;
    if (!nav) return;

    let lastWidth = nav.clientWidth;
    let raf = 0;
    let disposed = false;

    const measure = () => {
      const labels = Array.from(
        nav.querySelectorAll<HTMLElement>(".nav-item__label"),
      );
      if (labels.length === 0) return;

      // temporarily reveal the labels so their natural width can be measured
      const wasCrowded = nav.classList.contains("nav-crowded");
      if (wasCrowded) nav.classList.remove("nav-crowded");
      void nav.offsetWidth; // force reflow so labels participate in layout

      const crowded = labels.some((el) => el.scrollWidth > el.clientWidth + 1);
      nav.classList.toggle("nav-crowded", crowded);
    };

    measure();

    const ro = new ResizeObserver((entries) => {
      const width = entries[0]?.contentRect.width;
      if (width !== lastWidth) {
        lastWidth = width;
        cancelAnimationFrame(raf);
        raf = requestAnimationFrame(measure);
      }
    });
    ro.observe(nav);

    // re-measure when the label text changes (e.g. language switch)
    const mo = new MutationObserver(() => {
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(measure);
    });
    mo.observe(nav, { childList: true, subtree: true, characterData: true });

    // re-measure once the webfonts are ready (label widths may change)
    document.fonts?.ready.then(() => {
      if (!disposed) measure();
    });

    return () => {
      disposed = true;
      ro.disconnect();
      mo.disconnect();
      cancelAnimationFrame(raf);
    };
  }, []);

  return (
    <SWRConfig value={{ errorRetryCount: 3 }}>
      <ThemeProvider theme={theme}>
        <Paper
          square
          elevation={0}
          className="layout"
          onPointerDown={(e: any) => {
            if (e.target?.dataset?.windrag) appWindow.startDragging();
          }}
          onContextMenu={(e) => {
            // keep the context menu in inputs
            const target = e.target as HTMLElement;
            if (!target.closest('input, textarea, [contenteditable="true"]')) {
              e.preventDefault();
            }
          }}
          sx={{ bgcolor: "transparent" }}
        >
          <div className="layout__bg" />
          <div className="layout__overlay" />

          <header className="layout__bar" data-windrag>
            <div className="bar__brand" data-windrag>
              <div className="bar__logo">
                <img src={logoUrl} alt="logo" draggable={false} />
              </div>
            </div>

            <nav ref={navRef} className="bar__nav" data-windrag>
              {Object.entries(routes).map(([name, to]) => (
                <LayoutItem key={name} to={to as Path}>
                  {t(`label_${name}`)}
                </LayoutItem>
              ))}
            </nav>

            <div className="bar__right">
              <div className="bar__traffic" data-windrag>
                <LayoutTraffic />
              </div>

              <ThemeToggle />

              <div className="the-bar">
                <LayoutControl />
              </div>
            </div>
          </header>

          <main className="layout__main">
            <AnimatePresence mode="wait" initial={false}>
              <PageTransition />
            </AnimatePresence>
            <Modals />
          </main>
        </Paper>

        <BaseDialog
          open={!!pendingSubscribe}
          title={t("Import Subscription?")}
          contentSx={{ minWidth: 360, maxWidth: 480 }}
          okBtn={t("Import")}
          cancelBtn={t("Cancel")}
          onClose={() => setPendingSubscribe(null)}
          onCancel={() => setPendingSubscribe(null)}
          onOk={() => {
            const subscribe = pendingSubscribe;
            setPendingSubscribe(null);
            if (subscribe) {
              navigate("/profiles", { state: { subscribe } });
            }
          }}
        >
          {pendingSubscribe?.name && (
            <Typography sx={{ mb: 1 }}>{pendingSubscribe.name}</Typography>
          )}
          <Typography sx={{ wordBreak: "break-all" }}>
            {pendingSubscribe?.url}
          </Typography>
        </BaseDialog>
      </ThemeProvider>
    </SWRConfig>
  );
}

export const Catch = () => {
  const theme = useTheme();
  return (
    <div
      className={classNames(
        styles.oops,
        theme.palette.mode === "dark" && styles.dark,
      )}
    >
      <h1>Oops!</h1>
      <p>Something went wrong... Caught at _app error boundary</p>
    </div>
  );
};

export const Pending = () => <div>Loading from _app...</div>;
