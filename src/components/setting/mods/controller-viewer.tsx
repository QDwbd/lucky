import { BaseDialog, DialogRef } from "@/components/base";
import { useLuckyInfo } from "@/hooks/use-lucky";
import { NotificationType, useNotification } from "@/hooks/use-notification";
import { useVerge } from "@/hooks/use-verge";
import {
  List,
  ListItem,
  ListItemText,
  MenuItem,
  Select,
  TextField,
} from "@mui/material";
import { useLockFn } from "ahooks";
import { forwardRef, useImperativeHandle, useState } from "react";
import { useTranslation } from "react-i18next";

export const ControllerViewer = forwardRef<DialogRef>((_props, ref) => {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [loading, setLoading] = useState(false);

  const { luckyInfo, patchInfo } = useLuckyInfo();
  const { verge, patchVerge } = useVerge();
  const [controller, setController] = useState(luckyInfo?.server || "");
  // snapshot at open: displayed server vs original bind (may be 0.0.0.0:port)
  const [opened, setOpened] = useState<{ server: string; bind: string } | null>(
    null,
  );
  const [secret, setSecret] = useState(luckyInfo?.secret || "");
  const [portStrategy, setPortStrategy] = useState(
    verge?.lucky_strategy?.external_controller_port_strategy ||
      "allow_fallback",
  );

  useImperativeHandle(ref, () => ({
    open: () => {
      setOpen(true);
      setController(luckyInfo?.server || "");
      setOpened({
        server: luckyInfo?.server || "",
        bind: luckyInfo?.bind || "",
      });
      setSecret(luckyInfo?.secret || "");
      setPortStrategy(
        verge?.lucky_strategy?.external_controller_port_strategy ||
          "allow_fallback",
      );
    },
  }));

  const onSave = useLockFn(async () => {
    if (!controller.trim()) {
      useNotification({
        title: t("Error"),
        body: "External Controller should not be empty",
        type: NotificationType.Error,
      });
      return;
    }
    try {
      setLoading(true);
      await patchVerge({
        lucky_strategy: { external_controller_port_strategy: portStrategy },
      });
      // the dialog shows 127.0.0.1 for a 0.0.0.0/[::] bind; saving that
      // back would drop the LAN bind, so restore the original bind host
      const trimmed = controller.trim();
      let externalController = trimmed;
      if (opened?.bind && trimmed === opened.server) {
        externalController = opened.bind;
      } else if (opened?.bind) {
        const portOnly = trimmed.match(/^127\.0\.0\.1:(\d+)$/);
        const bindHost = opened.bind.slice(0, opened.bind.lastIndexOf(":"));
        if (portOnly && (bindHost === "0.0.0.0" || bindHost === "[::]")) {
          externalController = `${bindHost}:${portOnly[1]}`;
        }
      }
      await patchInfo({ "external-controller": externalController, secret });
      useNotification({
        title: t("Success"),
        body: t("Change Lucky Config successfully!"),
        type: NotificationType.Success,
      });
      setOpen(false);
    } catch (err: any) {
      useNotification({
        title: t("Error"),
        body: err.message || err.toString(),
        type: NotificationType.Error,
      });
    } finally {
      setLoading(false);
    }
  });

  return (
    <BaseDialog
      open={open}
      title={t("Lucky External Controll")}
      contentSx={{ width: 400 }}
      okBtn={t("Save")}
      cancelBtn={t("Cancel")}
      onClose={() => setOpen(false)}
      onCancel={() => setOpen(false)}
      loading={loading}
      onOk={onSave}
    >
      <List>
        <ListItem sx={{ padding: "5px 2px" }}>
          <ListItemText primary="External Controller" />
          <TextField
            size="small"
            autoComplete="off"
            sx={{ width: 175 }}
            value={controller}
            placeholder="Required"
            onChange={(e) => setController(e.target.value)}
          />
        </ListItem>

        <ListItem sx={{ padding: "5px 2px" }}>
          <ListItemText primary="Port Strategy" />
          <Select
            size="small"
            sx={{ width: 175 }}
            defaultValue="allow_fallback"
            value={portStrategy}
            onChange={(e) =>
              setPortStrategy(e.target.value as typeof portStrategy)
            }
          >
            <MenuItem value="allow_fallback">Allow Fallback</MenuItem>
            <MenuItem value="fixed">Fixed</MenuItem>
            <MenuItem value="random">Random</MenuItem>
          </Select>
        </ListItem>

        <ListItem sx={{ padding: "5px 2px" }}>
          <ListItemText primary="Core Secret" />
          <TextField
            size="small"
            autoComplete="off"
            sx={{ width: 175 }}
            value={secret}
            placeholder="Recommended"
            onChange={(e) => setSecret(e.target.value)}
          />
        </ListItem>
      </List>
    </BaseDialog>
  );
});

ControllerViewer.displayName = "ControllerViewer";
