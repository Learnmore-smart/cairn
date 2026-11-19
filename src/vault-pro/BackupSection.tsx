import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useRef, useState } from "react";
import {
  api,
  onBackupLine,
  onBackupUpdated,
  type BackupCheck,
  type BackupCheckpoint,
  type BackupCheckpointAction,
  type BackupFileChanges,
  type BackupRecord,
  type BackupResult,
  type CheckpointSchedule,
} from "../api";
import { AppSelect } from "../components/AppSelect";
import { Section } from "../components/Section";
import { t, type I18nKey } from "../i18n";
import { IconArrowRight } from "../icons";
import { BackupCheckpointPanel } from "./BackupCheckpointPanel";
import { BackupSchedulePanel } from "./BackupSchedulePanel";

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
  const [busy, setBusy] = useState<I18nKey | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [checkpointView, setCheckpointView] = useState<{
    remote: string;
    checkpoint: BackupCheckpoint | null;
  } | null>(null);
  const [scheduleView, setScheduleView] = useState<{
    remote: string;
    schedule: CheckpointSchedule | null;
  } | null>(null);
  const [changes, setChanges] = useState<{
    remote: string;
    before: string;
    after: string;
    files: BackupFileChanges;
  } | null>(null);
  const operationInProgress = useRef(false);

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
    const listening = onBackupLine((line) =>
      setLiveLines((prev) => [...prev.slice(-(LIVE_LOG_LINES - 1)), line]),
    );
    void listening.catch(() => {});
    return () => {
      void listening.then((unlisten) => unlisten()).catch(() => {});
    };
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
  const checkpoint = checkpointView?.remote === effectiveRemote ? checkpointView.checkpoint : null;
  const schedule = scheduleView?.remote === effectiveRemote ? scheduleView.schedule : null;
  const currentChanges = changes?.remote === effectiveRemote ? changes : null;
  const disabled = !backup?.found || remotes === null || !effectiveRemote || busy !== null;

  useEffect(() => {
    if (remotes === null || !effectiveRemote) return;
    let current = true;
    let request = 0;
    const refresh = () => {
      const id = ++request;
      void api.backupCheckpointStatus(effectiveRemote).then(
        (checkpoint) => {
          if (current && id === request) setCheckpointView({ remote: effectiveRemote, checkpoint });
        },
        (err: unknown) => {
          if (current && id === request) setError(String(err));
        },
      );
      void api.backupCheckpointSchedule(effectiveRemote).then(
        (schedule) => {
          if (current && id === request) setScheduleView({ remote: effectiveRemote, schedule });
        },
        (err: unknown) => {
          if (current && id === request) setError(String(err));
        },
      );
      void api
        .backupHistory()
        .then((rows) => {
          if (current && id === request) setHistory(rows);
        })
        .catch(() => {});
    };
    refresh();
    const listening = onBackupUpdated(refresh);
    void listening.catch(() => {});
    return () => {
      current = false;
      void listening.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [effectiveRemote, remotes]);

  const runOperation = async (label: I18nKey, task: () => Promise<void>) => {
    if (operationInProgress.current) return;
    operationInProgress.current = true;
    setBusy(label);
    setError(null);
    setLiveLines([]);
    setBackupLog(null);
    try {
      await task();
    } catch (err) {
      setError(String(err));
    } finally {
      operationInProgress.current = false;
      setBusy(null);
    }
  };

  const stage = () =>
    void runOperation("checkpoint.uploading", async () => {
      setChanges(null);
      const next = await api.backupCheckpointStage(
        checkpoint?.source ?? source.trim(),
        effectiveRemote,
      );
      setCheckpointView({ remote: effectiveRemote, checkpoint: next });
    });

  const finish = (action: BackupCheckpointAction, target: string) =>
    void runOperation("checkpoint.finishing", async () => {
      const next = await api.backupCheckpointFinish(effectiveRemote, action, target);
      setCheckpointView({ remote: effectiveRemote, checkpoint: next });
      setChanges(null);
    });

  const compare = (previous?: string) => {
    const before = previous
      ? checkpoint?.retained.find((folder) => folder.id === previous)?.remote
      : checkpoint?.active.remote;
    const after = previous ? checkpoint?.active.remote : checkpoint?.pending?.remote;
    if (!before || !after) return;
    void runOperation("checkpoint.comparing", async () => {
      setChanges(null);
      const files = await api.backupCheckpointCompare(effectiveRemote, previous);
      setChanges({ remote: effectiveRemote, before, after, files });
    });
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
                disabled={!!busy}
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
                disabled={!!busy}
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
              disabled={!!busy}
              onChange={(e) => setRemoteText(e.target.value)}
            />
          </label>
        )}
        <div className="flex items-end gap-2">
          <label className="flex min-w-0 flex-1 flex-col gap-1 text-[12px] text-mut">
            {t("backup.sourceFolder")}
            <input
              className="min-w-0 rounded-md border border-edge bg-raise px-3 py-2 font-mono text-[12.5px] text-fg placeholder:text-mut/60"
              placeholder="D:/"
              value={source}
              disabled={!!busy}
              onChange={(e) => setSource(e.target.value)}
            />
          </label>
          <button
            type="button"
            className="shrink-0 rounded-md border border-edge px-3 py-2 text-[12px] text-fg hover:bg-raise disabled:opacity-40"
            disabled={!!busy}
            onClick={() => {
              void open({ directory: true, title: t("backup.pickSource") })
                .then((picked) => {
                  if (typeof picked === "string") setSource(picked);
                })
                .catch((err: unknown) => setError(String(err)));
            }}
          >
            {t("backup.browse")}
          </button>
        </div>
      </div>
      {/^[A-Za-z]:[\\/]$/.test(source.trim()) && (
        <p className="mt-2 text-[12px] text-mut">{t("backup.driveScope")}</p>
      )}
      <div className="mt-3 flex items-center gap-3">
        <button
          className="rounded-md bg-accent px-4 py-2 text-[13px] font-semibold text-ink disabled:opacity-40"
          disabled={disabled || !source.trim() || !!checkpoint?.pending}
          onClick={() =>
            void runOperation("backup.backingUp", async () => {
              setChanges(null);
              setBackupLog(await api.backupRun(source.trim(), effectiveRemote));
            })
          }
        >
          {t("backup.backupNow")}
        </button>
        {busy && (
          <span role="status" className="text-[12px] text-mut">
            {t(busy)}
          </span>
        )}
        {backupLog ? (
          <span className={`text-[12px] ${backupLog.ok ? "text-good" : "text-bad"}`}>
            {backupLog.ok ? t("backup.complete") : t("backup.failed")}
          </span>
        ) : null}
      </div>
      {error && (
        <pre
          role="alert"
          className="mt-2 max-h-40 overflow-y-auto whitespace-pre-wrap break-all rounded-md border border-edge bg-ink p-3 font-mono text-[11px] text-bad"
        >
          {error}
        </pre>
      )}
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
      <BackupCheckpointPanel
        checkpoint={checkpoint}
        disabled={disabled || !(checkpoint?.source ?? source.trim())}
        stage={stage}
        finish={finish}
        compare={compare}
        open={(id) => {
          void api
            .openUrl(`https://drive.google.com/drive/folders/${encodeURIComponent(id)}`)
            .catch((err: unknown) => setError(String(err)));
        }}
        changes={currentChanges}
      />
      <BackupSchedulePanel
        key={JSON.stringify([
          effectiveRemote,
          schedule?.enabled,
          schedule?.intervalDays,
          schedule?.maxSaved,
          schedule?.source,
        ])}
        editable={!disabled && !!(checkpoint?.source ?? source.trim())}
        source={checkpoint?.source ?? source.trim()}
        remote={effectiveRemote}
        schedule={schedule}
        savedCount={checkpoint ? checkpoint.retained.length + 1 : null}
        save={(settings) =>
          void runOperation("checkpoint.scheduleSaving", async () => {
            const next = await api.backupCheckpointConfigure(settings);
            setScheduleView({ remote: effectiveRemote, schedule: next });
          })
        }
      />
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
