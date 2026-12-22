import { BaseDialog, DialogRef } from "@/components/base";
import { useLuckyInfo } from "@/hooks/use-lucky";
import { NotificationType, useNotification } from "@/hooks/use-notification";
import { useVerge } from "@/hooks/use-verge";
import { List, ListItem, ListItemText, TextField } from "@mui/material";
import { useLockFn } from "ahooks";
import { forwardRef, useImperativeHandle, useState } from "react";
import { useTranslation } from "react-i18next";

export const LuckyPortViewer = forwardRef<DialogRef>((_props, ref) => {
  const { t } = useTranslation();

  const { luckyInfo, patchInfo } = useLuckyInfo();
  const { verge, patchVerge } = useVerge();

  const [open, setOpen] = useState(false);
  const [port, setPort] = useState(
    verge?.verge_mixed_port ?? luckyInfo?.port ?? 7890,
  );

  useImperativeHandle(ref, () => ({
    open: () => {
      setPort(verge?.verge_mixed_port ?? luckyInfo?.port ?? 7890);
      setOpen(true);
    },
  }));

  const onSave = useLockFn(async () => {
    if (port === verge?.verge_mixed_port) {
      setOpen(false);
      return;
    }
    try {
      await patchInfo({ "mixed-port": port });
      await patchVerge({ verge_mixed_port: port });
      setOpen(false);
      useNotification({
        title: t("Success"),
        body: t("Change Lucky Port successfully!"),
        type: NotificationType.Success,
      });
    } catch (err: any) {
      useNotification({
        title: t("Error"),
        body: err.message || err.toString(),
        type: NotificationType.Error,
      });
    }
  });

  return (
    <BaseDialog
      open={open}
      title={t("Lucky Port")}
      contentSx={{ width: 300 }}
      okBtn={t("Save")}
      cancelBtn={t("Cancel")}
      onClose={() => setOpen(false)}
      onCancel={() => setOpen(false)}
      onOk={onSave}
    >
      <List>
        <ListItem sx={{ padding: "5px 2px" }}>
          <ListItemText primary="Mixed Port" />
          <TextField
            size="small"
            autoComplete="off"
            sx={{ width: 135 }}
            value={port}
            onChange={(e) =>
              setPort(+e.target.value?.replace(/\D/g, "").slice(0, 5))
            }
          />
        </ListItem>
      </List>
    </BaseDialog>
  );
});

LuckyPortViewer.displayName = "LuckyPortViewer";
