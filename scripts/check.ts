import AdmZip from "adm-zip";
import fs from "fs-extra";
import { HttpsProxyAgent } from "https-proxy-agent";
import fetch, { type RequestInit } from "node-fetch";
import { execSync } from "node:child_process";
import { createHash } from "node:crypto";
import os from "node:os";
import path from "node:path";

import versionManifest from "../manifest/version.json";
import { TAURI_APP_DIR, cwd } from "./utils/env";
import { colorize, consola } from "./utils/logger";

const TEMP_DIR = path.join(cwd, "node_modules/.verge");
const FORCE = process.argv.includes("--force");

function argValue(flag: string): string | undefined {
  const index = process.argv.indexOf(flag);
  if (index === -1) return undefined;
  const value = process.argv[index + 1];
  if (!value || value.startsWith("--")) {
    throw new Error(`${flag} requires a value`);
  }
  return value;
}

const SIDECAR_HOST: string | undefined =
  argValue("--sidecar-host") ??
  execSync("rustc -vV")
    .toString()
    ?.match(/(?<=host: ).+(?=\s*)/g)?.[0];

if (!SIDECAR_HOST) {
  throw new Error("SIDECAR_HOST not found");
}

const MIHOMO_VERSION = versionManifest.latest.mihomo;
const MIHOMO_URL_PREFIX = `https://github.com/MetaCubeX/mihomo/releases/download/${MIHOMO_VERSION}`;

const MIHOMO_ALPHA_VERSION = versionManifest.latest.mihomo_alpha;
const MIHOMO_ALPHA_URL_PREFIX = `https://github.com/MetaCubeX/mihomo/releases/download/Prerelease-Alpha`;

const ARCH = argValue("--arch");

const platform = process.platform;
const arch = ARCH ? ARCH : process.arch;

consola.debug(colorize`platform {yellow ${platform}}`);
consola.debug(colorize`arch {yellow ${arch}}`);
consola.debug(colorize`sidecar-host {yellow ${SIDECAR_HOST}}`);

if (platform !== "win32" || arch !== "x64") {
  throw new Error(`lucky meta unsupported platform "${platform}-${arch}"`);
}

interface BinInfo {
  name: string;
  targetFile: string;
  exeFile: string;
  tmpFile: string;
  downloadURL: string;
}

function mihomo(): BinInfo {
  const template = versionManifest.arch_template.mihomo["windows-x86_64"];
  const tmpFile = template.replace("{}", MIHOMO_VERSION);
  return {
    name: "mihomo",
    targetFile: `mihomo-${SIDECAR_HOST}.exe`,
    exeFile: `${template.replace("-{}.zip", "")}.exe`,
    tmpFile,
    downloadURL: `${MIHOMO_URL_PREFIX}/${tmpFile}`,
  };
}

function mihomoAlpha(): BinInfo {
  const template = versionManifest.arch_template.mihomo_alpha["windows-x86_64"];
  const tmpFile = template.replace("{}", MIHOMO_ALPHA_VERSION);
  return {
    name: "mihomo-alpha",
    targetFile: `mihomo-alpha-${SIDECAR_HOST}.exe`,
    exeFile: `${template.replace("-{}.zip", "")}.exe`,
    tmpFile,
    downloadURL: `${MIHOMO_ALPHA_URL_PREFIX}/${tmpFile}`,
  };
}

async function isUpToDate(name: string, downloadURL: string) {
  const stamp = path.join(TEMP_DIR, `${name}.version`);
  return (
    (await fs.pathExists(stamp)) &&
    (await fs.readFile(stamp, "utf-8")) === downloadURL
  );
}

async function writeStamp(name: string, downloadURL: string) {
  await fs.mkdirp(TEMP_DIR);
  await fs.writeFile(path.join(TEMP_DIR, `${name}.version`), downloadURL);
}

async function resolveSidecar(binInfo: BinInfo) {
  const { name, targetFile, tmpFile, exeFile, downloadURL } = binInfo;
  consola.debug(colorize`resolve {cyan ${name}}...`);

  const sidecarDir = path.join(TAURI_APP_DIR, "sidecar");
  const sidecarPath = path.join(sidecarDir, targetFile);

  await fs.mkdirp(sidecarDir);
  if (
    !FORCE &&
    (await fs.pathExists(sidecarPath)) &&
    (await isUpToDate(name, downloadURL))
  )
    return;

  const tempDir = path.join(TEMP_DIR, name);
  const tempFile = path.join(tempDir, tmpFile);
  const tempExe = path.join(tempDir, exeFile);

  await fs.mkdirp(tempDir);
  try {
    if (!(await fs.pathExists(tempFile))) {
      await downloadFile(downloadURL, tempFile);
    }
    if (tmpFile.endsWith(".zip")) {
      const zip = new AdmZip(tempFile);
      zip.getEntries().forEach((entry) => {
        consola.debug(
          colorize`"{green ${name}}" entry name ${entry.entryName}`,
        );
      });
      zip.extractAllTo(tempDir, true);
      await fs.rename(tempExe, sidecarPath);
      consola.debug(colorize`{green "${name}"} unzip finished`);
    } else {
      await fs.rename(tempFile, sidecarPath);
      consola.info(colorize`{green "${name}"} rename finished`);
    }
    await writeStamp(name, downloadURL);
    consola.success(colorize`resolve {green ${name}} finished`);
  } finally {
    await fs.remove(tempDir).catch(() => {});
  }
}

