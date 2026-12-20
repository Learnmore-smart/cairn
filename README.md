# Cairn

**Your files, marked and guarded.** A lightweight Windows & macOS desktop utility
(Tauri 2 + Rust + React + Tailwind) that watches memory and disk, finds the
dev caches quietly eating your drive, locks the folders you can't afford to
lose at the NTFS level, and backs up one-way to your own cloud.

![version](https://img.shields.io/badge/version-0.3.0-EE9A35)
![platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS-3FA7B8)
![license](https://img.shields.io/badge/license-MITNA--1.0-E11D48)

**v0.3.0** · [Download the Windows installer](https://github.com/Learnmore-smart/cairn/releases/latest/download/Cairn-Setup-Windows-x64.exe)
· [Download for macOS](https://github.com/Learnmore-smart/cairn/releases/latest/download/Cairn-macOS-universal.dmg)
· [cairn.supastack.dev](https://cairn.supastack.dev)

## What it does

All protection, watchdog, and backup features are free and open source under the MIT license:

- **Memory & process radar** — live RAM/swap meters with a 4-minute history
  chart, per-drive free space, processes grouped by name with summed memory,
  CPU% deltas, a per-process **Localhost + Node.js** tracker, and one-click
  group/process end that refuses system-critical processes.
- **Disk & dev-bloat finder** — single-pass parallel scan (capped worker
  pool, so the UI stays smooth) rendered as a squarified treemap with
  click-to-drill and a real breadcrumb trail; `node_modules`, `target/`
  (with `Cargo.toml`), `.venv`, `.next`, WSL `*.vhdx` and friends are
  tagged as *rebuildable* — never your real assets. The last scan per
  drive is remembered across restarts.
- **Deny-delete vault (unlimited folders)** — NTFS ACL locks that persist
  outside the app: Explorer, scripts and WSL all get `Access denied`.
  Supports **5-minute timed unlocks** that automatically re-lock when the
  timer expires, plus a one-click **Lock all now** panic button.
- **Delete-burst watchdog kill switch** — monitors work roots and trips if
  20+ files disappear within 3 seconds, firing a system notification and
  immediately re-locking every vault folder.
- **BYOC one-way cloud backup** — wraps `rclone copy` (with replaced files
  archived under `_archive/<date>/`) so local deletions never propagate to
  your remote, plus Google Drive **backup checkpoints** and **automatic
  scheduled checkpoints** with configurable retention limits.
- **Light & dark themes**, English & Chinese UI, tray icon with live RAM
  tooltip, close-to-tray, launch-at-login, and built-in auto-updates.

## Download

- Windows x64 & macOS universal installers: [releases/latest](https://github.com/Learnmore-smart/cairn/releases/latest)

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
pnpm icons         # regenerate src-tauri/icons from the brand SVGs
```

> pnpm users: if `@tailwindcss/oxide`'s postinstall is blocked, approve it
> with `pnpm approve-builds` — its native binaries ride in optional
> dependencies.

Cloud backup features need `rclone` on `PATH`; run `rclone config` once to
connect your cloud remote — Cairn picks it up automatically.

## License

This project is licensed under the [MIT + NO ANTHROPIC License (MITNA-1.0)](LICENSE) — MIT-style permissive terms for everyone except Anthropic, PBC, its owned/controlled entities, and Claude pipelines. See [LICENSE](LICENSE) for the full text.


MIT — see [LICENSE](LICENSE).
