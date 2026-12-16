import { useRef, useEffect } from "react";

type WsMsgFn = (event: MessageEvent<any>) => void;

interface WsOptions {
  errorCount?: number; // default is 5
  retryInterval?: number; // default is 2500
  onError?: () => void;
}

export const useWebsocket = (onMessage: WsMsgFn, options?: WsOptions) => {
  const wsRef = useRef<WebSocket | null>(null);
  const timerRef = useRef<number | null>(null);
  // bumped on every connect/disconnect so stale sockets/timers do nothing
  const genRef = useRef(0);

  const disconnect = () => {
    genRef.current += 1;
    if (timerRef.current) {
      clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    if (wsRef.current) {
      wsRef.current.close();
      wsRef.current = null;
    }
  };

  const connect = (url: string) => {
    if (!url) return;
    disconnect();
    const gen = genRef.current;
    const retryInterval = options?.retryInterval ?? 2500;
    let retries = options?.errorCount ?? 5;

    const connectHelper = () => {
      if (gen !== genRef.current) return;
      const ws = new WebSocket(url);
      wsRef.current = ws;

      ws.addEventListener("message", onMessage);
      ws.addEventListener("open", () => {
        retries = options?.errorCount ?? 5;
      });
      // an "error" event is always followed by "close", retry there only
      ws.addEventListener("close", () => {
        if (gen !== genRef.current || wsRef.current !== ws) return;
        wsRef.current = null;
        if (retries > 0) {
          retries -= 1;
          timerRef.current = window.setTimeout(connectHelper, retryInterval);
        } else {
          options?.onError?.();
        }
      });
    };

    connectHelper();
  };

  useEffect(() => {
    // Cleanup on component unmount
    return () => {
      disconnect();
    };
  }, []);

  return { connect, disconnect };
};
