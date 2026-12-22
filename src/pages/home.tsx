import { BasePage } from "@/components/base";
import MDYSwitch from "@/components/common/mdy-switch";
import { useClashInfo } from "@/hooks/use-clash";
import { useVerge } from "@/hooks/use-verge";
import { useVisibility } from "@/hooks/use-visibility";
import { useWebsocket } from "@/hooks/use-websocket";
import { getConnections } from "@/services/api";
import { getProxies } from "@/services/cmds";
import parseTraffic from "@/utils/parse-traffic";
import { ArrowDownward, ArrowUpward, LinkRounded } from "@mui/icons-material";
import { Box, Grid, Paper, Stack, Typography } from "@mui/material";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import useSWR from "swr";

const glassCard = {
  borderRadius: "24px",
  padding: 2.5,
  height: "100%",
  background: "var(--glass-card)",
  border: "1px solid var(--glass-border)",
  backdropFilter: "blur(6px)",
  boxShadow: "none",
} as const;

function Card({ title, children }: { title: string; children: ReactNode }) {
  return (
    <Paper sx={glassCard}>
      <Typography variant="subtitle2" color="text.secondary" sx={{ mb: 1.5 }}>
        {title}
      </Typography>
      {children}
    </Paper>
  );
}

const fmt = (num?: number) => {
  const [val, unit] = parseTraffic(num ?? 0);
  return `${val} ${unit}`;
};

export default function HomePage() {
  const { t } = useTranslation();
  const { verge, patchVerge } = useVerge();
  const { clashInfo } = useClashInfo();
  const pageVisible = useVisibility();

  // 实时速度（和顶栏流量同一种 websocket 方式）
  const [traffic, setTraffic] = useState({ up: 0, down: 0 });
  const { connect, disconnect } = useWebsocket((event) => {
    setTraffic(JSON.parse(event.data) as ITrafficItem);
  });
  const server = clashInfo?.server;
  const secret = clashInfo?.secret || "";
  useEffect(() => {
    if (!server || !pageVisible) return;
    connect(`ws://${server}/traffic?token=${encodeURIComponent(secret)}`);
    return () => disconnect();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [server, secret, pageVisible]);

  const { data: connections } = useSWR("getConnections", getConnections, {
    refreshInterval: 2000,
  });
  const { data: proxies } = useSWR("getProxies", getProxies, {
    refreshInterval: 5000,
  });

  const currentNode = useMemo(() => {
    const groups = proxies?.groups || [];
    const auto = groups.find((g) => g.name === "自动选择");
    if (auto?.now) return { group: auto.name, now: auto.now };
    const first = groups.find((g) => g.type === "Selector" && g.now);
    if (first) return { group: first.name, now: first.now };
    if (proxies?.global?.now)
      return { group: "GLOBAL", now: proxies.global.now };
    return null;
  }, [proxies]);

  // 策略分布：按连接 chains 的最后一项（策略组）统计
  const distribution = useMemo(() => {
    const counts = new Map<string, number>();
    for (const conn of connections?.connections || []) {
      const policy = conn.chains?.[conn.chains.length - 1] || "DIRECT";
      counts.set(policy, (counts.get(policy) || 0) + 1);
    }
    return [...counts.entries()].sort((a, b) => b[1] - a[1]).slice(0, 8);
  }, [connections]);
  const maxCount = distribution[0]?.[1] || 1;
  const connCount = connections?.connections?.length ?? 0;

  return (
    <BasePage title={t("Home")}>
      <Grid container spacing={2}>
        <Grid item xs={12} sm={6} lg={3}>
          <Card title={t("enable_system_proxy")}>
            <Stack direction="row" alignItems="center" spacing={1.5}>
              <MDYSwitch
                checked={verge?.enable_system_proxy ?? false}
                onChange={(e) =>
                  patchVerge({ enable_system_proxy: e.target.checked })
                }
              />
              <Typography variant="h6">
                {verge?.enable_system_proxy ? t("Enable") : t("Disable")}
              </Typography>
            </Stack>
            <Typography variant="body2" color="text.secondary" sx={{ mt: 1 }}>
              {t("Current Node")}：
              {currentNode ? `${currentNode.group} / ${currentNode.now}` : "-"}
            </Typography>
          </Card>
        </Grid>

        <Grid item xs={12} sm={6} lg={3}>
          <Card title={t("Traffic Speed")}>
            <Stack spacing={0.5}>
              <Typography variant="h6">
                <ArrowUpward sx={{ fontSize: 16, color: "#6C4CF1" }} />{" "}
                {fmt(traffic.up)}/s
              </Typography>
              <Typography variant="h6">
                <ArrowDownward sx={{ fontSize: 16, color: "#6C4CF1" }} />{" "}
                {fmt(traffic.down)}/s
              </Typography>
            </Stack>
          </Card>
        </Grid>

        <Grid item xs={12} sm={6} lg={3}>
          <Card title={`${t("Upload Total")} / ${t("Download Total")}`}>
            <Stack spacing={0.5}>
              <Typography variant="h6">
                {t("Upload")} {fmt(connections?.uploadTotal)}
              </Typography>
              <Typography variant="h6">
                {t("Download")} {fmt(connections?.downloadTotal)}
              </Typography>
            </Stack>
          </Card>
        </Grid>

        <Grid item xs={12} sm={6} lg={3}>
          <Card title={t("Active Connections")}>
            <Typography variant="h4">
              <LinkRounded sx={{ color: "#6C4CF1", mr: 1 }} />
              {connCount}
            </Typography>
          </Card>
        </Grid>

        <Grid item xs={12}>
          <Card title={t("Policy Distribution")}>
            {distribution.length === 0 ? (
              <Typography color="text.secondary">-</Typography>
            ) : (
              <Stack spacing={1}>
                {distribution.map(([policy, count]) => (
                  <Box
                    key={policy}
                    sx={{ display: "flex", alignItems: "center", gap: 2 }}
                  >
                    <Typography
                      variant="body2"
                      sx={{
                        width: 160,
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                      title={policy}
                    >
                      {policy}
                    </Typography>
                    <Box
                      sx={{
                        flex: 1,
                        height: 10,
                        borderRadius: 5,
                        background: "var(--glass-border)",
                        overflow: "hidden",
                      }}
                    >
                      <Box
                        sx={{
                          width: `${(count / maxCount) * 100}%`,
                          height: "100%",
                          borderRadius: 5,
                          background: "linear-gradient(90deg,#6C4CF1,#8B6FF5)",
                        }}
                      />
                    </Box>
                    <Typography variant="body2" sx={{ width: 40 }}>
                      {count}
                    </Typography>
                  </Box>
                ))}
              </Stack>
            )}
          </Card>
        </Grid>
      </Grid>
    </BasePage>
  );
}
