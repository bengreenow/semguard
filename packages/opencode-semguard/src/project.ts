import { realpathSync, statSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";

function realPath(path: string): string | undefined {
  try {
    return realpathSync(path);
  } catch {
    return undefined;
  }
}

function stat(path: string) {
  try {
    return statSync(path, { throwIfNoEntry: false });
  } catch {
    return undefined;
  }
}

/** Like Rust's configured_root: project markers, not global state or a baseline. */
export function configuredRoot(cwd: string): string | undefined {
  const home = realPath(process.env.SEMGUARD_HOME ?? join(homedir(), ".semguard"));
  for (let dir = resolve(cwd); ; dir = dirname(dir)) {
    if (stat(join(dir, "semguard.toml"))?.isFile()) return dir;
    const marker = join(dir, ".semguard");
    if (stat(join(marker, "rules"))?.isDirectory() && realPath(marker) !== home) return dir;
    if (stat(join(dir, ".git")) !== undefined || dirname(dir) === dir) return undefined;
  }
}
