use serde::{Deserialize, Serialize};
use std::{fs, io::ErrorKind, path::Path};

use super::{backup, checkpoint};

pub(super) const SCHEDULE: &str = "cairn-checkpoint-schedules.json";
pub(super) const DAY: u64 = 86_400;
const PAUSE_RETRY: u64 = 3600;

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleInput {
    pub(super) source: String,
    pub(super) remote: String,
    pub(super) enabled: bool,
    pub(super) interval_days: u16,
    pub(super) max_saved: usize,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(super) enum ScheduleOutcome {
    Waiting,
    Completed,
    Limit,
    Review,
    Failed,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    #[serde(flatten)]
    settings: ScheduleInput,
    next_at: u64,
    last_completed_at: Option<u64>,
    pub(super) outcome: ScheduleOutcome,
    error: Option<String>,
}

fn load(file: &Path) -> Result<Vec<Schedule>, String> {
    match fs::read(file) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|err| format!("Could not read checkpoint schedules: {err}")),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(err) => Err(format!("Could not read checkpoint schedules: {err}")),
    }
}

pub(super) fn view(file: &Path, remote: &str) -> Result<Option<Schedule>, String> {
    let remote = checkpoint::normalize_target(remote);
    Ok(load(file)?
        .into_iter()
        .find(|entry| entry.settings.remote == remote))
}

pub(super) fn configure(
    file: &Path,
    journal: &Path,
    mut settings: ScheduleInput,
    now: u64,
) -> Result<Schedule, String> {
    settings.remote = checkpoint::normalize_target(&settings.remote);
    checkpoint::parse_target(&settings.remote)?;
    checkpoint::source_dir(&settings.source)?;
    if !(1..=90).contains(&settings.interval_days)
        || !(1..=20).contains(&settings.max_saved)
        || (settings.enabled && settings.max_saved < 2)
    {
        return Err("Choose an interval of 1–90 days and a limit of 1–20 backups. Automatic checkpoints need room for at least two backups.".into());
    }
    if let Some(backup) = checkpoint::status(journal, &settings.remote)? {
        backup.check_source(&settings.source)?;
    }
    let mut entries = load(file)?;
    let existing = entries
        .iter()
        .position(|entry| entry.settings.remote == settings.remote);
    let saved = existing.map(|index| &entries[index]);
    if let Some(old) = saved.filter(|entry| entry.settings == settings) {
        return Ok(old.clone());
    }
    let next_at = now.saturating_add(u64::from(settings.interval_days) * DAY);
    let schedule = Schedule {
        settings,
        next_at,
        last_completed_at: saved.and_then(|entry| entry.last_completed_at),
        outcome: ScheduleOutcome::Waiting,
        error: None,
    };
    if let Some(index) = existing {
        entries[index] = schedule.clone();
    } else {
        entries.push(schedule.clone());
    }
    backup::replace_json(file, &entries)?;
    Ok(schedule)
}

pub(super) fn require_room(file: &Path, journal: &Path, remote: &str) -> Result<(), String> {
    if let Some(schedule) = view(file, remote)? {
        let saved = checkpoint::status(journal, remote)?.map_or(1, |backup| backup.saved_count());
        if saved >= schedule.settings.max_saved {
            return Err("The saved-backup limit has been reached. Remove a retained backup or raise the limit before keeping both.".into());
        }
    }
    Ok(())
}

pub(super) fn tick(
    file: &Path,
    journal: &Path,
    now: u64,
    run: &mut checkpoint::Run<'_>,
) -> Result<bool, String> {
    let mut entries = load(file)?;
    let Some(index) = entries
        .iter()
        .position(|entry| entry.settings.enabled && entry.next_at <= now)
    else {
        return Ok(false);
    };
    let mut schedule = entries[index].clone();
    let remote = &schedule.settings.remote;
    let saved = checkpoint::status(journal, remote)?;
    let review = saved
        .as_ref()
        .is_some_and(|backup| backup.pending.is_some());
    let at_limit =
        saved.as_ref().map_or(1, |backup| backup.saved_count()) >= schedule.settings.max_saved;
    schedule.error = None;
    if review || at_limit {
        schedule.outcome = if review {
            ScheduleOutcome::Review
        } else {
            ScheduleOutcome::Limit
        };
        schedule.next_at = now.saturating_add(PAUSE_RETRY);
    } else {
        schedule.next_at = now.saturating_add(u64::from(schedule.settings.interval_days) * DAY);
        // Record the attempt before rclone starts. After a crash the staged
        // folder is presented for review and the frozen backup remains usable.
        entries[index] = schedule.clone();
        backup::replace_json(file, &entries)?;
        let result =
            checkpoint::stage(journal, &schedule.settings.source, remote, run).and_then(|backup| {
                let pending = backup
                    .pending
                    .ok_or_else(|| "No verified replacement was staged.".to_string())?;
                checkpoint::keep(journal, remote, &pending.remote, run)
            });
        match result {
            Ok(_) => {
                schedule.outcome = ScheduleOutcome::Completed;
                schedule.last_completed_at = Some(now);
            }
            Err(err) => {
                schedule.outcome = ScheduleOutcome::Failed;
                schedule.error = Some(err);
                schedule.next_at = now.saturating_add(PAUSE_RETRY);
            }
        }
    }
    entries[index] = schedule;
    backup::replace_json(file, &entries)?;
    Ok(true)
}
