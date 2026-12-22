import { BasePage } from "@/components/base";
import { ProviderButton } from "@/components/proxy/provider-button";
import { ProxyGroups } from "@/components/proxy/proxy-groups";
import { NotificationType, useNotification } from "@/hooks/use-notification";
import { useVerge } from "@/hooks/use-verge";
import {
  closeAllConnections,
  getLuckyConfig,
  updateConfigs,
} from "@/services/api";
import { patchLuckyConfig } from "@/services/cmds";
import { Box, Button, ButtonGroup } from "@mui/material";
import { useLockFn } from "ahooks";
import { useEffect, useMemo } from "react";
import { useTranslation } from "react-i18next";
import useSWR from "swr";

export default function ProxyPage() {
  const { t } = useTranslation();

  const { data: luckyConfig, mutate: mutateLucky } = useSWR(
    "getLuckyConfig",
    getLuckyConfig,
  );

  const { verge } = useVerge();

  const modeList = useMemo(() => {
    if (
      verge?.lucky_core === "mihomo" ||
      verge?.lucky_core === "mihomo-alpha"
    ) {
      return ["rule", "global", "direct"];
    }
    return ["rule", "global", "direct", "script"];
  }, [verge?.lucky_core]);

  const curMode = luckyConfig?.mode?.toLowerCase();

  const onChangeMode = useLockFn(async (mode: string) => {
    try {
      await updateConfigs({ mode });
      if (mode !== curMode && verge?.auto_close_connection) {
        closeAllConnections().catch(() => {});
      }
      await patchLuckyConfig({ mode });
    } catch (err: any) {
      useNotification({
        title: t("Error"),
        body: err.message || err.toString(),
        type: NotificationType.Error,
      });
    } finally {
      // core may already have changed even if persisting failed
      mutateLucky();
    }
  });

  useEffect(() => {
    if (verge && curMode && !modeList.includes(curMode)) {
      onChangeMode("rule");
    }
  }, [curMode, modeList]);

  return (
    <BasePage
      full
      contentStyle={{ height: "100%", backgroundColor: "transparent" }} // 设置主内容透明
      title={t("Proxy Groups")}
      header={
        <Box
          display="flex"
          alignItems="center"
          gap={1}
          sx={{ backgroundColor: "transparent" }} // 设置 header 透明
        >
          <ProviderButton />

          <ButtonGroup size="small">
            {modeList.map((mode) => (
              <Button
                key={mode}
                variant={mode === curMode ? "contained" : "outlined"}
                onClick={() => onChangeMode(mode)}
                sx={{ textTransform: "capitalize" }}
              >
                {t(mode)}
              </Button>
            ))}
          </ButtonGroup>
        </Box>
      }
    >
      <Box sx={{ backgroundColor: "transparent", height: "100%" }}>
        <ProxyGroups mode={curMode!} />
      </Box>
    </BasePage>
  );
}