async function resolveWintun() {
  const url = "https://www.wintun.net/builds/wintun-0.14.1.zip";

  const sha256 =
    "07c256185d6ee3652e09fa55c0b673e2624b565e02c4b9091c79ca7d2f24ef51";

  const tempDir = path.join(TEMP_DIR, "wintun");
  const tempZip = path.join(tempDir, "wintun.zip");

  const wintunPath = path.join(tempDir, "wintun/bin/amd64/wintun.dll");
  const targetPath = path.join(TAURI_APP_DIR, "resources", "wintun.dll");

  if (
    !FORCE &&
    (await fs.pathExists(targetPath)) &&
    (await isUpToDate("wintun", `${url}#${sha256}`))
  )
    return;

  await fs.mkdirp(tempDir);
  try {
    if (!(await fs.pathExists(tempZip))) {
      await downloadFile(url, tempZip, sha256);
    }

    const zip = new AdmZip(tempZip);
    zip.extractAllTo(tempDir, true);

    if (!(await fs.pathExists(wintunPath))) {
      throw new Error(`path not found "${wintunPath}"`);
    }

    await fs.mkdirp(path.dirname(targetPath));
    await fs.rename(wintunPath, targetPath);
  } catch (err) {
    await fs.remove(tempDir).catch(() => {});
    throw err;
  }
  await fs.remove(tempDir).catch(() => {});
  await writeStamp("wintun", `${url}#${sha256}`);

  consola.success(colorize`resolve {green wintun.dll} finished`);
}

async function resolveResource(binInfo: {
  file: string;
  downloadURL: string;

  sha256?: string;

  sha256URL?: string;
}) {
  const { file, downloadURL, sha256URL } = binInfo;
  const sha256 = sha256URL ? await fetchSha256(sha256URL) : binInfo.sha256;

  const stampValue = sha256 ? `${downloadURL}#${sha256}` : downloadURL;

  const resDir = path.join(TAURI_APP_DIR, "resources");
  const targetPath = path.join(resDir, file);

  if (
    !FORCE &&
    (await fs.pathExists(targetPath)) &&
    (await isUpToDate(file, stampValue))
  )
    return;

  await fs.mkdirp(resDir);
  await downloadFile(downloadURL, targetPath, sha256);
  await writeStamp(file, stampValue);

  consola.success(colorize`resolve {green ${file}} finished`);
}

async function fetchWithProxy(url: string) {
  const options: Partial<RequestInit> = {};

  const httpProxy =
    process.env.HTTP_PROXY ||
    process.env.http_proxy ||
    process.env.HTTPS_PROXY ||
    process.env.https_proxy;

  if (httpProxy) {
    options.agent = new HttpsProxyAgent(httpProxy);
  }

  return fetch(url, {
    ...options,
    method: "GET",
    headers: { "Content-Type": "application/octet-stream" },
    signal: AbortSignal.timeout(120_000),
  });
}

async function fetchSha256(url: string) {
  const response = await fetchWithProxy(url);
  if (!response.ok) {
    throw new Error(`download failed: ${response.status} ${url}`);
  }
  const match = (await response.text()).match(/^[0-9a-fA-F]{64}/);
  if (!match) {
    throw new Error(`invalid sha256sum file: ${url}`);
  }
  return match[0].toLowerCase();
}

async function downloadFile(url: string, filePath: string, sha256?: string) {
  const response = await fetchWithProxy(url);
  if (!response.ok) {
    throw new Error(`download failed: ${response.status} ${url}`);
  }
  const buffer = await response.arrayBuffer();
  if (buffer.byteLength === 0) {
    throw new Error(`download failed: empty file ${url}`);
  }
  if (sha256) {
    const actual = createHash("sha256")
      .update(new Uint8Array(buffer))
      .digest("hex");
    if (actual !== sha256.toLowerCase()) {
      throw new Error(
        `sha256 mismatch for ${url}: expected ${sha256}, got ${actual}`,
      );
    }
  }
  const tmpPath = `${filePath}.tmp`;
  try {
    await fs.writeFile(tmpPath, new Uint8Array(buffer));
    await fs.rename(tmpPath, filePath);
  } catch (err) {
    await fs.remove(tmpPath).catch(() => {});
    throw err;
  }

  consola.debug(colorize`download finished {gray "${url}"}`);
}

