import path from "node:path";
import { fileURLToPath } from "node:url";

// Repo root derived from this file (scripts/utils/), not the
// caller's working directory, so running a script from another
// directory cannot download resources into the wrong tree.
export const cwd = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../..",
);
export const TAURI_APP_DIR = path.join(cwd, "backend/tauri");
export const MANIFEST_DIR = path.join(cwd, "manifest");
