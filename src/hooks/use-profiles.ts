import {
  getProfiles,
  getProxies,
  patchProfile,
  patchProfilesConfig,
  selectProxy,
} from "@/services/cmds";
import useSWR, { mutate } from "swr";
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

  const activateSelected = async () => {
    const proxiesData = await getProxies();
    const profileData = await getProfiles();

    if (!profileData || !proxiesData) return;

    const current = profileData.items?.find(
      (e) => e && e.uid === profileData.current,
    );

    if (!current) return;

    const { selected = [] } = current;
    const selectedMap = Object.fromEntries(
      selected.map((each) => [each.name!, each.now!]),
    );

    const newSelected: typeof selected = [];
    const { global, groups } = proxiesData;
    const tasks: { name: string; now: string }[] = [];

    [global, ...groups].forEach(({ type, name, now, all }) => {
      if (!now || (type !== "Selector" && type !== "Fallback")) return;

      const selectedNow = selectedMap[name];

      const exists =
        selectedNow == null ||
        !all?.length ||
        all.some((p) => p.name === selectedNow);
      newSelected.push({ name, now: exists ? (selectedNow ?? now) : now });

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
          tasks.map((task) => selectProxy(task.name, task.now)),
        )
      : [];

    if (tasks.length) {
      await mutate("getProxies", getProxies());
    }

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
