import dayjs from "dayjs";
import { useEffect } from "react";
import { useRecoilValue, useSetRecoilState } from "recoil";
import { getLuckyLogs } from "@/services/cmds";
import { useLuckyInfo } from "@/hooks/use-lucky";
import { atomEnableLog, atomLogData } from "@/services/states";
import { useWebsocket } from "@/hooks/use-websocket";

const MAX_LOG_NUM = 1000;

export const useLogSetup = () => {
  const { luckyInfo } = useLuckyInfo();

  const enableLog = useRecoilValue(atomEnableLog);
  const setLogData = useSetRecoilState(atomLogData);

  const { connect, disconnect } = useWebsocket((event) => {
    const data = JSON.parse(event.data) as ILogItem;
    const time = dayjs().format("MM-DD HH:mm:ss");
    setLogData((l) => {
      if (l.length >= MAX_LOG_NUM) l.shift();
      return [...l, { ...data, time }];
    });
  });

  const server = luckyInfo?.server;
  const secret = luckyInfo?.secret || "";

  useEffect(() => {
    if (!enableLog || !server) return;
    let cancelled = false;

    const start = () => {
      if (!cancelled) {
        connect(`ws://${server}/logs?token=${encodeURIComponent(secret)}`);
      }
    };
    getLuckyLogs()
      .then((logs) => {
        if (!cancelled) setLogData(logs);
        start();
      })
      .catch(start);

    return () => {
      cancelled = true;
      disconnect();
    };
  }, [server, secret, enableLog]);
};
