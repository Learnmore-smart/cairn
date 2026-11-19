import { useState } from "react";
import type { CheckpointSchedule, CheckpointScheduleSettings } from "../api";
import { t } from "../i18n";

export function BackupSchedulePanel({
  editable,
  source,
  remote,
  schedule,
  savedCount,
  save,
}: {
  editable: boolean;
  source: string;
  remote: string;
  schedule: CheckpointSchedule | null;
  savedCount: number | null;
  save: (settings: CheckpointScheduleSettings) => void;
}) {
  const [enabled, setEnabled] = useState(schedule?.enabled ?? false);
  const [interval, setInterval] = useState(String(schedule?.intervalDays ?? 30));
  const [limit, setLimit] = useState(String(schedule?.maxSaved ?? 3));
  const inputClass = "w-24 rounded-md border border-edge bg-raise px-2 py-1.5 text-fg";
  const intervalDays = Number(interval);
  const maxSaved = Number(limit);
  const valid =
    Number.isInteger(intervalDays) &&
    intervalDays >= 1 &&
    intervalDays <= 90 &&
    Number.isInteger(maxSaved) &&
    maxSaved >= (enabled ? 2 : 1) &&
    maxSaved <= 20;

  return (
    <form
      className="mt-3 space-y-3 rounded-md border border-edge p-3 text-[12px]"
      onSubmit={(event) => {
        event.preventDefault();
        if (valid && editable) save({ enabled, source, remote, intervalDays, maxSaved });
      }}
    >
      <div>
        <h4 className="font-semibold text-fg">{t("checkpoint.scheduleTitle")}</h4>
        <p className="mt-1 text-mut">{t("checkpoint.scheduleHint")}</p>
      </div>
      <fieldset disabled={!editable} className="space-y-3 disabled:opacity-50">
        <label className="flex w-fit items-center gap-2 font-medium text-fg">
          <input
            type="checkbox"
            checked={enabled}
            onChange={(event) => setEnabled(event.target.checked)}
          />
          {t("checkpoint.scheduleEnabled")}
        </label>
        <div className="flex flex-wrap gap-x-5 gap-y-2">
          <label className="flex flex-wrap items-center gap-2 text-mut">
            {t("checkpoint.scheduleDays")}
            <input
              className={inputClass}
              type="number"
              min="1"
              max="90"
              required
              value={interval}
              onChange={(event) => setInterval(event.target.value)}
            />
            {t("checkpoint.scheduleDaysUnit")}
          </label>
          <label className="flex flex-wrap items-center gap-2 text-mut">
            {t("checkpoint.scheduleMax")}
            <input
              className={inputClass}
              type="number"
              min={enabled ? 2 : 1}
              max="20"
              required
              value={limit}
              onChange={(event) => setLimit(event.target.value)}
            />
            {t("checkpoint.scheduleMaxUnit")}
          </label>
        </div>
        <p className="text-mut">{t("checkpoint.scheduleRetentionHelp")}</p>
        <button
          type="submit"
          disabled={!valid}
          className="rounded-md border border-edge px-3 py-1.5 font-medium text-fg hover:bg-raise disabled:opacity-40"
        >
          {t("checkpoint.scheduleSave")}
        </button>
      </fieldset>
      {schedule && (
        <div className="space-y-1 text-mut" role="status">
          {savedCount !== null && (
            <p>{t("checkpoint.scheduleCount", { count: savedCount, max: schedule.maxSaved })}</p>
          )}
          {schedule.lastCompletedAt !== null && (
            <p>
              {t("checkpoint.scheduleLast", {
                date: new Date(schedule.lastCompletedAt * 1000).toLocaleString(),
              })}
            </p>
          )}
          {schedule.enabled && (
            <>
              <p>{t(`checkpoint.schedule.${schedule.outcome}`)}</p>
              <p>
                {t("checkpoint.scheduleNext", {
                  date: new Date(schedule.nextAt * 1000).toLocaleString(),
                })}
              </p>
              {schedule.error && (
                <p className="whitespace-pre-wrap break-all text-bad">{schedule.error}</p>
              )}
            </>
          )}
        </div>
      )}
    </form>
  );
}
