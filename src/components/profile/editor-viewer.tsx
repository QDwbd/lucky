import {
  enhanceProfiles,
  readProfileFile,
  saveProfileFile,
} from "@/services/cmds";
import { atomThemeMode } from "@/services/states";
import {
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
} from "@mui/material";
import { useLockFn } from "ahooks";
import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { useRecoilValue } from "recoil";

import { NotificationType, useNotification } from "@/hooks/use-notification";
import { monaco } from "@/services/monaco";

interface Props {
  uid: string;
  open: boolean;
  mode: "yaml" | "javascript";
  onClose: () => void;
}

export const EditorViewer = (props: Props) => {
  const { uid, open, mode, onClose } = props;

  const { t } = useTranslation();
  const editorRef = useRef<any>();
  const instanceRef = useRef<monaco.editor.IStandaloneCodeEditor | null>(null);
  const themeMode = useRecoilValue(atomThemeMode);

  useEffect(() => {
    if (!open) return;
    let cancelled = false;

    readProfileFile(uid)
      .then((data) => {
        const dom = editorRef.current;
        if (cancelled || !dom) return;
        if (instanceRef.current) instanceRef.current.dispose();

        instanceRef.current = monaco.editor.create(editorRef.current, {
          value: data,
          language: mode,
          theme: themeMode === "light" ? "vs" : "vs-dark",
          minimap: { enabled: false },
        });
      })
      .catch((err: any) => {
        if (cancelled) return;
        useNotification({
          title: t("Error"),
          body: err.message || err.toString(),
          type: NotificationType.Error,
        });
      });

    return () => {
      cancelled = true;
      if (instanceRef.current) {
        instanceRef.current.dispose();
        instanceRef.current = null;
      }
    };
  }, [open, uid]);

  const onSave = useLockFn(async () => {
    const value = instanceRef.current?.getValue();

    if (value == null) {
      useNotification({
        title: t("Error"),
        body: "Failed to load file",
        type: NotificationType.Error,
      });
      return;
    }

    try {
      await saveProfileFile(uid, value);
      // apply the edited file right away instead of waiting for Reactivate
      try {
        await enhanceProfiles();
      } catch (err: any) {
        useNotification({
          title: t("Error"),
          body: err.message || err.toString(),
          type: NotificationType.Error,
        });
      }
      onClose();
    } catch (err: any) {
      useNotification({
        title: t("Error"),
        body: err.message || err.toString(),
        type: NotificationType.Error,
      });
    }
  });

  return (
    <Dialog open={open} onClose={onClose}>
      <DialogTitle>{t("Edit File")}</DialogTitle>

      <DialogContent sx={{ width: 520, pb: 1, userSelect: "text" }}>
        <div style={{ width: "100%", height: "420px" }} ref={editorRef} />
      </DialogContent>

      <DialogActions>
        <Button onClick={onClose} variant="outlined">
          {t("Cancel")}
        </Button>
        <Button onClick={onSave} variant="contained">
          {t("Save")}
        </Button>
      </DialogActions>
    </Dialog>
  );
};
