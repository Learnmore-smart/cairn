// Exports the free/open-source edition of Cairn into `.oss-export/` and
// pushes it to the public repo. The open-core rule: NO Pro feature code may
// reach the public repo — `src-tauri/src/pro/` and `src/vault-pro/` are
// stripped entirely and `src/pro-sections.ts` is replaced by a null stub.
// Run from apps/cairn: `node scripts/export-oss.mjs [--push]`
import { cpSync, existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, relative, sep } from "node:path";
import { execSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const ROOT = join(fileURLToPath(import.meta.url), "..", "..");
const OUT = join(tmpdir(), "cairn-oss-export");
const PUSH = process.argv.includes("--push");
const ORIGIN = "https://github.com/Learnmore-smart/cairn.git";

// Paths that never reach the public repo.
const EXCLUDED_DIRS = new Set([
  "node_modules",
  "dist",
  ".git",
  ".oss-export",
  "target", // src-tauri/target
  "pro", // src-tauri/src/pro AND any other 'pro' dir (vault-pro handled by name below)
  "vault-pro",
  "__pycache__",
]);
const EXCLUDED_FILES = new Set(["export-oss.mjs", "pro-sections.ts"]);

const filter = (src) => {
  const rel = relative(ROOT, src);
  if (!rel) return true;
  const parts = rel.split(sep);
  const name = parts.at(-1);
  if (EXCLUDED_FILES.has(name)) return false;
  return !parts.some((p) => EXCLUDED_DIRS.has(p));
};

rmSync(OUT, { recursive: true, force: true });
mkdirSync(OUT, { recursive: true });
cpSync(ROOT, OUT, { recursive: true, filter });

// The free build renders upgrade gates where Pro sections would mount.
writeFileSync(
  join(OUT, "src", "pro-sections.ts"),
  `import type { ComponentType } from "react";

// Pro-edition UI sections are not part of the open-source edition — free
// builds render upgrade gates in their place.
export const WatchdogSection: ComponentType | null = null;
export const BackupSection: ComponentType | null = null;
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
if (leaks.length) {
  console.error("EXPORT ABORTED — Pro paths leaked:", leaks);
  process.exit(1);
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
  git("push --force-with-lease origin main");
  console.log("pushed →", ORIGIN);
} else {
  console.log(`export staged at ${OUT} — rerun with --push to publish`);
}
