import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  api,
  onBackupLine,
  type AppCaps,
  type BackupCheck,
  type BackupRecord,
  type BackupResult,
  type VaultEntry,
  type WatchdogStatus,
} from "../api";
import { AppSelect } from "../components/AppSelect";
import { formatCountdown } from "../format";
import { IconArrowRight } from "../icons";

const LIVE_LOG_LINES = 12;
const PRO_URL = "https://cairn.supastack.dev";

/** Locked-feature card shown in free builds — the upgrade funnel. */
function ProGate({ title, points }: { title: string; points: string[] }) {
  return (
    <section className="rounded-xl border border-dashed border-accent/40 bg-accent/[0.04]">
      <div className="flex items-center justify-between gap-3 border-b border-accent/20 px-4 py-3">
        <h2 className="text-[13px] font-semibold text-fg">
          {title}{" "}
          <span className="ml-1 rounded bg-accent/15 px-1.5 py-0.5 align-middle text-[10.5px] font-semibold tracking-wide text-accent">
            PRO
          </span>
        </h2>
      </div>
      <div className="flex flex-wrap items-center justify-between gap-4 p-4">
        <ul className="space-y-1.5 text-[12.5px] leading-relaxed text-mut">
          {points.map((p) => (
            <li key={p}>· {p}</li>
          ))}
        </ul>
        <button
          className="shrink-0 rounded-md bg-accent px-4 py-2 text-[13px] font-semibold text-ink transition-opacity hover:opacity-90"
          onClick={() => void api.openUrl(PRO_URL).catch(() => {})}
        >
          Get Cairn Pro
        </button>
      </div>
    </section>
  );
}

function Section({
  title,
  hint,
  action,
  children,
}: {
  title: string;
  hint?: string;
  action?: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <section className="rounded-xl border border-edge bg-panel">
      <div className="flex items-center justify-between gap-3 border-b border-edge px-4 py-3">
        <div>
          <h2 className="text-[13px] font-semibold text-mut">{title}</h2>
          {hint ? <p className="mt-0.5 text-[12px] text-mut/80">{hint}</p> : null}
        </div>
        {action}
      </div>
      <div className="p-4">{children}</div>
    </section>
  );
}

