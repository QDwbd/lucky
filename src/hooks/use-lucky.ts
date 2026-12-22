import useSWR, { mutate } from "swr";
import { useLockFn } from "ahooks";
import {
  getAxios,
  getLuckyConfig,
  getVersion,
  updateConfigs,
} from "@/services/api";
import { getLuckyInfo, patchLuckyConfig } from "@/services/cmds";

export const useLucky = () => {
  const { data: lucky, mutate: mutateLucky } = useSWR(
    "getLuckyConfig",
    getLuckyConfig,
  );

  const { data: versionData } = useSWR("getVersion", getVersion);

  const patchLucky = useLockFn(async (patch: Partial<IConfigData>) => {
    try {
      await updateConfigs(patch);
      await patchLuckyConfig(patch);
    } finally {
      // core may already have changed even if persisting failed
      mutateLucky();
    }
  });

  const version = versionData?.premium
    ? `${versionData.version} Premium`
    : versionData?.meta
      ? `${versionData.version} Meta`
      : versionData?.version || "-";

  return {
    lucky,
    version,
    patchLucky,
  };
};

export const useLuckyInfo = () => {
  const { data: luckyInfo, mutate: mutateInfo } = useSWR(
    "getLuckyInfo",
    getLuckyInfo,
  );

  const patchInfo = async (
    patch: Partial<
      Pick<IConfigData, "mixed-port" | "external-controller" | "secret">
    >,
  ) => {
    const hasInfo =
      patch["mixed-port"] != null ||
      patch["external-controller"] != null ||
      patch.secret != null;

    if (!hasInfo) return;

    if (patch["mixed-port"] != null) {
      const port = patch["mixed-port"];
      if (!Number.isInteger(port) || port < 1000) {
        throw new Error("The port should not < 1000");
      }
      if (port > 65535) {
        throw new Error("The port should not > 65535");
      }
    }

    await patchLuckyConfig(patch);
    // 刷新接口 before revalidating so requests use the new address/secret
    await getAxios(true);
    mutateInfo();
    mutate("getLuckyConfig");
  };

  return {
    luckyInfo,
    patchInfo,
  };
};
