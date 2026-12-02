#!/usr/bin/env node
// Stages publishable npm packages from built `semguard` binaries and plugin packages.
//
// All five platform binaries are bundled inside the single `semguard` npm package under
// `vendor/<os>-<cpu>/semguard[.exe]`.
//
// Usage:
//   node npm/scripts/stage.mjs --target aarch64-apple-darwin --binary target/release/semguard --out dist/npm
//   node npm/scripts/stage.mjs --main --out dist/npm
//   node npm/scripts/stage.mjs --version 0.1.1 --main --out dist/npm

import { chmodSync, copyFileSync, cpSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const REPO_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "../..");

export const TARGETS = {
  "aarch64-apple-darwin": {
    platform: "darwin-arm64",
    os: "darwin",
    bin: "semguard",
  },
  "x86_64-apple-darwin": {
    platform: "darwin-x64",
    os: "darwin",
    bin: "semguard",
  },
  "x86_64-unknown-linux-musl": {
    platform: "linux-x64",
    os: "linux",
    bin: "semguard",
  },
  "aarch64-unknown-linux-musl": {
    platform: "linux-arm64",
    os: "linux",
    bin: "semguard",
  },
  "x86_64-pc-windows-msvc": {
    platform: "win32-x64",
    os: "win32",
    bin: "semguard.exe",
  },
};

const PLUGINS = ["opencode-semguard", "pi-semguard"];

function workspaceVersion() {
  const cargoToml = readFileSync(join(REPO_ROOT, "Cargo.toml"), "utf8");
  const match = cargoToml.match(/\[workspace\.package\][\s\S]*?^version\s*=\s*"([^"]+)"/m);
  if (!match) {
    throw new Error("Could not find [workspace.package] version in Cargo.toml");
  }
  return match[1];
}

function parseArgs(argv) {
  const opts = { main: false, target: null, binary: null, out: null, version: null };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === "--main") opts.main = true;
    else if (arg === "--target") opts.target = argv[++i];
    else if (arg === "--binary") opts.binary = argv[++i];
    else if (arg === "--out") opts.out = argv[++i];
    else if (arg === "--version") opts.version = argv[++i];
    else throw new Error(`Unknown argument: ${arg}`);
  }
  if (!opts.out) throw new Error("--out DIR is required");
  if (!opts.main && (!opts.target || !opts.binary)) {
    throw new Error("Pass either --main or both --target and --binary");
  }
  opts.version = opts.version || workspaceVersion();
  return opts;
}

function stagePlatform({ target, binary, out }) {
  const spec = TARGETS[target];
  if (!spec) {
    throw new Error(
      `Unknown target '${target}'. Expected one of: ${Object.keys(TARGETS).join(", ")}`
    );
  }

  const vendorDir = join(out, "semguard", "vendor", spec.platform);
  mkdirSync(vendorDir, { recursive: true });

  const destBin = join(vendorDir, spec.bin);
  copyFileSync(binary, destBin);
  if (spec.os !== "win32") {
    chmodSync(destBin, 0o755);
  }
  console.log(`staged ${target} -> ${destBin}`);
}

function stagePlugin(name, { out, version }) {
  const srcDir = join(REPO_ROOT, "packages", name);
  const pkgDir = join(out, name);
  mkdirSync(pkgDir, { recursive: true });

  const pkgJson = JSON.parse(readFileSync(join(srcDir, "package.json"), "utf8"));
  delete pkgJson.private;
  pkgJson.version = version;
  pkgJson.publishConfig = { access: "public" };

  writeFileSync(join(pkgDir, "package.json"), JSON.stringify(pkgJson, null, 2) + "\n");
  cpSync(join(srcDir, "src"), join(pkgDir, "src"), { recursive: true });
  copyFileSync(join(srcDir, "README.md"), join(pkgDir, "README.md"));
  copyFileSync(join(REPO_ROOT, "LICENSE"), join(pkgDir, "LICENSE"));
  console.log(`staged ${name}@${version} -> ${pkgDir}`);
}

function stageMain({ out, version }) {
  const srcDir = join(REPO_ROOT, "npm/semguard");
  const pkgDir = join(out, "semguard");
  const binDir = join(pkgDir, "bin");
  mkdirSync(binDir, { recursive: true });

  for (const [target, spec] of Object.entries(TARGETS)) {
    const binPath = join(pkgDir, "vendor", spec.platform, spec.bin);
    if (!existsSync(binPath)) {
      throw new Error(`Missing staged binary for ${target} at ${binPath}`);
    }
    if (spec.os !== "win32") {
      chmodSync(binPath, 0o755);
    }
  }

  const pkgJson = JSON.parse(readFileSync(join(srcDir, "package.json"), "utf8"));
  pkgJson.version = version;
  delete pkgJson.optionalDependencies;
  pkgJson.publishConfig = { access: "public" };

  writeFileSync(join(pkgDir, "package.json"), JSON.stringify(pkgJson, null, 2) + "\n");
  const destBin = join(binDir, "semguard");
  copyFileSync(join(srcDir, "bin/semguard"), destBin);
  chmodSync(destBin, 0o755);
  copyFileSync(join(srcDir, "README.md"), join(pkgDir, "README.md"));
  copyFileSync(join(REPO_ROOT, "LICENSE"), join(pkgDir, "LICENSE"));
  console.log(`staged semguard@${version} -> ${pkgDir}`);

  for (const plugin of PLUGINS) {
    stagePlugin(plugin, { out, version });
  }
}

const opts = parseArgs(process.argv.slice(2));
if (opts.main) {
  stageMain(opts);
} else {
  stagePlatform(opts);
}
