import type { BackupCheckpoint, BackupCheckpointAction, BackupFileChanges } from "../api";
import { t } from "../i18n";

const buttonClass =
  "rounded-md border border-edge px-3 py-1.5 text-[12px] font-medium text-fg hover:bg-raise disabled:opacity-40";
const deleteClass = buttonClass.replace("text-fg", "text-bad");

interface Props {
  checkpoint: BackupCheckpoint | null;
  disabled: boolean;
  stage: () => void;
  finish: (action: BackupCheckpointAction, target: string) => void;
  compare: (previous?: string) => void;
  open: (id: string) => void;
  changes: { before: string; after: string; files: BackupFileChanges } | null;
}

export function BackupCheckpointPanel({
  checkpoint,
  disabled,
  stage,
  finish,
  compare,
  open,
  changes,
}: Props) {
  const pending = checkpoint?.pending;
  const confirmRemoval = (folder: string, action: BackupCheckpointAction, target: string) => {
    if (window.confirm(t("checkpoint.confirm", { folder }))) finish(action, target);
  };

  return (
    <section className="mt-4 space-y-3 border-t border-edge/60 pt-3">
      <div>
        <h3 className="text-[13px] font-semibold text-fg">{t("checkpoint.title")}</h3>
        <p className="mt-1 text-[12px] text-mut">{t("checkpoint.hint")}</p>
      </div>
      {checkpoint && (
        <div className="space-y-2 rounded-md border border-edge px-3 py-2">
          <FolderRow
            label={t(pending ? "checkpoint.previous" : "checkpoint.active")}
            remote={checkpoint.active.remote}
            id={checkpoint.active.id}
            open={open}
          />
          {pending && (
            <FolderRow
              label={t(
                pending.phase === "uploading" ? "checkpoint.incomplete" : "checkpoint.verified",
              )}
              remote={pending.remote}
              id={pending.folderId}
              open={open}
            />
          )}
        </div>
      )}
      <div className="flex flex-wrap items-center gap-2">
        <button className={buttonClass} disabled={disabled} onClick={stage}>
          {t(
            pending?.phase === "uploading"
              ? "checkpoint.resume"
              : pending
                ? "checkpoint.refresh"
                : "checkpoint.create",
          )}
        </button>
        {checkpoint && pending && pending.phase !== "uploading" && (
          <>
            <button className={buttonClass} disabled={disabled} onClick={() => compare()}>
              {t("checkpoint.compare")}
            </button>
            <button
              className={buttonClass}
              disabled={disabled}
              onClick={() => finish("keep", pending.remote)}
            >
              {t("checkpoint.keep")}
            </button>
            <button
              className={deleteClass}
              disabled={disabled}
              onClick={() =>
                confirmRemoval(checkpoint.active.remote, "removePrevious", pending.remote)
              }
            >
              {t(pending.phase === "removing" ? "checkpoint.retryDelete" : "checkpoint.delete")}
            </button>
          </>
        )}
      </div>
      {!!checkpoint?.retained.length && (
        <div className="space-y-2">
          <h4 className="text-[12px] font-semibold text-fg">{t("checkpoint.retained")}</h4>
          <ul className="space-y-2">
            {checkpoint.retained.map((folder) => (
              <li key={folder.id} className="rounded-md border border-edge px-3 py-2">
                <FolderRow remote={folder.remote} id={folder.id} open={open} />
                <div className="mt-2 flex flex-wrap gap-2">
                  <button
                    className={buttonClass}
                    disabled={disabled}
                    onClick={() => compare(folder.id)}
                  >
                    {t("checkpoint.compareActive")}
                  </button>
                  <button
                    className={deleteClass}
                    disabled={disabled || !!pending}
                    onClick={() => confirmRemoval(folder.remote, "removeRetained", folder.id)}
                  >
                    {t("checkpoint.deleteRetained")}
                  </button>
                </div>
              </li>
            ))}
          </ul>
        </div>
      )}
      {changes && (
        <div className="space-y-2 rounded-md border border-edge px-3 py-2 text-[12px] text-mut">
          <p className="break-all">
            {t("checkpoint.compared", { before: changes.before, after: changes.after })}
          </p>
          <p>{t("checkpoint.compareNote")}</p>
          {(["added", "changed", "removed"] as const).map((kind) => {
            const group = changes.files[kind];
            const heading = t(`checkpoint.${kind}`, { count: group.count.toLocaleString() });
            return group.count ? (
              <details key={kind}>
                <summary className="cursor-pointer text-fg">{heading}</summary>
                <ul className="mt-1 max-h-40 space-y-1 overflow-y-auto pl-4 font-mono">
                  {group.examples.map((path) => (
                    <li className="break-all" key={path}>
                      {path}
                    </li>
                  ))}
                </ul>
                {group.count > group.examples.length && (
                  <p className="mt-1 pl-4">
                    {t("checkpoint.samples", { count: group.examples.length })}
                  </p>
                )}
              </details>
            ) : (
              <p key={kind}>{heading}</p>
            );
          })}
        </div>
      )}
    </section>
  );
}

function FolderRow({
  label,
  remote,
  id,
  open,
}: {
  label?: string;
  remote: string;
  id: string | null;
  open: (id: string) => void;
}) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-2">
      <div className="min-w-0 text-[12px]">
        {label && <p className="font-medium text-fg">{label}</p>}
        <p className="break-all font-mono text-mut">{remote}</p>
      </div>
      {id && (
        <button className={buttonClass} onClick={() => open(id)}>
          {t("checkpoint.openDrive")}
        </button>
      )}
    </div>
  );
}
