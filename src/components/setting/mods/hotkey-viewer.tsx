import { BaseDialog, DialogRef } from "@/components/base";
import { NotificationType, useNotification } from "@/hooks/use-notification";
import { useVerge } from "@/hooks/use-verge";
import { Typography, styled } from "@mui/material";
import { useLatest, useLockFn } from "ahooks";
import {
  FocusEvent,
  forwardRef,
  useImperativeHandle,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { HotkeyInput } from "./hotkey-input";

const ItemWrapper = styled("div")`
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 8px;
`;

const HOTKEY_FUNC = [
  "open_or_close_dashboard",
  "clash_mode_rule",
  "clash_mode_global",
  "clash_mode_direct",
  "clash_mode_script",
  "toggle_system_proxy",
  "enable_system_proxy",
  "disable_system_proxy",
  "toggle_tun_mode",
  "enable_tun_mode",
  "disable_tun_mode",
];

export const HotkeyViewer = forwardRef<DialogRef>((_props, ref) => {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);

  const { verge, patchVerge } = useVerge();

  const [hotkeyMap, setHotkeyMap] = useState<Record<string, string[]>>({});
  const hotkeyMapRef = useLatest(hotkeyMap);

  useImperativeHandle(ref, () => ({
    open: () => {
      setOpen(true);

      const map = {} as typeof hotkeyMap;

      verge?.hotkeys?.forEach((text) => {
        const [func, key] = text.split(",").map((e) => e.trim());

        if (!func || !key) return;

        map[func] = key
          .split("+")
          .map((e) => e.trim())
          .map((k) => (k === "PLUS" ? "+" : k));
      });

      setHotkeyMap(map);
      setDuplicateItems([]);
    },
  }));

  // 检查是否有快捷键重复
  const [duplicateItems, setDuplicateItems] = useState<string[]>([]);
  const isDuplicate = !!duplicateItems.length;
  // duplicate means the same whole combo, sharing a modifier is fine
  const findDuplicates = (map: Record<string, string[]>) => {
    const seen = new Map<string, string>();
    const dup: string[] = [];
    Object.entries(map).forEach(([func, keys]) => {
      const combo = [...(keys || [])].filter(Boolean).sort().join("+");
      if (!combo) return;
      if (seen.has(combo)) dup.push(seen.get(combo)!, func);
      else seen.set(combo, func);
    });
    return [...new Set(dup)];
  };
  const onBlur = (_e: FocusEvent, _func: string) => {
    setDuplicateItems(findDuplicates(hotkeyMapRef.current || {}));
  };

  const saveState = useLockFn(async () => {
    const hotkeys = Object.entries(hotkeyMap)
      .map(([func, keys]) => {
        if (!func || !keys?.length) return "";

        const key = keys
          .map((k) => k.trim())
          .filter(Boolean)
          .map((k) => (k === "+" ? "PLUS" : k))
          .join("+");

        if (!key) return "";
        return `${func},${key}`;
      })
      .filter(Boolean);

    try {
      await patchVerge({ hotkeys });
      return true;
    } catch (err: any) {
      useNotification({
        title: t("Error"),
        body: err.message || err.toString(),
        type: NotificationType.Error,
      });
      return false;
    }
  });

  const onSave = () => {
    const dup = findDuplicates(hotkeyMapRef.current || {});
    if (dup.length) {
      setDuplicateItems(dup);
      return;
    }
    // keep the dialog (and the edits) open when saving fails
    saveState().then((ok) => {
      if (ok) setOpen(false);
    });
  };

  return (
    <BaseDialog
      open={open}
      title={t("Hotkey Viewer")}
      contentSx={{ width: 450, maxHeight: 330 }}
      okBtn={t("Save")}
      okBtnDisabled={isDuplicate}
      cancelBtn={t("Cancel")}
      onClose={() => setOpen(false)}
      onCancel={() => setOpen(false)}
      onOk={onSave}
    >
      {HOTKEY_FUNC.map((func) => (
        <ItemWrapper key={func}>
          <Typography>{t(func)}</Typography>
          <HotkeyInput
            func={func}
            isDuplicate={duplicateItems.includes(func)}
            onBlur={onBlur}
            value={hotkeyMap[func] ?? []}
            onChange={(v) => {
              const map = { ...hotkeyMapRef.current, [func]: v };
              (hotkeyMapRef as { current: typeof map }).current = map;
              setHotkeyMap(map);
            }}
          />
        </ItemWrapper>
      ))}
    </BaseDialog>
  );
});

HotkeyViewer.displayName = "HotkeyViewer";
