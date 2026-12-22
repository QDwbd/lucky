import axios, { AxiosInstance } from "axios";
import { getLuckyInfo } from "./cmds";

let axiosIns: AxiosInstance = null!;
let axiosSeq = 0;

export const getAxios = async (force: boolean = false) => {
  if (axiosIns && !force) return axiosIns;
  const seq = ++axiosSeq;

  let server = "";
  let secret = "";

  try {
    const info = await getLuckyInfo();

    if (info?.server) {
      server = info.server;

      if (server.startsWith(":")) server = `127.0.0.1${server}`;
      else if (/^\d+$/.test(server)) server = `127.0.0.1:${server}`;
    }
    if (info?.secret) secret = info?.secret;
  } catch {}

  const instance = axios.create({
    baseURL: `http://${server}`,
    headers: secret ? { Authorization: `Bearer ${secret}` } : {},
    timeout: 15000,
  });
  instance.interceptors.response.use((r) => r.data);

  if (server && seq === axiosSeq) axiosIns = instance;
  return instance;
};

export const getVersion = async () => {
  const instance = await getAxios();
  return instance.get("/version") as Promise<{
    premium: boolean;
    meta?: boolean;
    version: string;
  }>;
};

export const getLuckyConfig = async () => {
  const instance = await getAxios();
  return instance.get("/configs") as Promise<IConfigData>;
};

export const updateConfigs = async (config: Partial<IConfigData>) => {
  const instance = await getAxios();
  return instance.patch("/configs", config);
};

export const getRules = async () => {
  const instance = await getAxios();
  const response = await instance.get<any, any>("/rules");
  return response?.rules as IRuleItem[];
};

export const getProviders = async () => {
  const instance = await getAxios();
  const response = await instance.get<any, any>("/providers/proxies");

  const providers = (response?.providers || {}) as Record<
    string,
    IProviderItem
  >;

  return Object.fromEntries(
    Object.entries(providers).filter(([, item]) => {
      const type = item.vehicleType?.toLowerCase();
      return type === "http" || type === "file";
    }),
  );
};

export type IProxies = {
  global: IProxyGroupItem;
  direct: IProxyItem;
  groups: IProxyGroupItem[];
  records: Record<string, IProxyItem>;
  proxies: IProxyItem[];
};

export const providerHealthCheck = async (name: string) => {
  const instance = await getAxios();
  return instance.get(
    `/providers/proxies/${encodeURIComponent(name)}/healthcheck`,
  );
};

export const getConnections = async () => {
  const instance = await getAxios();
  const result = await instance.get("/connections");
  return result as any as IConnections;
};

export const deleteConnection = async (id: string) => {
  const instance = await getAxios();
  await instance.delete<any, any>(`/connections/${encodeURIComponent(id)}`);
};

export const closeAllConnections = async () => {
  const instance = await getAxios();
  await instance.delete<any, any>(`/connections`);
};

export interface ProviderRules {
  behavior: string;
  format: string;
  name: string;
  ruleCount: number;
  type: string;
  updatedAt: string;
  vehicleType: string;
}

export const getRulesProviders = async () => {
  const instance = await getAxios();
  const response = await instance.get<any, any>("/providers/rules");
  return Object.values(response.providers || {}) as ProviderRules[];
};

export const updateRulesProviders = async (name: string) => {
  const instance = await getAxios();
  return instance.put(`/providers/rules/${encodeURIComponent(name)}`);
};
