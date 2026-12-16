import { DialogRef } from "@/components/base";
import { useMessage, useNotification } from "@/hooks/use-notification";
import { useVerge } from "@/hooks/use-verge";
import {
  collectLogs,
  openAppDir,
  openCoreDir,
  openLogsDir,
  openWebUrl,
  restartApplication,
  setCustomAppDir,
} from "@/services/cmds";
import { sleep } from "@/utils";
import { ArrowForward, GitHub, IosShare, Settings } from "@mui/icons-material";
import {
  CircularProgress,
  IconButton,
  MenuItem,
  Select,
  Tooltip,
  Typography,
} from "@mui/material";
import { open } from "@tauri-apps/api/dialog";
import { useLockFn } from "ahooks";
import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { version } from "~/package.json";
import { ConfigViewer } from "./mods/config-viewer";
import { GuardState } from "./mods/guard-state";
import { HotkeyViewer } from "./mods/hotkey-viewer";
import { LayoutViewer } from "./mods/layout-viewer";
import { MiscViewer } from "./mods/misc-viewer";
import { SettingItem, SettingList } from "./mods/setting-comp";
import { TasksViewer } from "./mods/tasks-viewer";
import { ThemeViewer } from "./mods/theme-viewer";

interface Props {
  onError?: (err: Error) => void;
}

const SettingVerge = ({ onError }: Props) => {
  const { t } = useTranslation();

  const { verge, patchVerge } = useVerge();
  const { language } = verge ?? {};
  const configRef = useRef<DialogRef>(null);
  const hotkeyRef = useRef<DialogRef>(null);
  const miscRef = useRef<DialogRef>(null);
  const themeRef = useRef<DialogRef>(null);
  const layoutRef = useRef<DialogRef>(null);
  const tasksRef = useRef<DialogRef>(null);

  const [changingAppDir, setChangingAppDir] = useState(false);
  const changeAppDir = useLockFn(async () => {
    setChangingAppDir(true);
    try {
      const selected = await open({ directory: true, multiple: false }); // TODO: use current app dir as defaultPath
      if (!selected) return; // user cancelled the selection
      if (Array.isArray(selected)) {
        useMessage(t("Multiple directories are not supported"), {
          title: t("Error"),
          type: "error",
        });
        return;
      }
      await setCustomAppDir(selected);
      useNotification({
        title: t("Success"),
        body: t("App directory changed successfully"),
      });
      await sleep(1000);
      await restartApplication();
    } catch (err: any) {
      useMessage(err.message || err.toString(), {
        title: t("Error"),
        type: "error",
      });
    } finally {
      setChangingAppDir(false);
    }
  });

  return (
    <SettingList title={t("lucky Setting")}>
      <ThemeViewer ref={themeRef} />
      <ConfigViewer ref={configRef} />
      <HotkeyViewer ref={hotkeyRef} />
      <MiscViewer ref={miscRef} />
      <LayoutViewer ref={layoutRef} />
      <TasksViewer ref={tasksRef} />

      <SettingItem label={t("Language")}>
        <GuardState
          value={language ?? "en"}
          onCatch={onError}
          onFormat={(e: any) => e.target.value}
          onGuard={(e) => patchVerge({ language: e })}
          loading={false}
        >
          <Select size="small" sx={{ width: 100, "> div": { py: "7.5px" } }}>
            <MenuItem value="zh">中文</MenuItem>
            <MenuItem value="en">English</MenuItem>
            <MenuItem value="ru">Русский</MenuItem>
          </Select>
        </GuardState>
      </SettingItem>

      <SettingItem label={t("Theme Setting")}>
        <IconButton
          color="inherit"
          size="small"
          sx={{ my: "2px" }}
          onClick={() => themeRef.current?.open()}
        >
          <ArrowForward />
        </IconButton>
      </SettingItem>

      <SettingItem label={t("Layout Setting")}>
        <IconButton
          color="inherit"
          size="small"
          sx={{ my: "2px" }}
          onClick={() => layoutRef.current?.open()}
        >
          <ArrowForward />
        </IconButton>
      </SettingItem>

      <SettingItem label={t("Tasks")}>
        <IconButton
          color="inherit"
          size="small"
          sx={{ my: "2px" }}
          onClick={() => tasksRef.current?.open()}
        >
          <ArrowForward />
        </IconButton>
      </SettingItem>

      <SettingItem label={t("Miscellaneous")}>
        <IconButton
          color="inherit"
          size="small"
          sx={{ my: "2px" }}
          onClick={() => miscRef.current?.open()}
        >
          <ArrowForward />
        </IconButton>
      </SettingItem>

      <SettingItem label={t("Hotkey Setting")}>
        <IconButton
          color="inherit"
          size="small"
          sx={{ my: "2px" }}
          onClick={() => hotkeyRef.current?.open()}
        >
          <ArrowForward />
        </IconButton>
      </SettingItem>

      <SettingItem label={t("Runtime Config")}>
        <IconButton
          color="inherit"
          size="small"
          sx={{ my: "2px" }}
          onClick={() => configRef.current?.open()}
        >
          <ArrowForward />
        </IconButton>
      </SettingItem>

      <SettingItem
        label={t("Open App Dir")}
        extra={
          <IconButton
            color="inherit"
            size="small"
            disabled={changingAppDir}
            onClick={changeAppDir}
          >
            {changingAppDir ? (
              <CircularProgress color="inherit" size={20} />
            ) : (
              <Settings
                fontSize="inherit"
                style={{ cursor: "pointer", opacity: 0.75 }}
              />
            )}
          </IconButton>
        }
      >
        <IconButton
          color="inherit"
          size="small"
          sx={{ my: "2px" }}
          onClick={openAppDir}
        >
          <ArrowForward />
        </IconButton>
      </SettingItem>

      <SettingItem label={t("Open Core Dir")}>
        <IconButton
          color="inherit"
          size="small"
          sx={{ my: "2px" }}
          onClick={openCoreDir}
        >
          <ArrowForward />
        </IconButton>
      </SettingItem>

      <SettingItem
        label={t("Open Logs Dir")}
        extra={
          <Tooltip title={t("Collect Logs")}>
            <IconButton
              color="inherit"
              size="small"
              onClick={() => {
                collectLogs().catch(onError);
              }}
            >
              <IosShare
                fontSize="inherit"
                style={{ cursor: "pointer", opacity: 0.75 }}
              />
            </IconButton>
          </Tooltip>
        }
      >
        <IconButton
          color="inherit"
          size="small"
          sx={{ my: "2px" }}
          onClick={openLogsDir}
        >
          <ArrowForward />
        </IconButton>
      </SettingItem>

      <SettingItem label={t("lucky Version")}>
        <Typography sx={{ py: "7px", pr: 1 }}>v{version}</Typography>
      </SettingItem>

      <SettingItem label="GitHub">
        <IconButton
          color="inherit"
          size="small"
          sx={{ my: "2px" }}
          onClick={() =>
            openWebUrl("https://github.com/QDwbd/lucky").catch(onError)
          }
        >
          <GitHub fontSize="inherit" />
        </IconButton>
      </SettingItem>
    </SettingList>
  );
};

export default SettingVerge;