const SERVICE_URL =
  "https://github.com/libnyanpasu/nyanpasu-runtime/releases/download/latest";
const resolveService = () =>
  resolveResource({
    file: "clash-verge-service.exe",
    downloadURL: `${SERVICE_URL}/clash-verge-service.exe`,
    sha256: "c7a1687a657fd1f691d94302e7dcf4c3d960b977f9ffb4de236ff0f83b98e58b",
  });
const resolveInstall = () =>
  resolveResource({
    file: "install-service.exe",
    downloadURL: `${SERVICE_URL}/install-service.exe`,
    sha256: "95e82a404d24a15cf310243721c3357c77db837f0c2a275e692742f4f9c37754",
  });
const resolveUninstall = () =>
  resolveResource({
    file: "uninstall-service.exe",
    downloadURL: `${SERVICE_URL}/uninstall-service.exe`,
    sha256: "a061a87f74be66408e2c7352db9ea405355902da7c43accb95a1fbfe5fa070bf",
  });

const GEO_URL =
  "https://github.com/MetaCubeX/meta-rules-dat/releases/download/latest";
const resolveMmdb = () =>
  resolveResource({
    file: "Country.mmdb",
    downloadURL: `${GEO_URL}/country.mmdb`,
    sha256URL: `${GEO_URL}/country.mmdb.sha256sum`,
  });
const resolveGeosite = () =>
  resolveResource({
    file: "geosite.dat",
    downloadURL: `${GEO_URL}/geosite.dat`,
    sha256URL: `${GEO_URL}/geosite.dat.sha256sum`,
  });
const resolveGeoIP = () =>
  resolveResource({
    file: "geoip.dat",
    downloadURL: `${GEO_URL}/geoip.dat`,
    sha256URL: `${GEO_URL}/geoip.dat.sha256sum`,
  });

const resolveEnableLoopback = () =>
  resolveResource({
    file: "enableLoopback.exe",
    downloadURL: `https://github.com/Kuingsmile/uwp-tool/releases/download/latest/enableLoopback.exe`,
    sha256: "f0c328376bd5ae0ef3b0eb19ac1f343c24a9abfe7bc1008d3b2f6ef3573d04d1",
  });

const tasks = [
  {
    name: "mihomo",
    func: () => resolveSidecar(mihomo()),
    retry: 5,
  },
  {
    name: "mihomo-alpha",
    func: () => resolveSidecar(mihomoAlpha()),
    retry: 5,
  },
  { name: "wintun", func: resolveWintun, retry: 5 },
  { name: "service", func: resolveService, retry: 5 },
  { name: "install", func: resolveInstall, retry: 5 },
  { name: "uninstall", func: resolveUninstall, retry: 5 },
  { name: "mmdb", func: resolveMmdb, retry: 5 },
  { name: "geosite", func: resolveGeosite, retry: 5 },
  { name: "geoip", func: resolveGeoIP, retry: 5 },
  {
    name: "enableLoopback",
    func: resolveEnableLoopback,
    retry: 5,
  },
];

const failures: string[] = [];

async function runTask() {
  const task = tasks.shift();
  if (!task) return;

  try {
    for (let i = 0; i < task.retry; i++) {
      try {
        await task.func();
        break;
      } catch (err) {
        consola.warn(`task::${task.name} try ${i} ==`, (err as Error).message);
        if (i === task.retry - 1) {
          throw new Error(
            `task::${task.name} failed: ${(err as Error).message}`,
          );
        }
        await new Promise((resolve) => setTimeout(resolve, (i + 1) * 2000));
      }
    }
  } catch (err) {
    failures.push((err as Error).message);
  }
  return runTask();
}

const resourcesDir = path.join(TAURI_APP_DIR, "resources");
if (await fs.pathExists(resourcesDir)) {
  for (const file of await fs.readdir(resourcesDir)) {
    if (file.endsWith(".tmp")) {
      await fs.remove(path.join(resourcesDir, file));
    }
  }
}

consola.start("start check and download resources...");
const jobs = new Array(Math.min(4, Math.ceil(os.cpus().length / 2) || 2))
  .fill(0)
  .map(() => runTask());

await Promise.all(jobs);
if (failures.length > 0) {
  for (const failure of failures) {
    consola.fatal(failure);
  }
  process.exit(1);
}
consola.success("all resources download finished");
