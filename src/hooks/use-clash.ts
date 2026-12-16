import useSWR, { mutate } from "swr";
import { useLockFn } from "ahooks";
import {
  getAxios,
  getClashConfig,
  getVersion,
  updateConfigs,
} from "@/services/api";
import { getClashInfo, patchClashConfig } from "@/services/cmds";

export const useClash = () => {
  const { data: clash, mutate: mutateClash } = useSWR(
    "getClashConfig",
    getClashConfig,
  );

  const { data: versionData } = useSWR("getVersion", getVersion);

  const patchClash = useLockFn(async (patch: Partial<IConfigData>) => {
    try {
      await updateConfigs(patch);
      await patchClashConfig(patch);
    } finally {
      // core may already have changed even if persisting failed
      mutateClash();
    }
  });

  const version = versionData?.premium
    ? `${versionData.version} Premium`
    : versionData?.meta
      ? `${versionData.version} Meta`
      : versionData?.version || "-";

  return {
    clash,
    version,
    patchClash,
  };
};

export const useClashInfo = () => {
  const { data: clashInfo, mutate: mutateInfo } = useSWR(
    "getClashInfo",
    getClashInfo,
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

    await patchClashConfig(patch);
    // 刷新接口 before revalidating so requests use the new address/secret
    await getAxios(true);
    mutateInfo();
    mutate("getClashConfig");
  };

  return {
    clashInfo,
    patchInfo,
  };
};
