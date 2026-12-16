import AdmZip from "adm-zip";
import fs from "fs-extra";
import { HttpsProxyAgent } from "https-proxy-agent";
import fetch, { type RequestInit } from "node-fetch";
import { execSync } from "node:child_process";
import os from "node:os";
import path from "node:path";

import versionManifest from "../manifest/version.json";
import { TAURI_APP_DIR, cwd } from "./utils/env";
import { colorize, consola } from "./utils/logger";

const TEMP_DIR = path.join(cwd, "node_modules/.verge");
const FORCE = process.argv.includes("--force");

// Value of a `--flag value` argument; a flag without a value is an
// error instead of silently taking the next flag (or undefined).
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

/* ======= mihomo ======= */
const MIHOMO_VERSION = versionManifest.latest.mihomo;
const MIHOMO_URL_PREFIX = `https://github.com/MetaCubeX/mihomo/releases/download/${MIHOMO_VERSION}`;

/* ======= mihomo alpha ======= */
// alpha version comes from the manifest too, same as stable.
// (It used to be fetched live here, so the packaged alpha never
// matched the version recorded in manifest/version.json.)
const MIHOMO_ALPHA_VERSION = versionManifest.latest.mihomo_alpha;
const MIHOMO_ALPHA_URL_PREFIX = `https://github.com/MetaCubeX/mihomo/releases/download/Prerelease-Alpha`;

const ARCH = argValue("--arch");

const platform = process.platform;
const arch = ARCH ? ARCH : process.arch;

consola.debug(colorize`platform {yellow ${platform}}`);
consola.debug(colorize`arch {yellow ${arch}}`);
consola.debug(colorize`sidecar-host {yellow ${SIDECAR_HOST}}`);

if (platform !== "win32" || arch !== "x64") {
  throw new Error(`clash meta unsupported platform "${platform}-${arch}"`);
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
  const template =
    versionManifest.arch_template.mihomo_alpha["windows-x86_64"];
  const tmpFile = template.replace("{}", MIHOMO_ALPHA_VERSION);
  return {
    name: "mihomo-alpha",
    targetFile: `mihomo-alpha-${SIDECAR_HOST}.exe`,
    exeFile: `${template.replace("-{}.zip", "")}.exe`,
    tmpFile,
    downloadURL: `${MIHOMO_ALPHA_URL_PREFIX}/${tmpFile}`,
  };
}

// Remember which URL a downloaded file came from, so a version bump
// in the manifest (or a changed resource URL) triggers a re-download
// instead of silently reusing the old file forever.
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

/**
 * download sidecar and rename
 */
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
      // Common Files
      await fs.rename(tempFile, sidecarPath);
      consola.info(colorize`{green "${name}"} rename finished`);
    }
    await writeStamp(name, downloadURL);
    consola.success(colorize`resolve {green ${name}} finished`);
  } finally {
    // Delete temp dir even on failure: a retry must re-download
    // instead of reusing a possibly corrupt zip. The old sidecar
    // binary is kept, so a failed update does not break the app.
    // Ignore remove errors so they cannot mask the real failure.
    await fs.remove(tempDir).catch(() => {});
  }
}

/**
 * only Windows
 * get the wintun.dll (not required)
 */
async function resolveWintun() {
  const url = "https://www.wintun.net/builds/wintun-0.14.1.zip";

  const tempDir = path.join(TEMP_DIR, "wintun");
  const tempZip = path.join(tempDir, "wintun.zip");

  const wintunPath = path.join(tempDir, "wintun/bin/amd64/wintun.dll");
  const targetPath = path.join(TAURI_APP_DIR, "resources", "wintun.dll");

  if (
    !FORCE &&
    (await fs.pathExists(targetPath)) &&
    (await isUpToDate("wintun", url))
  )
    return;

  await fs.mkdirp(tempDir);
  try {
    if (!(await fs.pathExists(tempZip))) {
      await downloadFile(url, tempZip);
    }

    // unzip
    const zip = new AdmZip(tempZip);
    zip.extractAllTo(tempDir, true);

    if (!(await fs.pathExists(wintunPath))) {
      throw new Error(`path not found "${wintunPath}"`);
    }

    await fs.mkdirp(path.dirname(targetPath));
    await fs.rename(wintunPath, targetPath);
  } catch (err) {
    // Remove the temp dir so a retry re-downloads instead of
    // extracting the same bad zip again. Ignore remove errors so
    // they cannot mask the real failure.
    await fs.remove(tempDir).catch(() => {});
    throw err;
  }
  await fs.remove(tempDir).catch(() => {});
  await writeStamp("wintun", url);

  consola.success(colorize`resolve {green wintun.dll} finished`);
}

