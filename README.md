# Cairn

**Your files, marked and guarded.** A lightweight Windows desktop utility
(Tauri 2 + Rust + React + Tailwind) that watches memory and disk, finds the
dev caches quietly eating your drive, and locks the folders you can't
afford to lose at the NTFS level.

## What it does

- **Memory & process radar** — live RAM/swap meters with a 4-minute history
  chart, per-drive free space, processes grouped by name with summed memory,
  CPU% deltas, and one-click group kill that refuses system-critical
  processes.
- **Disk & dev-bloat finder** — single-pass parallel scan (capped worker
  pool, so the UI stays smooth) rendered as a squarified treemap with
  click-to-drill; `node_modules`, `target/` (with `Cargo.toml`), `.venv`,
  `.next`, WSL `*.vhdx` and friends are tagged as *rebuildable* — never
  your real assets. The last scan per drive is remembered across restarts.
- **Deny-delete vault** — NTFS ACL locks that persist outside the app:
  Explorer, scripts and WSL all get `Access denied`. Timed 5-minute unlock
  that re-locks itself, plus a panic "lock all now" button.
- **Delete-burst watchdog** — more than 20 file removals in 3 seconds trips
  a system alert and re-locks every protected folder. Re-arms itself after
  restart.
- **One-way cloud backup (BYOC)** — drives your own `rclone` remotes
  (Google Drive, OneDrive, S3, R2, an external disk — whatever
  `rclone config` knows) with `copy`, never `sync`: nothing is ever
  deleted on the remote, and replaced files are tucked into a dated
  archive folder. Pick the remote from a dropdown inside the app.
- **Light & dark themes**, tray icon with live RAM tooltip, close-to-tray,
  launch-at-login.

## Free vs Pro

Cairn is open-core. This repository builds the **free** edition.

| | Free (open source) | Pro — one-time unlock |
| --- | --- | --- |
| Memory & process radar | yes | yes |
| Disk scan + dev-cache tags | yes | yes |
| Deny-delete vault folders | up to 2 | unlimited |
| Timed unlock (auto re-lock) | — | yes |
| Delete-burst kill switch | — | yes |
| BYOC one-way cloud backup | — | yes |
| Orphan-asset radar | — | yes |

Feature gating lands in a future build — today's source compiles every
feature. Pro keys sold at [cairn.supastack.dev](https://cairn.supastack.dev)
will unlock the Pro surfaces in-app.

## Download

Prebuilt Windows installer lives under
[**Releases**](https://github.com/Learnmore-smart/cairn/releases).

## Build from source

Requires: [Rust](https://rustup.rs), Node 22+, pnpm (or npm), and the
[Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/)
(WebView2 ships with Windows 11).

```sh
pnpm install
pnpm dev:ui        # vite dev server only
pnpm tauri dev     # full desktop app — window + tray
pnpm build         # production build + installers (src-tauri/target/release/bundle)
pnpm test          # vitest + cargo test
pnpm icons         # regenerate src-tauri/icons from brand/cairn-icon.svg
```

> pnpm users: if `@tailwindcss/oxide`'s postinstall is blocked, approve it
> with `pnpm approve-builds` — its native binaries ride in optional
> dependencies.

Backup features need `rclone` on PATH; run `rclone config` once to connect
your cloud remote — the app picks it up automatically.

## License

MIT — see [LICENSE](LICENSE).
