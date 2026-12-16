import { getOctokit } from "@actions/github";
import fs from "fs-extra";
import path from "node:path";
import { MANIFEST_DIR } from "./utils/env";
import { consola } from "./utils/logger";

const GITHUB_TOKEN = process.env.GITHUB_TOKEN || "";

const MANIFEST_VERSION_PATH = path.join(MANIFEST_DIR, "version.json");

export enum SupportedArch {
  WindowsX86_64 = "windows-x86_64",
}

export enum SupportedCore {
  Mihomo = "mihomo",
  MihomoAlpha = "mihomo_alpha",
}

export type ArchMapping = { [key in SupportedArch]: string };

export interface ManifestVersion {
  manifest_version: number;
  latest: { [K in SupportedCore]: string };
  arch_template: { [K in SupportedCore]: ArchMapping };
  updated_at: string; // ISO 8601
}

const MANIFEST_VERSION = 1;

// resolvers block
type LatestVersionResolver = () => Promise<{
  name: string;
  version: string;
  archMapping: ArchMapping;
}>;

const resolveMihomo: LatestVersionResolver = async () => {
  const octokit = getOctokit(GITHUB_TOKEN);
  const latestRelease = await octokit.rest.repos.getLatestRelease({
    owner: "MetaCubeX",
    repo: "mihomo",
  });
  const tag = latestRelease.data.tag_name;
  if (!/^v\d+\.\d+\.\d+$/.test(tag)) {
    throw new Error(`unexpected mihomo version: ${tag}`);
  }
  consola.debug(`mihomo latest release: ${tag}`);

  const archMapping: ArchMapping = {
    [SupportedArch.WindowsX86_64]: "mihomo-windows-amd64-compatible-{}.zip",
  } satisfies ArchMapping;
  return {
    name: "mihomo",
    version: tag,
    archMapping,
  };
};

const resolveMihomoAlpha: LatestVersionResolver = async () => {
  const resp = await fetch(
    "https://github.com/MetaCubeX/mihomo/releases/download/Prerelease-Alpha/version.txt",
    { signal: AbortSignal.timeout(120_000) },
  );
  if (!resp.ok) {
    throw new Error(`fetch alpha version failed: ${resp.status}`);
  }
  const alphaReleaseHash = (await resp.text()).trim();
  if (!/^alpha-[0-9a-fA-F]+$/.test(alphaReleaseHash)) {
    throw new Error(`unexpected mihomo alpha version: ${alphaReleaseHash}`);
  }
  consola.debug(`mihomo alpha release: ${alphaReleaseHash}`);

  const archMapping: ArchMapping = {
    [SupportedArch.WindowsX86_64]: "mihomo-windows-amd64-compatible-{}.zip",
  } satisfies ArchMapping;
  return {
    name: "mihomo_alpha",
    version: alphaReleaseHash,
    archMapping,
  };
};

async function main() {
  if (!GITHUB_TOKEN) {
    consola.fatal("GITHUB_TOKEN is not set");
    process.exit(1);
  }

  const resolvers = [resolveMihomo, resolveMihomoAlpha];
  consola.start("Resolving latest versions");
  const results = await Promise.all(resolvers.map((r) => r()));
  consola.success("Resolved latest versions");

  consola.start("Generating manifest");
  const manifest: ManifestVersion = {
    manifest_version: MANIFEST_VERSION,
    latest: {},
    arch_template: {},
  } as ManifestVersion;
  for (const result of results) {
    manifest.latest[result.name as SupportedCore] = result.version;
    manifest.arch_template[result.name as SupportedCore] = result.archMapping;
  }

  await fs.ensureDir(MANIFEST_DIR);
  // If no changes, skip writing manifest. A missing or corrupt
  // manifest counts as empty and gets rewritten below.
  let previousManifest: Record<string, unknown> = {};
  try {
    previousManifest = (await fs.readJSON(MANIFEST_VERSION_PATH)) || {};
  } catch {
    previousManifest = {};
  }
  delete previousManifest.updated_at;
  if (JSON.stringify(previousManifest) === JSON.stringify(manifest)) {
    consola.success("No changes, skip writing manifest");
    return;
  }
  manifest.updated_at = new Date().toISOString();
  consola.success("Generated manifest");

  // Write via a temp file so a crash cannot leave a half-written
  // manifest behind.
  const tmpPath = `${MANIFEST_VERSION_PATH}.tmp`;
  await fs.writeJSON(tmpPath, manifest, { spaces: 2 });
  await fs.rename(tmpPath, MANIFEST_VERSION_PATH);
  consola.success("Manifest written");
}

main().catch((err) => {
  consola.fatal(err.message);
  process.exit(1);
});
