import {
  getProfiles,
  patchProfile,
  patchProfilesConfig,
} from "@/services/cmds";
import useSWR, { mutate } from "swr";
import { updateProxy } from "@/services/api";
import { getProxies } from "@/services/cmds";
export const useProfiles = () => {
  const { data: profiles, mutate: mutateProfiles } = useSWR(
    "getProfiles",
    getProfiles,
  );

  const patchProfiles = async (value: Partial<IProfilesConfig>) => {
    await patchProfilesConfig(value);
    mutateProfiles();
  };

  const patchCurrent = async (value: Partial<IProfileItem>) => {
    if (profiles?.current) {
      await patchProfile(profiles.current, value);
      mutateProfiles();
    }
  };

  // 根据selected的节点选择
  const activateSelected = async () => {
    const proxiesData = await getProxies();
    const profileData = await getProfiles();

    if (!profileData || !proxiesData) return;

    const current = profileData.items?.find(
      (e) => e && e.uid === profileData.current,
    );

    if (!current) return;

    // init selected array
    const { selected = [] } = current;
    const selectedMap = Object.fromEntries(
      selected.map((each) => [each.name!, each.now!]),
    );

    const newSelected: typeof selected = [];
    const { global, groups } = proxiesData;
    const tasks: { name: string; now: string }[] = [];

    [global, ...groups].forEach(({ type, name, now, all }) => {
      // manual switching (and the tray) also allow Fallback groups,
      // so their saved selection must not be pruned here
      if (!now || (type !== "Selector" && type !== "Fallback")) return;

      const selectedNow = selectedMap[name];
      // saved node no longer exists in this group: keep the current one
      const exists =
        selectedNow == null ||
        !all?.length ||
        all.some((p) => p.name === selectedNow);
      newSelected.push({ name, now: exists ? (selectedNow ?? now) : now });

      // only switch to a node the group actually lists; with an empty
      // `all` the saved selection is kept above but switching would fail
      if (
        selectedNow != null &&
        selectedNow !== now &&
        all?.some((p) => p.name === selectedNow)
      ) {
        tasks.push({ name, now: selectedNow });
      }
    });

    const results = tasks.length
      ? await Promise.allSettled(
          tasks.map((task) => updateProxy(task.name, task.now)),
        )
      : [];

    // refresh first: a patch failure below must not leave the proxy
    // list showing the pre-switch state
    if (tasks.length) {
      await mutate("getProxies", getProxies());
    }

    // save the pruned selection even if no switch was needed;
    // an empty list means proxies are not ready, keep the saved one
    if (
      newSelected.length &&
      JSON.stringify(newSelected) !== JSON.stringify(selected)
    ) {
      await patchProfile(profileData.current!, { selected: newSelected });
    }

    const failed = results.find((r) => r.status === "rejected");
    if (failed) throw (failed as PromiseRejectedResult).reason;
  };

  return {
    profiles,
    current: profiles?.items?.find((p) => p && p.uid === profiles.current),
    activateSelected,
    patchProfiles,
    patchCurrent,
    mutateProfiles,
  };
};