/**
 * download the file to the resources dir
 */
async function resolveResource(binInfo: {
  file: string;
  downloadURL: string;
}) {
  const { file, downloadURL } = binInfo;

  const resDir = path.join(TAURI_APP_DIR, "resources");
  const targetPath = path.join(resDir, file);

  // "latest" URLs never change, so the stamp can never tell that
  // upstream published a newer file; always re-download those.
  if (
    !FORCE &&
    !downloadURL.includes("/latest/") &&
    (await fs.pathExists(targetPath)) &&
    (await isUpToDate(file, downloadURL))
  )
    return;

  await fs.mkdirp(resDir);
  await downloadFile(downloadURL, targetPath);
  await writeStamp(file, downloadURL);

  consola.success(colorize`resolve {green ${file}} finished`);
}

/**
 * download file and save to `path`
 */
async function downloadFile(url: string, filePath: string) {
  const options: Partial<RequestInit> = {};

  const httpProxy =
    process.env.HTTP_PROXY ||
    process.env.http_proxy ||
    process.env.HTTPS_PROXY ||
    process.env.https_proxy;

  if (httpProxy) {
    options.agent = new HttpsProxyAgent(httpProxy);
  }

  const response = await fetch(url, {
    ...options,
    method: "GET",
    headers: { "Content-Type": "application/octet-stream" },
    signal: AbortSignal.timeout(120_000),
  });
  if (!response.ok) {
    throw new Error(`download failed: ${response.status} ${url}`);
  }
  const buffer = await response.arrayBuffer();
  if (buffer.byteLength === 0) {
    throw new Error(`download failed: empty file ${url}`);
  }
  const tmpPath = `${filePath}.tmp`;
  try {
    await fs.writeFile(tmpPath, new Uint8Array(buffer));
    await fs.rename(tmpPath, filePath);
  } catch (err) {
    // Do not leave a partial .tmp behind: the resources dir is
    // bundled into the installer as-is.
    await fs.remove(tmpPath).catch(() => {});
    throw err;
  }

  consola.debug(colorize`download finished {gray "${url}"}`);
}

/**
 * main
 */
const SERVICE_URL =
  "https://github.com/greenhat616/clash-verge-service/releases/download/latest";
const resolveService = () =>
  resolveResource({
    file: "clash-verge-service.exe",
    downloadURL: `${SERVICE_URL}/clash-verge-service.exe`,
  });
const resolveInstall = () =>
  resolveResource({
    file: "install-service.exe",
    downloadURL: `${SERVICE_URL}/install-service.exe`,
  });
const resolveUninstall = () =>
  resolveResource({
    file: "uninstall-service.exe",
    downloadURL: `${SERVICE_URL}/uninstall-service.exe`,
  });
const resolveMmdb = () =>
  resolveResource({
    file: "Country.mmdb",
    downloadURL: `https://github.com/MetaCubeX/meta-rules-dat/releases/download/latest/country.mmdb`,
  });
const resolveGeosite = () =>
  resolveResource({
    file: "geosite.dat",
    downloadURL: `https://github.com/MetaCubeX/meta-rules-dat/releases/download/latest/geosite.dat`,
  });
const resolveGeoIP = () =>
  resolveResource({
    file: "geoip.dat",
    downloadURL: `https://github.com/MetaCubeX/meta-rules-dat/releases/download/latest/geoip.dat`,
  });
const resolveEnableLoopback = () =>
  resolveResource({
    file: "enableLoopback.exe",
    downloadURL: `https://github.com/Kuingsmile/uwp-tool/releases/download/latest/enableLoopback.exe`,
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
  // Record a task's final failure instead of throwing: a throwing
  // worker stops picking up queued tasks, so if every worker hits
  // a failing task the rest of the queue would never be attempted.
  try {
    for (let i = 0; i < task.retry; i++) {
      try {
        await task.func();
        break;
      } catch (err) {
        consola.warn(
          `task::${task.name} try ${i} ==`,
          (err as Error).message,
        );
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

// Remove leftover download temp files: the whole resources dir is
// bundled into the installer, so a stale .tmp would ship with it.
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
// Workers record failures and keep draining the queue, so this
// waits for every task instead of exiting on the first failure,
// which would kill downloads still in flight.
await Promise.all(jobs);
if (failures.length > 0) {
  for (const failure of failures) {
    consola.fatal(failure);
  }
  process.exit(1);
}
consola.success("all resources download finished");
