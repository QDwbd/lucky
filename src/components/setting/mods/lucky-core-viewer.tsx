import { BaseDialog, DialogRef } from "@/components/base";
import { NotificationType, useNotification } from "@/hooks/use-notification";
import { useVerge } from "@/hooks/use-verge";
import { closeAllConnections } from "@/services/api";
import {
  changeLuckyCore,
  fetchLatestCoreVersions,
  getCoreVersion,
  restartSidecar,
  updateCore,
} from "@/services/cmds";
import { FiberManualRecord, Update } from "@mui/icons-material";
import { LoadingButton } from "@mui/lab";
import {
  Box,
  CircularProgress,
  IconButton,
  List,
  ListItemButton,
  ListItemText,
  alpha,
  useTheme,
} from "@mui/material";
import { useAsyncEffect, useLockFn } from "ahooks";
import { forwardRef, useImperativeHandle, useState } from "react";
import { useTranslation } from "react-i18next";
import { mutate } from "swr";

type LuckyCore = Required<IVergeConfig>["lucky_core"];

interface Core {
  name: string;
  core: LuckyCore;
  version?: string;
  latest?: string;
}

const VALID_CORE: Core[] = [
  { name: "Mihomo", core: "mihomo" },
  { name: "Mihomo Alpha", core: "mihomo-alpha" },
];

export const LuckyCoreViewer = forwardRef<DialogRef>((_props, ref) => {
  const { t } = useTranslation();

  const { verge } = useVerge();

  const [open, setOpen] = useState(false);
  const [lock, setLock] = useState(false);
  const [validCores, setValidCores] = useState<Core[]>(VALID_CORE);
  useImperativeHandle(ref, () => ({
    open: () => setOpen(true),
  }));

  const { lucky_core = "mihomo" } = verge ?? {};

  const [checkUpdatesLoading, setCheckUpdatesLoading] = useState(false);
  const onCheckUpdates = useLockFn(async () => {
    try {
      setCheckUpdatesLoading(true);
      const results = await fetchLatestCoreVersions();
      const buf = validCores.map((each) => {
        const latest =
          results[each.core.replace(/-/g, "_") as keyof typeof results];
        return {
          ...each,
          // same format as the local version below: "v1.19.34"
          latest: latest && !isNaN(Number(latest[0])) ? `v${latest}` : latest,
        };
      });
      setValidCores(buf);
      useNotification({
        title: t("Success"),
        body: t("Successfully check updates"),
        type: NotificationType.Success,
      });
    } catch (e) {
      if (e instanceof Error) {
        useNotification({
          title: t("Error"),
          body: e.message,
          type: NotificationType.Error,
        });
      } else if (typeof e === "string") {
        useNotification({
          title: t("Error"),
          body: e,
          type: NotificationType.Error,
        });
      } else {
        console.error(e);
      }
    } finally {
      setCheckUpdatesLoading(false);
    }
  });

  const [restartLoading, setRestartLoading] = useState(false);
  const onRestart = useLockFn(async () => {
    try {
      setRestartLoading(true);
      await restartSidecar();
      useNotification({
        title: t("Success"),
        body: t("Successfully restart core"),
        type: NotificationType.Success,
      });
    } catch (err: any) {
      useNotification({
        title: t("Error"),
        body: err.message || err.toString(),
        type: NotificationType.Error,
      });
    } finally {
      setRestartLoading(false);
    }
  });

  const getCoreVersions = async () => {
    try {
      const versions = await Promise.all(
        VALID_CORE.reduce(
          (acc, each) => acc.concat(getCoreVersion(each.core)),
          [] as Promise<string>[],
        ),
      );
      setValidCores((prev) =>
        VALID_CORE.map((each, idx) => ({
          ...each,
          latest: prev.find((c) => c.core === each.core)?.latest,
          version: !isNaN(Number(versions[idx][0]))
            ? `v${versions[idx]}`
            : versions[idx],
        })),
      );
    } catch (e) {
      if (e instanceof Error) {
        useNotification({
          title: t("Error"),
          body: `Failed to get core version: ${e.message}`,
          type: NotificationType.Error,
        });
      } else if (typeof e === "string") {
        useNotification({
          title: t("Error"),
          body: `Failed to get core version: ${e}`,
          type: NotificationType.Error,
        });
      } else {
        console.error(e);
      }
    }
  };
  useAsyncEffect(getCoreVersions, []);

  return (
    <BaseDialog
      open={open}
      title={
        <Box display="flex" gap={2}>
          {t("Lucky Core")}
          <div style={{ flex: 1 }} />
          <LoadingButton
            variant="outlined"
            size="small"
            onClick={onCheckUpdates}
            loading={checkUpdatesLoading}
            disabled={checkUpdatesLoading}
          >
            {t("Check Updates")}
          </LoadingButton>

          <LoadingButton
            variant="contained"
            size="small"
            loading={restartLoading}
            onClick={onRestart}
            disabled={restartLoading}
          >
            {t("Restart")}
          </LoadingButton>
        </Box>
      }
      contentSx={{
        pb: 0,
        width: 380,
        height: 310,
        overflowY: "auto",
        userSelect: "text",
        marginTop: "-8px",
      }}
      disableOk
      cancelBtn={t("Back")}
      onClose={() => setOpen(false)}
      onCancel={() => setOpen(false)}
    >
      <List component="nav">
        {validCores.map((each) => (
          <CoreElement
            lock={lock}
            key={each.core}
            selected={each.core === lucky_core}
            core={each}
            onCoreChanged={(_, state) => {
              if (state === "start") setLock(true);
              else setLock(false);
            }}
            onCoreUpdated={() => {
              getCoreVersions();
            }}
          />
        ))}
      </List>
    </BaseDialog>
  );
});

