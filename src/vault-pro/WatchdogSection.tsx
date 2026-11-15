import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { api, type WatchdogStatus } from "../api";
import { Section } from "../components/Section";
import { t } from "../i18n";

export function WatchdogSection() {
  const [watch, setWatch] = useState<WatchdogStatus | null>(null);
  const [watchInput, setWatchInput] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    const refresh = () => {
      void api
        .watchdogStatus()
        .then(setWatch)
        .catch(() => {});
    };
    refresh();
    const t = setInterval(refresh, 5000);
    return () => clearInterval(t);
  }, []);

  const act = async (fn: () => Promise<WatchdogStatus>) => {
    setBusy(true);
    try {
      setWatch(await fn());
    } finally {
      setBusy(false);
    }
  };

  const watchPaths = () => {
    const paths = new Set(watch?.watchedPaths ?? []);
    const v = watchInput.trim();
    if (v) paths.add(v);
    return [...paths];
  };

  return (
    <Section title={t("watchdog.title")} hint={t("watchdog.hint")}>
      <div className="flex items-center gap-3">
        <span
          className={`h-2.5 w-2.5 rounded-full ${watch?.running ? "bg-good animate-pulse" : "bg-mut/40"}`}
        />
        <span className="text-[13px]">
          {watch?.running
            ? t("watchdog.watching", { n: watch.watchedPaths.length })
            : t("watchdog.stopped")}
        </span>
        <span className="text-[12px] text-mut">
          {watch && watch.burstCount > 0
            ? t("watchdog.bursts", {
                count: watch.burstCount,
                time: watch.lastBurstAt
                  ? new Date(watch.lastBurstAt * 1000).toLocaleTimeString()
                  : "--",
              })
            : t("watchdog.noBursts")}
        </span>
        <div className="ml-auto flex gap-2">
          {watch?.running ? (
            <button
              className="rounded-md border border-edge bg-raise px-3 py-1.5 text-[12.5px] hover:text-fg disabled:opacity-40"
              disabled={busy}
              onClick={() => void act(() => api.watchdogStop())}
            >
              {t("watchdog.stop")}
            </button>
          ) : (
            <button
              className="rounded-md bg-accent px-3 py-1.5 text-[12.5px] font-semibold text-ink disabled:opacity-40"
              disabled={busy || watchPaths().length === 0}
              onClick={() => void act(() => api.watchdogStart(watchPaths()))}
            >
              {t("watchdog.start")}
            </button>
          )}
        </div>
      </div>
      <div className="mt-3 flex gap-2">
        <input
          className="min-w-0 flex-1 rounded-md border border-edge bg-raise px-3 py-2 font-mono text-[12.5px] placeholder:text-mut/60"
          placeholder={t("watchdog.placeholder")}
          value={watchInput}
          onChange={(e) => setWatchInput(e.target.value)}
        />
        <button
          className="rounded-md border border-edge bg-raise px-3 py-2 text-[13px] hover:text-fg"
          onClick={() => {
            void open({ directory: true, title: t("watchdog.browseDialogTitle") }).then(
              (picked) => {
                if (typeof picked === "string") setWatchInput(picked);
              },
            );
          }}
        >
          {t("vault.browse")}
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
                title={t("watchdog.unwatchTitle")}
                onClick={() => void act(() => api.watchdogUnwatch(p))}
              >
                ×
              </button>
            </li>
          ))}
        </ul>
      ) : null}
    </Section>
  );
}
