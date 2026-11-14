import { useEffect, useRef, useState } from "react";
import {
  api,
  onBackupLine,
  type BackupCheck,
  type BackupRecord,
  type BackupResult,
} from "../api";
import { AppSelect } from "../components/AppSelect";
import { Section } from "../components/Section";
import { IconArrowRight } from "../icons";

const LIVE_LOG_LINES = 12;

export function BackupSection() {
  const [backup, setBackup] = useState<BackupCheck | null>(null);
  const [remotes, setRemotes] = useState<string[] | null>(null);
  const [remoteName, setRemoteName] = useState("");
  const [remotePath, setRemotePath] = useState("cairn-backup");
  const [remoteText, setRemoteText] = useState("gdrive:cairn-backup");
  const [source, setSource] = useState("");
  const [backupLog, setBackupLog] = useState<BackupResult | null>(null);
  const [liveLines, setLiveLines] = useState<string[]>([]);
  const [history, setHistory] = useState<BackupRecord[]>([]);
  const [busy, setBusy] = useState(false);
  const unlistenBackup = useRef<(() => void) | null>(null);

  useEffect(() => {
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
    return () => unlistenBackup.current?.();
  }, []);

  const effectiveRemote =
    remotes && remotes.length > 0 ? `${remoteName}${remotePath.trim()}` : remoteText.trim();

  const runBackup = async () => {
    setBusy(true);
    try {
      setLiveLines([]);
      unlistenBackup.current?.();
      unlistenBackup.current = await onBackupLine((line) =>
        setLiveLines((prev) => [...prev.slice(-(LIVE_LOG_LINES - 1)), line]),
      );
      try {
        setBackupLog(await api.backupRun(source.trim(), effectiveRemote));
      } finally {
        setHistory(await api.backupHistory());
      }
    } finally {
      setBusy(false);
    }
  };

  return (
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
                disabled={busy}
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
          disabled={!backup?.found || !source.trim() || !effectiveRemote || busy}
          onClick={() => void runBackup()}
        >
          {busy ? "Backing up…" : "Back up now"}
        </button>
        {backupLog ? (
          <span className={`text-[12px] ${backupLog.ok ? "text-good" : "text-bad"}`}>
            {backupLog.ok ? "Backup complete" : "Backup failed — see log"}
          </span>
        ) : null}
      </div>
      {liveLines.length > 0 && busy ? (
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
            <li key={i} className="flex items-center gap-2 text-[11.5px] text-mut" title={r.tail}>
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
  );
}
