import { BaseEmpty, BasePage } from "@/components/base";
import MDYSwitch from "@/components/common/mdy-switch";
import { ProvidersContent } from "./providers";
import RuleItem from "@/components/rule/rule-item";
import { NotificationType, useNotification } from "@/hooks/use-notification";
import { useVerge } from "@/hooks/use-verge";
import { getRules } from "@/services/api";
import { mitmExportCa, mitmStart, mitmStatus, mitmStop } from "@/services/cmds";
import {
  Box,
  Button,
  Paper,
  Stack,
  Tab,
  Tabs,
  TextField,
  Typography,
} from "@mui/material";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Virtuoso } from "react-virtuoso";
import useSWR from "swr";

const glassCard = {
  borderRadius: "24px",
  padding: 2.5,
  background: "var(--glass-card)",
  border: "1px solid var(--glass-border)",
  backdropFilter: "blur(6px)",
  boxShadow: "none",
} as const;

export default function RulesPage() {
  const { t } = useTranslation();
  const { verge, patchVerge } = useVerge();
  const { data = [] } = useSWR("getRules", getRules);

  const [tab, setTab] = useState(0);
  const [filterText, setFilterText] = useState("");
  const [processText, setProcessText] = useState<string | null>(null);
  const [mitmWhitelist, setMitmWhitelist] = useState<string | null>(null);
  const [mitmRewrites, setMitmRewrites] = useState<string | null>(null);
  const [mitmScript, setMitmScript] = useState<string | null>(null);
  const { data: mitmRunning, mutate: mutateMitm } = useSWR(
    "mitmStatus",
    mitmStatus,
    { refreshInterval: 5000 },
  );

  // verge 加载后把已保存的进程规则填进编辑框（只填一次，不覆盖正在编辑的内容）
  useEffect(() => {
    if (processText === null && verge) {
      setProcessText((verge.process_rules || []).join("\n"));
    }
    if (mitmWhitelist === null && verge) {
      setMitmWhitelist((verge.mitm_whitelist || []).join("\n"));
      setMitmRewrites((verge.mitm_rewrites || []).join("\n"));
      setMitmScript(verge.mitm_script || "");
    }
  }, [verge, processText, mitmWhitelist]);

  const rules = useMemo(() => {
    return data.filter((each) => (each.payload || "").includes(filterText));
  }, [data, filterText]);

  const notifyError = (err: any) =>
    useNotification({
      title: t("Error"),
      body: err.message || err.toString(),
      type: NotificationType.Error,
    });

  const onSaveProcessRules = async () => {
    const lines = (processText || "")
      .split("\n")
      .map((line) => line.trim())
      .filter(Boolean);
    try {
      await patchVerge({ process_rules: lines });
      useNotification({
        title: t("Success"),
        body: "Refresh Clash Config",
        type: NotificationType.Success,
      });
    } catch (err) {
      notifyError(err);
    }
  };

  const lines = (text: string | null) =>
    (text || "")
      .split("\n")
      .map((line) => line.trim())
      .filter(Boolean);

  const onSaveMitm = async () => {
    try {
      await patchVerge({
        mitm_whitelist: lines(mitmWhitelist),
        mitm_rewrites: lines(mitmRewrites),
        mitm_script: mitmScript || "",
      });
      if (verge?.enable_mitm) await mitmStart(); // 运行中则重启应用新配置
      mutateMitm();
      useNotification({
        title: t("Success"),
        body: t("MITM"),
        type: NotificationType.Success,
      });
    } catch (err) {
      notifyError(err);
    }
  };

  const onToggleMitm = async (enabled: boolean) => {
    try {
      await patchVerge({
        enable_mitm: enabled,
        mitm_whitelist: lines(mitmWhitelist),
        mitm_rewrites: lines(mitmRewrites),
        mitm_script: mitmScript || "",
      });
      if (enabled) await mitmStart();
      else await mitmStop();
      mutateMitm();
      useNotification({
        title: t("Success"),
        body: enabled ? t("MITM Running") : t("MITM Stopped"),
        type: NotificationType.Success,
      });
    } catch (err) {
      notifyError(err);
      mutateMitm();
    }
  };

  const onExportCa = async () => {
    try {
      const path = await mitmExportCa();
      useNotification({
        title: t("Success"),
        body: `${t("CA Exported")} ${path}`,
        type: NotificationType.Success,
      });
    } catch (err) {
      notifyError(err);
    }
  };

  return (
    <BasePage full title={t("Rules")} contentStyle={{ height: "100%" }}>
      <Box
        sx={{
          height: "100%",
          display: "flex",
          flexDirection: "column",
          padding: 2,
          boxSizing: "border-box",
        }}
      >
        <Tabs
          value={tab}
          onChange={(_, value) => setTab(value)}
          sx={{
            mb: 2,
            "& .MuiTab-root": { borderRadius: "999px", minHeight: 36 },
            "& .MuiTabs-indicator": { display: "none" },
            "& .Mui-selected": {
              background: "linear-gradient(90deg,#6C4CF1,#8B6FF5)",
              color: "#fff !important",
            },
          }}
        >
          <Tab label={t("Rules List")} />
          <Tab label={t("Rules Import")} />
          <Tab label={t("Process Routing")} />
          <Tab label={t("MITM")} />
        </Tabs>

        {tab === 0 && (
          <>
            <Paper sx={{ borderRadius: 7, mb: 1 }}>
              <TextField
                hiddenLabel
                fullWidth
                size="small"
                autoComplete="off"
                variant="outlined"
                spellCheck="false"
                placeholder={t("Filter conditions")}
                value={filterText}
                onChange={(e) => setFilterText(e.target.value)}
                sx={{ input: { py: 0.65, px: 1.25 } }}
                InputProps={{ sx: { borderRadius: 4 } }}
              />
            </Paper>
            <Box sx={{ flex: 1, minHeight: 0 }}>
              {rules.length > 0 ? (
                <Virtuoso
                  data={rules}
                  itemContent={(index, item) => (
                    <RuleItem index={index} value={item} />
                  )}
                  followOutput={"smooth"}
                  overscan={900}
                />
              ) : (
                <BaseEmpty text="No Rules" />
              )}
            </Box>
          </>
        )}

        {tab === 1 && (
          <Box sx={{ overflowY: "auto", minHeight: 0 }}>
            <Paper sx={{ ...glassCard, mb: 2 }}>
              <Stack direction="row" alignItems="center" spacing={1.5}>
                <MDYSwitch
                  checked={verge?.enable_rules_import ?? false}
                  onChange={(e) =>
                    patchVerge({
                      enable_rules_import: e.target.checked,
                    }).catch(notifyError)
                  }
                />
                <Typography variant="subtitle1">
                  {t("Enable Rules Import")}
                </Typography>
              </Stack>
              <Typography variant="body2" color="text.secondary" sx={{ mt: 1 }}>
                {t("Rules Import Desc")}
              </Typography>
            </Paper>
            <ProvidersContent />
          </Box>
        )}

        {tab === 2 && (
          <Box sx={{ overflowY: "auto", minHeight: 0 }}>
            <Paper sx={glassCard}>
              <Typography variant="body2" color="text.secondary" sx={{ mb: 2 }}>
                {t("Process Routing Desc")}
              </Typography>
              <TextField
                fullWidth
                multiline
                minRows={8}
                value={processText ?? ""}
                onChange={(e) => setProcessText(e.target.value)}
                placeholder={"chrome.exe,DIRECT\nsteam.exe,PROXY"}
                spellCheck="false"
                sx={{
                  "& .MuiOutlinedInput-root": { borderRadius: "16px" },
                  textarea: { fontFamily: "monospace" },
                }}
              />
              <Button
                variant="contained"
                sx={{ mt: 2, borderRadius: "999px" }}
                onClick={onSaveProcessRules}
              >
                {t("Save")}
              </Button>
            </Paper>
          </Box>
        )}

        {tab === 3 && (
          <Box sx={{ overflowY: "auto", minHeight: 0 }}>
            <Paper sx={glassCard}>
              <Stack direction="row" alignItems="center" spacing={1.5}>
                <MDYSwitch
                  checked={verge?.enable_mitm ?? false}
                  onChange={(e) => onToggleMitm(e.target.checked)}
                />
                <Typography variant="subtitle1">{t("Enable MITM")}</Typography>
                <Typography variant="body2" color="text.secondary">
                  {mitmRunning ? t("MITM Running") : t("MITM Stopped")}
                </Typography>
              </Stack>
              <Typography variant="body2" color="text.secondary" sx={{ my: 2 }}>
                {t("MITM Desc")}
              </Typography>

              <Typography variant="subtitle2" sx={{ mb: 1 }}>
                {t("MITM Whitelist")}
              </Typography>
              <TextField
                fullWidth
                multiline
                minRows={3}
                value={mitmWhitelist ?? ""}
                onChange={(e) => setMitmWhitelist(e.target.value)}
                placeholder={"example.com\n*.example.org"}
                spellCheck="false"
                sx={{
                  mb: 2,
                  "& .MuiOutlinedInput-root": { borderRadius: "16px" },
                }}
              />

              <Typography variant="subtitle2" sx={{ mb: 1 }}>
                {t("MITM Rewrites")}
              </Typography>
              <TextField
                fullWidth
                multiline
                minRows={3}
                value={mitmRewrites ?? ""}
                onChange={(e) => setMitmRewrites(e.target.value)}
                placeholder={'"ad":true => "ad":false'}
                spellCheck="false"
                sx={{
                  mb: 2,
                  "& .MuiOutlinedInput-root": { borderRadius: "16px" },
                }}
              />

              <Typography variant="subtitle2" sx={{ mb: 1 }}>
                {t("MITM Script")}
              </Typography>
              <TextField
                fullWidth
                multiline
                minRows={6}
                value={mitmScript ?? ""}
                onChange={(e) => setMitmScript(e.target.value)}
                placeholder={
                  "let obj = JSON.parse($response.body);\n$done({ body: JSON.stringify(obj) });"
                }
                spellCheck="false"
                sx={{
                  "& .MuiOutlinedInput-root": { borderRadius: "16px" },
                  textarea: { fontFamily: "monospace" },
                }}
              />

              <Stack direction="row" spacing={2} sx={{ mt: 2 }}>
                <Button
                  variant="contained"
                  sx={{ borderRadius: "999px" }}
                  onClick={onSaveMitm}
                >
                  {t("Save")}
                </Button>
                <Button
                  variant="outlined"
                  sx={{ borderRadius: "999px" }}
                  onClick={onExportCa}
                >
                  {t("Export CA")}
                </Button>
              </Stack>
            </Paper>
          </Box>
        )}
      </Box>
    </BasePage>
  );
}
