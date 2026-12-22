import { BaseDialog, BaseEmpty, DialogRef } from "@/components/base";
import { useLuckyInfo } from "@/hooks/use-lucky";
import { NotificationType, useNotification } from "@/hooks/use-notification";
import { useVerge } from "@/hooks/use-verge";
import { openWebUrl } from "@/services/cmds";
import { Box, Button, Typography } from "@mui/material";
import { useLockFn } from "ahooks";
import { forwardRef, useImperativeHandle, useState } from "react";
import { useTranslation } from "react-i18next";
import { WebUIItem } from "./web-ui-item";

// 内核同源托管的面板（external-ui），http 本机地址浏览器不拦；https 外链面板连本机 http 会被拦
const DEFAULT_WEB_UI =
  "http://127.0.0.1:%port/ui/#/setup?hostname=%host&port=%port&secret=%secret";

export const WebUIViewer = forwardRef<DialogRef>((_props, ref) => {
  const { t } = useTranslation();

  const { luckyInfo } = useLuckyInfo();
  const { verge, patchVerge, mutateVerge } = useVerge();

  const [open, setOpen] = useState(false);
  const [editing, setEditing] = useState(false);

  useImperativeHandle(ref, () => ({
    open: () => setOpen(true),
  }));

  const savedList = verge?.web_ui_list || [];
  // 预置本地面板在最前，已有列表不覆盖；用户增删改时整表落盘
  const webUIList = savedList.includes(DEFAULT_WEB_UI)
    ? savedList
    : [DEFAULT_WEB_UI, ...savedList];

  const saveList = async (newList: string[]) => {
    mutateVerge((old) => (old ? { ...old, web_ui_list: newList } : old), false);
    try {
      await patchVerge({ web_ui_list: newList });
    } catch (err: any) {
      mutateVerge(); // roll back to the saved list
      useNotification({
        title: t("Error"),
        body: err.message || err.toString(),
        type: NotificationType.Error,
      });
    }
  };

  const handleAdd = useLockFn(async (value: string) => {
    await saveList([value, ...webUIList]);
  });

  const handleChange = useLockFn(async (index: number, value?: string) => {
    const newList = [...webUIList];
    newList[index] = value ?? "";
    await saveList(newList);
  });

  const handleDelete = useLockFn(async (index: number) => {
    const newList = [...webUIList];
    newList.splice(index, 1);
    await saveList(newList);
  });

  const handleOpenUrl = useLockFn(async (value?: string) => {
    if (!value) return;
    try {
      let url = value.trim().replaceAll("%host", "127.0.0.1");

      if (url.includes("%port") || url.includes("%secret")) {
        if (!luckyInfo) throw new Error("failed to get lucky info");
        if (!luckyInfo.server?.includes(":")) {
          throw new Error(`failed to parse the server "${luckyInfo.server}"`);
        }

        const port = luckyInfo.server
          .slice(luckyInfo.server.indexOf(":") + 1)
          .trim();

        url = url.replaceAll("%port", port || "9090");
        url = url.replaceAll(
          "%secret",
          encodeURIComponent(luckyInfo.secret || ""),
        );
      }

      await openWebUrl(url);
    } catch (e: any) {
      useNotification({
        title: t("Error"),
        body: e.message || e.toString(),
        type: NotificationType.Error,
      });
    }
  });

  return (
    <BaseDialog
      open={open}
      title={
        <Box display="flex" justifyContent="space-between">
          {t("Web UI")}
          <Button
            variant="contained"
            size="small"
            disabled={editing}
            onClick={() => setEditing(true)}
          >
            {t("New")}
          </Button>
        </Box>
      }
      contentSx={{
        width: 450,
        height: 300,
        pb: 1,
        overflowY: "auto",
        userSelect: "text",
      }}
      cancelBtn={t("Back")}
      disableOk
      onClose={() => setOpen(false)}
      onCancel={() => setOpen(false)}
    >
      {editing && (
        <WebUIItem
          value=""
          onlyEdit
          onChange={(v) => {
            setEditing(false);
            handleAdd(v || "");
          }}
          onCancel={() => setEditing(false)}
        />
      )}

      {!editing && webUIList.length === 0 && (
        <BaseEmpty
          text="Empty List"
          extra={
            <Typography mt={2} sx={{ fontSize: "12px" }}>
              Replace host, port, secret with &quot;%host&quot;
              &quot;%port&quot; &quot;%secret&quot;
            </Typography>
          }
        />
      )}

      {webUIList.map((item, index) => (
        <WebUIItem
          key={index}
          value={item}
          onChange={(v) => handleChange(index, v)}
          onDelete={() => handleDelete(index)}
          onOpenUrl={handleOpenUrl}
        />
      ))}
    </BaseDialog>
  );
});

WebUIViewer.displayName = "WebUIViewer";
