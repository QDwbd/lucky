import path from "node:path";
import { fileURLToPath } from "node:url";

export const cwd = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../..",
);
export const TAURI_APP_DIR = path.join(cwd, "backend/tauri");
export const MANIFEST_DIR = path.join(cwd, "manifest");
