import { useState } from "react";
import { useLockFn } from "ahooks";
import { useTranslation } from "react-i18next";
import { NotificationType, useNotification } from "@/hooks/use-notification";
import { pickProfileFile } from "@/services/cmds";
import { Box, Button, Typography } from "@mui/material";

interface Props {
  onChange: (value: string) => void;
}

export const FileInput = (props: Props) => {
  const { onChange } = props;

  const { t } = useTranslation();
  const [loading, setLoading] = useState(false);
  const [fileName, setFileName] = useState("");

  // use the native dialog from the backend: the webview file input
  // does not open its dialog on first launch
  const onPickFile = useLockFn(async () => {
    setLoading(true);
    try {
      const picked = await pickProfileFile();
      if (!picked) return;
      setFileName(picked[0]);
      onChange(picked[1]);
    } catch (err: any) {
      useNotification({
        title: t("Error"),
        body: err?.message || String(err),
        type: NotificationType.Error,
      });
    } finally {
      setLoading(false);
    }
  });

  return (
    <Box sx={{ mt: 2, mb: 1, display: "flex", alignItems: "center" }}>
      <Button
        variant="outlined"
        sx={{ flex: "none" }}
        disabled={loading}
        onClick={onPickFile}
      >
        {t("Choose File")}
      </Button>

      <Typography noWrap sx={{ ml: 1 }}>
        {loading ? "Loading..." : fileName}
      </Typography>
    </Box>
  );
};