LuckyCoreViewer.displayName = "LuckyCoreViewer";

function CoreElement({
  selected,
  core,
  lock,
  onCoreChanged,
  onCoreUpdated,
}: {
  selected: boolean;
  core: Core;
  lock: boolean;
  onCoreChanged: (core: string, state: "start" | "finish") => void;
  onCoreUpdated?: (core: string) => void;
}) {
  const { t } = useTranslation();
  const { mutateVerge } = useVerge();
  const theme = useTheme();
  const [loading, setLoading] = useState(false);
  const needUpdate = core.latest && core.version !== core.latest;

  const onCoreChange = useLockFn(async (core: LuckyCore) => {
    if (selected || lock) return;
    try {
      setLoading(true);
      onCoreChanged(core, "start");
      closeAllConnections().catch(() => {});
      await changeLuckyCore(core);
      mutateVerge();
      setTimeout(() => {
        mutate("getLuckyConfig");
        mutate("getVersion");
      }, 100);
      useNotification({
        title: t("Success"),
        body: `Successfully switch to ${core}`,
        type: NotificationType.Success,
      });
    } catch (err: any) {
      useNotification({
        title: t("Error"),
        body: err.message || err.toString(),
        type: NotificationType.Error,
      });
    } finally {
      setLoading(false);
      onCoreChanged(core, "finish");
    }
  });

  const [updateCoreLoading, setUpdateCoreLoading] = useState(false);
  const onUpdateCore = useLockFn(
    async (core: Required<IVergeConfig>["lucky_core"]) => {
      try {
        setUpdateCoreLoading(true);
        await updateCore(core);
        mutateVerge();
        setTimeout(() => {
          mutate("getLuckyConfig");
          mutate("getVersion");
        }, 100);
        useNotification({
          title: t("Success"),
          body: `Successfully update core ${core}`,
          type: NotificationType.Success,
        });
        onCoreUpdated?.(core);
      } catch (err: any) {
        useNotification({
          title: t("Error"),
          body: err.message || err.toString(),
          type: NotificationType.Error,
        });
      } finally {
        setUpdateCoreLoading(false);
      }
    },
  );

  return (
    <ListItemButton
      selected={selected}
      onClick={() => onCoreChange(core.core)}
      style={{
        position: "relative",
      }}
      sx={{
        backgroundColor: loading
          ? alpha(theme.palette.action.focus, 0.03)
          : undefined,
      }}
    >
      <CircularProgress
        style={{
          position: "absolute",
          left: "50%",
        }}
        size="1.5em"
        color="primary"
        thickness={4}
        disableShrink={true}
        sx={{
          visibility: loading ? "visible" : "hidden",
        }}
      />

      <ListItemText
        primary={
          <div
            style={{
              display: "flex",
              alignItems: "center",
            }}
          >
            <span>{core.name}</span>

            {needUpdate && (
              <FiberManualRecord
                fontSize="small"
                color="secondary"
                style={{
                  transform: "scale(0.5)",
                }}
              />
            )}
          </div>
        }
        secondary={
          needUpdate
            ? `${core.version} (${core.latest})`
            : core.version ?? `/${core.core}`
        }
      />
      {needUpdate && (
        <IconButton
          color="inherit"
          size="small"
          onClick={(e) => {
            e.preventDefault();
            e.stopPropagation();
            onUpdateCore(core.core);
          }}
        >
          {updateCoreLoading ? (
            <CircularProgress size="1em" />
          ) : (
            <Update fontSize="inherit" />
          )}
        </IconButton>
      )}
    </ListItemButton>
  );
}
