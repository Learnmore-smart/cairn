// Renders brand/cairn-icon.svg to a 1024px PNG master, then shells out to
// `tauri icon` to produce the full platform icon set in src-tauri/icons/.
// Usage: pnpm icons
import { Resvg } from "@resvg/resvg-js";
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const svgPath = join(root, "brand", "cairn-icon.svg");
const masterPath = join(root, "brand", "cairn-icon-1024.png");
const iconsDir = join(root, "src-tauri", "icons");
const faviconPath = join(root, "public", "favicon.png");

const resvg = new Resvg(readFileSync(svgPath), {
  fitTo: { mode: "width", value: 1024 },
  background: "rgba(0,0,0,0)",
});
writeFileSync(masterPath, resvg.render().asPng());
console.log(`rendered ${masterPath}`);

mkdirSync(iconsDir, { recursive: true });
execFileSync("pnpm", ["tauri", "icon", masterPath, "-o", iconsDir], {
  cwd: root,
  stdio: "inherit",
  shell: true,
});

// Favicon = the generated 32px tile — keeps index.html in sync with the mark.
copyFileSync(join(iconsDir, "32x32.png"), faviconPath);
console.log(`synced ${faviconPath}`);
