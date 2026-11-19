// Exports the free/open-source edition of Cairn into `.oss-export/` and
// pushes it to the public repo. The open-core rule: NO Pro feature code may
// reach the public repo — `src-tauri/src/pro/` and `src/vault-pro/` are
// stripped entirely and `src/pro-sections.ts` is replaced by a null stub.
// Run from apps/cairn: `node scripts/export-oss.mjs [--push]`
import { copyFileSync, cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, relative, sep } from "node:path";
import { execSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const ROOT = join(fileURLToPath(import.meta.url), "..", "..");
const PREPARE_ONLY = process.argv.includes("--prepare-only");
const OUT = PREPARE_ONLY && process.env.CAIRN_OSS_EXPORT_DIR
  ? process.env.CAIRN_OSS_EXPORT_DIR
  : join(tmpdir(), "cairn-oss-export");
const PUSH = process.argv.includes("--push");
const ORIGIN = "https://github.com/Learnmore-smart/cairn.git";

// Paths that never reach the public repo.
const EXCLUDED_DIRS = new Set([
  "node_modules",
  "dist",
  "dist-msix",
  ".git",
  ".oss-export",
  "target", // src-tauri/target
  "pro", // src-tauri/src/pro AND any other 'pro' dir (vault-pro handled by name below)
  "vault-pro",
  "win-free", // locally staged Windows release binaries (release/win-*)
  "win-pro",
  "mac", // locally staged macOS release binaries (release/mac)
  "__pycache__",
]);
const EXCLUDED_FILES = new Set([
  "export-oss.mjs",
  "pro-sections.ts",
  // Workspace-stub lockfile — its ../../node_modules paths are meaningless
  // outside the monorepo; Codemagic resolves deps fresh.
  "package-lock.json",
]);

const filter = (src) => {
  const rel = relative(ROOT, src);
  if (!rel) return true;
  const parts = rel.split(sep);
  const name = parts.at(-1);
  if (EXCLUDED_FILES.has(name)) return false;
  return !parts.some((p) => EXCLUDED_DIRS.has(p));
};

if (PREPARE_ONLY && existsSync(OUT)) {
  throw new Error("Use a new output directory when preparing an export.");
}
if (!PREPARE_ONLY) rmSync(OUT, { recursive: true, force: true });
mkdirSync(OUT, { recursive: true });
cpSync(ROOT, OUT, { recursive: true, filter });

// apps/cairn/tsconfig.json extends ../../tsconfig.base.json — the standalone
// repo needs that base at ITS root, AND the extends path rewritten for the
// new depth (apps/cairn/ → repo root). Copy the real base file so strictness
// never drifts between the editions.
copyFileSync(join(ROOT, "..", "..", "tsconfig.base.json"), join(OUT, "tsconfig.base.json"));
{
  const tsc = join(OUT, "tsconfig.json");
  writeFileSync(
    tsc,
    readFileSync(tsc, "utf8").replace("../../tsconfig.base.json", "./tsconfig.base.json"),
  );
}

// Standalone-repo pnpm settings — pnpm 11 ignores `pnpm.*` in package.json
// and reads build-script allowlists from pnpm-workspace.yaml only. Writing
// it here (not in apps/cairn) keeps the monorepo member from becoming its
// own workspace root. Mirrors the root workspace's allowBuilds.
writeFileSync(
  join(OUT, "pnpm-workspace.yaml"),
  `packages:
  - "."

allowBuilds:
  "@tailwindcss/oxide": true
  esbuild: true
`,
);

// The free build renders upgrade gates where Pro sections would mount.
writeFileSync(
  join(OUT, "src", "pro-sections.ts"),
  `import type { ComponentType } from "react";

// Pro-edition UI sections are not part of the open-source edition — free
// builds render upgrade gates in their place.
export const WatchdogSection: ComponentType | null = null;
export const BackupSection: ComponentType | null = null;
export const LicenseSection: ComponentType | null = null;
`,
);

// README already describes the free edition accurately — no patching needed.

// Never let a `.env` or leftover binary slip out.
for (const bad of [".env", "Cairn_0.1.0_x64-setup.exe"]) {
  if (existsSync(join(OUT, bad))) rmSync(join(OUT, bad), { force: true });
}

// Leak check: fail loudly if any Pro source survived the filter.
const leaks = [
  join(OUT, "src-tauri", "src", "pro"),
  join(OUT, "src", "vault-pro"),
].filter((p) => existsSync(p));

// No installer/updater binaries may ride the export (a Pro build artifact
// would hand the paid binary away). Scan the whole tree, not just release/.
import { readdirSync, statSync } from "node:fs";
const BINARY_RE = /\.(exe|msi|msix|dmg|pkg|appimage|deb|rpm|sig)$/i;
const walk = (dir, acc = []) => {
  for (const e of readdirSync(dir)) {
    const p = join(dir, e);
    if (statSync(p).isDirectory()) walk(p, acc);
    else if (BINARY_RE.test(e)) acc.push(p);
  }
  return acc;
};
leaks.push(...walk(OUT));

if (leaks.length) {
  console.error("EXPORT ABORTED — Pro paths/binaries leaked:", leaks);
  process.exit(1);
}

if (PREPARE_ONLY) {
  console.log(`Free source prepared at ${OUT}`);
  process.exit(0);
}

const git = (args) => execSync(`git ${args}`, { cwd: OUT, stdio: "inherit" });
if (!existsSync(join(OUT, ".git"))) {
  git("init -b main");
  git(`remote add origin ${ORIGIN}`);
}
git("add -A");
const msg = `Cairn free edition — export ${new Date().toISOString().slice(0, 10)}`;
try {
  git(`commit -m "${msg}"`);
} catch {
  console.log("nothing new to commit");
}
if (PUSH) {
  // First export rewrites history — earlier public commits contained Pro
  // code and must not be recoverable from the repo's history.
  git("push --force origin main");
  console.log("pushed →", ORIGIN);
} else {
  console.log(`export staged at ${OUT} — rerun with --push to publish`);
}
