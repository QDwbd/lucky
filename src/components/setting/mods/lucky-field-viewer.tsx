import { BaseDialog, DialogRef } from "@/components/base";
import { NotificationType, useNotification } from "@/hooks/use-notification";
import { useProfiles } from "@/hooks/use-profiles";
import { getRuntimeExists } from "@/services/cmds";
import {
  DEFAULT_FIELDS,
  HANDLE_FIELDS,
  OTHERS_FIELDS,
} from "@/utils/lucky-fields";
import { InfoRounded } from "@mui/icons-material";
import { Checkbox, Divider, Stack, Tooltip, Typography } from "@mui/material";
import { forwardRef, useImperativeHandle, useState } from "react";
import { useTranslation } from "react-i18next";
import useSWR from "swr";

const otherFields = [...OTHERS_FIELDS];
const handleFields = [...HANDLE_FIELDS, ...DEFAULT_FIELDS];

export const LuckyFieldViewer = forwardRef<DialogRef>((_props, ref) => {
  const { t } = useTranslation();

  const { profiles = {}, patchProfiles } = useProfiles();
  const { data: existsKeys = [], mutate: mutateExists } = useSWR(
    "getRuntimeExists",
    getRuntimeExists,
  );

  const [open, setOpen] = useState(false);
  const [selected, setSelected] = useState<string[]>([]);

  useImperativeHandle(ref, () => ({
    open: () => {
      mutateExists();
      setSelected(profiles.valid || []);
      setOpen(true);
    },
  }));

  const handleChange = (item: string) => {
    if (!item) return;

    setSelected((old) =>
      old.includes(item) ? old.filter((e) => e !== item) : [...old, item],
    );
  };

  const handleSave = async () => {
    setOpen(false);

    const oldSet = new Set(profiles.valid || []);
    const curSet = new Set(selected);
    const joinSet = new Set(selected.concat([...oldSet]));

    if (curSet.size === oldSet.size && curSet.size === joinSet.size) return;

    try {
      await patchProfiles({ valid: [...curSet] });
    } catch (err: any) {
      useNotification({
        title: t("Error"),
        body: err.message || err.toString(),
        type: NotificationType.Error,
      });
    }
  };

  return (
    <BaseDialog
      open={open}
      title={t("Lucky Field")}
      contentSx={{
        pb: 0,
        width: 320,
        height: 300,
        overflowY: "auto",
        userSelect: "text",
      }}
      okBtn={t("Save")}
      cancelBtn={t("Back")}
      onClose={() => setOpen(false)}
      onCancel={() => setOpen(false)}
      onOk={handleSave}
    >
      {otherFields.map((item) => {
        const inSelect = selected.includes(item);
        const inConfig = existsKeys.includes(item);

        return (
          <Stack key={item} mb={0.5} direction="row" alignItems="center">
            <Checkbox
              checked={inSelect}
              size="small"
              sx={{ p: 0.5 }}
              onChange={() => handleChange(item)}
            />
            <Typography width="100%">{item}</Typography>

            {!inSelect && inConfig && <WarnIcon />}
          </Stack>
        );
      })}

      <Divider sx={{ my: 1 }}>
        <Typography color="text.secondary" fontSize={14}>
          lucky Control Fields
        </Typography>
      </Divider>

      {handleFields.map((item) => (
        <Stack key={item} mb={0.5} direction="row" alignItems="center">
          <Checkbox defaultChecked disabled size="small" sx={{ p: 0.5 }} />
          <Typography>{item}</Typography>
        </Stack>
      ))}
    </BaseDialog>
  );
});

LuckyFieldViewer.displayName = "LuckyFieldViewer";

function WarnIcon() {
  return (
    <Tooltip title="The field exists in the config but not enabled.">
      <InfoRounded color="warning" sx={{ cursor: "pointer", opacity: 0.5 }} />
    </Tooltip>
  );
}