export function VaultTab() {
  const [caps, setCaps] = useState<AppCaps | null>(null);
  const [entries, setEntries] = useState<VaultEntry[]>([]);
  const [pathInput, setPathInput] = useState("");
  const [watch, setWatch] = useState<WatchdogStatus | null>(null);
  const [watchInput, setWatchInput] = useState("");
  const [backup, setBackup] = useState<BackupCheck | null>(null);
  const [remotes, setRemotes] = useState<string[] | null>(null);
  const [remoteName, setRemoteName] = useState("");
  const [remotePath, setRemotePath] = useState("cairn-backup");
  const [remoteText, setRemoteText] = useState("gdrive:cairn-backup");
  const [source, setSource] = useState("");
  const [backupLog, setBackupLog] = useState<BackupResult | null>(null);
  const [liveLines, setLiveLines] = useState<string[]>([]);
  const [history, setHistory] = useState<BackupRecord[]>([]);
  const [autostart, setAutostart] = useState<boolean | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const unlistenBackup = useRef<(() => void) | null>(null);
  // While caps load we render as free — never flash Pro UI in a free build.
  const pro = caps?.pro === true;

  const refresh = useCallback(() => {
    api
      .vaultList()
      .then(setEntries)
      .catch(() => {});
    if (pro) {
      api
        .watchdogStatus()
        .then(setWatch)
        .catch(() => {});
    }
  }, [pro]);

  useEffect(() => {
    void api
      .appCaps()
      .then(setCaps)
      .catch(() => {});
    api
      .autostartEnabled()
      .then(setAutostart)
      .catch(() => {});
  }, []);

  useEffect(() => {
    refresh();
    if (pro) {
      api
        .backupCheck()
        .then(setBackup)
        .catch(() => setBackup({ found: false, version: null }));
      api
        .backupRemotes()
        .then((list) => {
          setRemotes(list);
          if (list.length > 0) setRemoteName((cur) => cur || list[0]!);
        })
        .catch(() => setRemotes([]));
      api
        .backupHistory()
        .then(setHistory)
        .catch(() => {});
    }
    const t = setInterval(() => {
      setNow(Date.now());
      refresh();
    }, 5000);
    return () => {
      clearInterval(t);
      unlistenBackup.current?.();
    };
  }, [refresh, pro]);

  const addPath = async () => {
    const p = pathInput.trim();
    if (!p) return;
    setEntries(await api.vaultAdd(p));
    setPathInput("");
  };

  const browse = async () => {
    const picked = await open({ directory: true, title: "Folder to protect" });
    if (typeof picked === "string") setEntries(await api.vaultAdd(picked));
  };

  const act = async (key: string, fn: () => Promise<unknown>) => {
    setBusy(key);
    try {
      await fn();
      refresh();
    } finally {
      setBusy(null);
    }
  };

  const effectiveRemote =
    remotes && remotes.length > 0 ? `${remoteName}${remotePath.trim()}` : remoteText.trim();

  const runBackup = () =>
    act("bk", async () => {
      setLiveLines([]);
      unlistenBackup.current?.();
      unlistenBackup.current = await onBackupLine((line) =>
        setLiveLines((prev) => [...prev.slice(-(LIVE_LOG_LINES - 1)), line]),
      );
      try {
        const result = await api.backupRun(source.trim(), effectiveRemote);
        setBackupLog(result);
      } finally {
        setHistory(await api.backupHistory());
      }
    });

  const watchPaths = () => {
    const paths = new Set(watch?.watchedPaths ?? []);
    const v = watchInput.trim();
    if (v) paths.add(v);
    return [...paths];
  };

  return (
    <div className="space-y-6 p-6">
      <Section
        title="ASSET VAULT — deny-delete ACL"
        hint={
          caps?.vaultLimit != null
            ? `Locked folders refuse deletion at the NTFS level — free tier protects up to ${caps.vaultLimit}.`
            : "Locked folders refuse deletion at the NTFS level — for Explorer, scripts, WSL and runaway tools alike."
        }
        action={
          <button
            className="rounded-md border border-bad/50 bg-bad/10 px-3 py-1.5 text-[12.5px] font-semibold text-bad hover:bg-bad/20 disabled:opacity-40"
            disabled={entries.length === 0 || busy === "lockall"}
            onClick={() => void act("lockall", async () => setEntries(await api.vaultLockAll()))}
            title="Lock every vault folder right now"
          >
            Lock all now
          </button>
        }
      >
        <div className="flex gap-2">
          <input
            className="min-w-0 flex-1 rounded-md border border-edge bg-raise px-3 py-2 font-mono text-[12.5px] text-fg placeholder:text-mut/60"
            placeholder="D:\path\to\assets"
            value={pathInput}
            onChange={(e) => setPathInput(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && void addPath()}
          />
          <button
            className="rounded-md border border-edge bg-raise px-3 py-2 text-[13px] hover:text-fg"
            onClick={() => void browse()}
          >
            Browse…
          </button>
          <button
            className="rounded-md bg-accent px-4 py-2 text-[13px] font-semibold text-ink disabled:opacity-40"
            disabled={
              !pathInput.trim() || (caps?.vaultLimit != null && entries.length >= caps.vaultLimit)
            }
            title={
              caps?.vaultLimit != null && entries.length >= caps.vaultLimit
                ? `Free tier protects ${caps.vaultLimit} folders — Cairn Pro removes the limit`
                : undefined
            }
            onClick={() => void addPath()}
          >
            Protect
          </button>
        </div>
        {caps?.vaultLimit != null ? (
          <p className="mt-1.5 text-[11.5px] text-mut/80">
            {entries.length}/{caps.vaultLimit} folders used{" "}
            {entries.length >= caps.vaultLimit ? (
              <>
                —{" "}
                <button
                  className="text-accent hover:underline"
                  onClick={() => void api.openUrl(PRO_URL).catch(() => {})}
                >
                  Pro removes the limit
                </button>
              </>
            ) : null}
          </p>
        ) : null}

        <ul className="mt-3 space-y-2">
          {entries.length === 0 ? (
            <li className="text-[13px] text-mut">No protected folders yet.</li>
          ) : (
            entries.map((e) => {
              const countdown = formatCountdown(e.unlockAt, now);
              return (
                <li
                  key={e.path}
                  className="flex items-center gap-3 rounded-lg border border-edge bg-raise/60 px-3 py-2"
                >
                  <span
                    className={`rounded px-1.5 py-0.5 text-[10.5px] font-semibold tabular-nums ${
                      e.locked ? "bg-good/15 text-good" : "bg-accent/15 text-accent"
                    }`}
                  >
                    {e.locked ? "LOCKED" : countdown ? `OPEN ${countdown}` : "UNLOCKED"}
                  </span>
                  <button
                    className="min-w-0 flex-1 truncate text-left font-mono text-[12px] hover:text-accent"
                    title={`${e.path} — open in Explorer`}
                    onClick={() => void api.vaultOpen(e.path).catch(() => {})}
                  >
                    {e.path}
                  </button>
                  {e.locked ? (
                    <button
                      className="rounded px-2 py-1 text-[12px] text-mut hover:bg-edge hover:text-fg disabled:opacity-40"
                      disabled={busy === e.path}
                      onClick={() => void act(e.path, () => api.vaultUnlock(e.path, 5))}
                    >
                      {pro ? "Unlock 5 min" : "Unlock"}
                    </button>
                  ) : (
                    <button
                      className="rounded px-2 py-1 text-[12px] text-mut hover:bg-edge hover:text-fg disabled:opacity-40"
                      disabled={busy === e.path}
                      onClick={() => void act(e.path, () => api.vaultLock(e.path))}
                    >
                      Lock now
                    </button>
                  )}
                  <button
                    className="rounded px-2 py-1 text-[12px] text-mut hover:bg-bad/20 hover:text-bad disabled:opacity-40"
                    disabled={busy === e.path}
                    onClick={() =>
                      void act(e.path, async () => {
                        if (e.locked) await api.vaultUnlock(e.path, 5);
                        setEntries(await api.vaultRemove(e.path));
                      })
                    }
                    title="Remove from vault (unlocks first if locked)"
                  >
                    Remove
                  </button>
                </li>
              );
            })
          )}
        </ul>
      </Section>

      {pro ? (
        <Section
          title="DELETE WATCHDOG"
          hint="Trips when a watched root loses more than 20 files inside 3 seconds — posts a system alert and re-locks every vault folder instantly. Survives restarts."
        >
          <div className="flex items-center gap-3">
            <span
              className={`h-2.5 w-2.5 rounded-full ${watch?.running ? "bg-good animate-pulse" : "bg-mut/40"}`}
            />
            <span className="text-[13px]">
              {watch?.running ? `Watching ${watch.watchedPaths.length} root(s)` : "Stopped"}
            </span>
            <span className="text-[12px] text-mut">
              {watch && watch.burstCount > 0
                ? `${watch.burstCount} burst(s) · last ${watch.lastBurstAt ? new Date(watch.lastBurstAt * 1000).toLocaleTimeString() : "—"}`
                : "no bursts"}
            </span>
            <div className="ml-auto flex gap-2">
              {watch?.running ? (
                <button
                  className="rounded-md border border-edge bg-raise px-3 py-1.5 text-[12.5px] hover:text-fg"
                  onClick={() => void act("wd", () => api.watchdogStop())}
                >
                  Stop
                </button>
              ) : (
                <button
                  className="rounded-md bg-accent px-3 py-1.5 text-[12.5px] font-semibold text-ink disabled:opacity-40"
                  disabled={watchPaths().length === 0}
                  onClick={() => void act("wd", () => api.watchdogStart(watchPaths()))}
                >
                  Start
                </button>
              )}
            </div>
          </div>
          <div className="mt-3 flex gap-2">
            <input
              className="min-w-0 flex-1 rounded-md border border-edge bg-raise px-3 py-2 font-mono text-[12.5px] placeholder:text-mut/60"
              placeholder="D:\ — root to watch"
              value={watchInput}
              onChange={(e) => setWatchInput(e.target.value)}
            />
            <button
              className="rounded-md border border-edge bg-raise px-3 py-2 text-[13px] hover:text-fg"
              onClick={() => {
                void open({ directory: true, title: "Root to watch" }).then((picked) => {
                  if (typeof picked === "string") setWatchInput(picked);
                });
              }}
            >
              Browse…
            </button>
          </div>
          {(watch?.watchedPaths ?? []).length > 0 ? (
            <ul className="mt-2 flex flex-wrap gap-1.5">
              {(watch?.watchedPaths ?? []).map((p) => (
                <li
                  key={p}
                  className="flex items-center gap-1.5 rounded-full border border-edge bg-raise/70 py-0.5 pl-3 pr-1.5"
                  title={p}
                >
                  <span className="max-w-72 truncate font-mono text-[11.5px] text-mut">{p}</span>
                  <button
                    className="rounded-full px-1.5 text-[11px] text-mut hover:bg-bad/25 hover:text-bad"
                    title="Stop watching this root"
                    onClick={() => void act("wd", () => api.watchdogUnwatch(p))}
                  >
                    ×
                  </button>
                </li>
              ))}
            </ul>
          ) : null}
        </Section>
      ) : (
        <ProGate
          title="DELETE WATCHDOG — kill switch"
          points={[
            "Trips when a watched root loses 20+ files inside 3 seconds.",
            "Posts a system alert, re-locks every vault folder instantly.",
            "Suspends the runaway script before it can finish emptying the drive.",
          ]}
        />
      )}

      {pro ? (
        <Section
          title="CLOUD BACKUP — rclone, one-way"
          hint="Copy-only sync with a dated archive of replaced files. Nothing is ever deleted on the remote."
        >
          <div className="flex items-center gap-2 text-[13px]">
            <span className={`h-2.5 w-2.5 rounded-full ${backup?.found ? "bg-good" : "bg-bad"}`} />
            {backup?.found ? (
              <span className="text-mut">{backup.version}</span>
            ) : (
              <span className="text-mut">
                rclone not found on PATH — install it and configure a remote (e.g. gdrive).
              </span>
            )}
          </div>
          <div className="mt-3 grid grid-cols-1 gap-2 md:grid-cols-2">
            {remotes && remotes.length > 0 ? (
              <>
                <label className="flex flex-col gap-1 text-[12px] text-mut">
                  Cloud remote — add more via `rclone config`
                  <AppSelect
                    value={remoteName}
                    options={remotes.map((r) => ({ value: r, label: r }))}
                    onChange={setRemoteName}
                    disabled={busy === "bk"}
                    ariaLabel="Cloud remote"
                    minWidth={0}
                    fullWidth
                  />
                </label>
                <label className="flex flex-col gap-1 text-[12px] text-mut">
                  Folder on the remote
                  <input
                    className="rounded-md border border-edge bg-raise px-3 py-2 font-mono text-[12.5px] text-fg"
                    value={remotePath}
                    onChange={(e) => setRemotePath(e.target.value)}
                  />
                </label>
              </>
            ) : (
              <label className="flex flex-col gap-1 text-[12px] text-mut">
                Remote target — run `rclone config` to add Google Drive, OneDrive, S3…
                <input
                  className="rounded-md border border-edge bg-raise px-3 py-2 font-mono text-[12.5px] text-fg"
                  value={remoteText}
                  onChange={(e) => setRemoteText(e.target.value)}
                />
              </label>
            )}
            <label className="flex flex-col gap-1 text-[12px] text-mut">
              Local source folder
              <input
                className="rounded-md border border-edge bg-raise px-3 py-2 font-mono text-[12.5px] text-fg placeholder:text-mut/60"
                placeholder="D:\path\to\assets"
                value={source}
                onChange={(e) => setSource(e.target.value)}
              />
            </label>
          </div>
          <div className="mt-3 flex items-center gap-3">
            <button
              className="rounded-md bg-accent px-4 py-2 text-[13px] font-semibold text-ink disabled:opacity-40"
              disabled={!backup?.found || !source.trim() || !effectiveRemote || busy === "bk"}
              onClick={() => void runBackup()}
            >
              {busy === "bk" ? "Backing up…" : "Back up now"}
            </button>
            {backupLog ? (
              <span className={`text-[12px] ${backupLog.ok ? "text-good" : "text-bad"}`}>
                {backupLog.ok ? "Backup complete" : "Backup failed — see log"}
              </span>
            ) : null}
          </div>
          {liveLines.length > 0 && busy === "bk" ? (
            <pre
              className="mt-2 max-h-36 overflow-y-auto rounded-md border border-edge bg-ink p-3 font-mono text-[11px] leading-relaxed text-mut"
              aria-live="polite"
            >
              {liveLines.join("\n")}
            </pre>
          ) : null}
          {backupLog && !backupLog.ok ? (
            <pre className="mt-2 max-h-40 overflow-y-auto rounded-md border border-edge bg-ink p-3 font-mono text-[11px] text-mut">
              {backupLog.log}
            </pre>
          ) : null}
          {history.length > 0 ? (
            <ul className="mt-3 space-y-1 border-t border-edge/60 pt-3">
              {history.slice(0, 5).map((r, i) => (
                <li
                  key={i}
                  className="flex items-center gap-2 text-[11.5px] text-mut"
                  title={r.tail}
                >
                  <span className={`font-semibold ${r.ok ? "text-good" : "text-bad"}`}>
                    {r.ok ? "ok" : "failed"}
                  </span>
                  <span>{new Date(r.at * 1000).toLocaleString()}</span>
                  <span className="flex min-w-0 items-center gap-1 truncate font-mono">
                    <span className="truncate">{r.source}</span>
                    <IconArrowRight size={11} className="shrink-0 text-mut/60" />
                    <span className="truncate">{r.remote}</span>
                  </span>
                </li>
              ))}
            </ul>
          ) : null}
        </Section>
      ) : (
        <ProGate
          title="CLOUD BACKUP — BYOC one-way"
          points={[
            "Copy-only sync to your own Google Drive / OneDrive / S3 / R2 / USB drive.",
            "Never mirrors deletions to the cloud — replaced files archive under a dated folder.",
            "Bring Your Own Cloud: your storage, your account, zero servers on our side.",
          ]}
        />
      )}

      <Section title="SYSTEM" hint="Watchdog and vault re-locks only run while Cairn is running.">
        <label className="flex cursor-pointer items-center gap-3 text-[13px]">
          <input
            type="checkbox"
            className="accent-accent h-4 w-4"
            checked={autostart ?? false}
            disabled={autostart === null || busy === "as"}
            onChange={(e) =>
              void act("as", async () => setAutostart(await api.autostartSet(e.target.checked)))
            }
          />
          Launch Cairn when I sign in to Windows
        </label>
      </Section>
    </div>
  );
}
