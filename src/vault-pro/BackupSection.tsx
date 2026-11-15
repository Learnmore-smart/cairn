import { useEffect, useRef, useState } from "react";
import { api, onBackupLine, type BackupCheck, type BackupRecord, type BackupResult } from "../api";
import { AppSelect } from "../components/AppSelect";
import { Section } from "../components/Section";
import { t } from "../i18n";
import { IconArrowRight } from "../icons";

const LIVE_LOG_LINES = 12;

export function BackupSection() {
  const [backup, setBackup] = useState<BackupCheck | null>(null);
  const [remotes, setRemotes] = useState<string[] | null>(null);
  const [remoteName, setRemoteName] = useState(
    () => localStorage.getItem("cairn-backup-remote") ?? "",
  );
  const [remotePath, setRemotePath] = useState(
    () => localStorage.getItem("cairn-backup-path") ?? "cairn-backup",
  );
  const [remoteText, setRemoteText] = useState(
    () => localStorage.getItem("cairn-backup-target") ?? "gdrive:cairn-backup",
  );
  const [source, setSource] = useState(() => localStorage.getItem("cairn-backup-source") ?? "");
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
    api
      .vaultList()
      .then((entries) => {
        setSource((cur) => cur || entries[0]?.path || "");
      })
      .catch(() => {});
    return () => unlistenBackup.current?.();
  }, []);

  useEffect(() => {
    localStorage.setItem("cairn-backup-remote", remoteName);
  }, [remoteName]);
  useEffect(() => {
    localStorage.setItem("cairn-backup-path", remotePath);
  }, [remotePath]);
  useEffect(() => {
    localStorage.setItem("cairn-backup-target", remoteText);
  }, [remoteText]);
  useEffect(() => {
    localStorage.setItem("cairn-backup-source", source);
  }, [source]);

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
    <Section title={t("backup.title")} hint={t("backup.hint")}>
      <div className="flex items-center gap-2 text-[13px]">
        <span
          className={`h-2.5 w-2.5 rounded-full ${
            backup === null ? "bg-mut/50" : backup.found ? "bg-good" : "bg-bad"
          }`}
        />
        {backup === null ? (
          <span className="text-mut">{t("backup.checking")}</span>
        ) : backup.found ? (
          <span className="text-mut">{backup.version}</span>
        ) : (
          <span className="text-mut">{t("backup.rcloneMissing")}</span>
        )}
      </div>
      <div className="mt-3 grid grid-cols-1 gap-2 md:grid-cols-2">
        {remotes === null ? (
          <div className="text-[12px] text-mut">{t("backup.checking")}</div>
        ) : remotes.length > 0 ? (
          <>
            <label className="flex flex-col gap-1 text-[12px] text-mut">
              {t("backup.cloudRemote")}
              <AppSelect
                value={remoteName}
                options={remotes.map((r) => ({ value: r, label: r }))}
                onChange={setRemoteName}
                disabled={busy}
                ariaLabel={t("backup.cloudRemoteAria")}
                minWidth={0}
                fullWidth
              />
            </label>
            <label className="flex flex-col gap-1 text-[12px] text-mut">
              {t("backup.remoteFolder")}
              <input
                className="rounded-md border border-edge bg-raise px-3 py-2 font-mono text-[12.5px] text-fg"
                value={remotePath}
                onChange={(e) => setRemotePath(e.target.value)}
              />
            </label>
          </>
        ) : (
          <label className="flex flex-col gap-1 text-[12px] text-mut">
            {t("backup.remoteTarget")}
            <input
              className="rounded-md border border-edge bg-raise px-3 py-2 font-mono text-[12.5px] text-fg"
              value={remoteText}
              onChange={(e) => setRemoteText(e.target.value)}
            />
          </label>
        )}
        <label className="flex flex-col gap-1 text-[12px] text-mut">
          {t("backup.sourceFolder")}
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
          {busy ? t("backup.backingUp") : t("backup.backupNow")}
        </button>
        {backupLog ? (
          <span className={`text-[12px] ${backupLog.ok ? "text-good" : "text-bad"}`}>
            {backupLog.ok ? t("backup.complete") : t("backup.failed")}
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
                {r.ok ? t("backup.statusOk") : t("backup.statusFailed")}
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
