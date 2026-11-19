//! Tauri commands + runtime wiring exclusive to the Pro edition.

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{async_runtime::JoinHandle, AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;

use super::{backup, checkpoint, checkpoint_schedule, license, watchdog};
use crate::{find_entry, norm, now_secs, AppState, VaultShared};

const WATCH_FILE: &str = "cairn-watchdog.json";
const HISTORY_FILE: &str = "cairn-backups.json";
const LICENSE_ERR: &str = "Cairn Pro license required — activate Pro in the Vault tab";

pub struct WatchShared {
    guard: Option<watchdog::WatchGuard>,
    stop: Option<Arc<AtomicBool>>,
    join: Option<thread::JoinHandle<()>>,
    /// Where the running/intended config is persisted.
    persist: Option<PathBuf>,
    /// Paths the watchdog is meant to cover — restored after restarts.
    intended: Vec<String>,
}

/// Burst counters live outside `WatchShared` so the watcher thread never has
/// to lock the same mutex `watchdog_stop` holds while joining it.
pub struct WatchStats {
    bursts: u64,
    last_burst_at: Option<u64>,
}

/// Pro-only managed state (separate from `AppState` so the free edition
/// carries no watchdog machinery).
pub struct ProState {
    watch: Mutex<WatchShared>,
    stats: Mutex<WatchStats>,
    backup: Mutex<()>,
    /// Verified license — `None` means Pro features stay locked.
    license: Mutex<Option<license::LicenseInfo>>,
}

impl Default for ProState {
    fn default() -> Self {
        Self {
            watch: Mutex::new(WatchShared {
                guard: None,
                stop: None,
                join: None,
                persist: None,
                intended: Vec::new(),
            }),
            stats: Mutex::new(WatchStats {
                bursts: 0,
                last_burst_at: None,
            }),
            backup: Mutex::new(()),
            license: Mutex::new(None),
        }
    }
}

/// Shared activation flag lives on `AppState` so free-tier commands like
/// `vault_add` can enforce the folder cap without knowing ProState exists.
fn set_active(state: &AppState, on: bool) {
    state
        .pro_active
        .store(on, std::sync::atomic::Ordering::SeqCst);
}

fn require_license(pro: &ProState) -> Result<(), String> {
    if pro.license.lock().unwrap().is_some() {
        Ok(())
    } else {
        Err(LICENSE_ERR.into())
    }
}

#[derive(serde::Deserialize)]
struct WatchFile {
    running: bool,
    paths: Vec<String>,
}

fn save_watch(s: &WatchShared) {
    if let Some(file) = &s.persist {
        let _ = std::fs::write(
            file,
            serde_json::to_string_pretty(&serde_json::json!({
                "running": s.guard.is_some(),
                "paths": s.intended,
            }))
            .unwrap_or_default(),
        );
    }
}

/// Restores watchdog persistence + re-arms if it was running. Called from
/// setup under `#[cfg(feature = "pro")]`.
pub fn rearm(app: &AppHandle, dir: &Path) {
    let watch_file = dir.join(WATCH_FILE);
    let saved: Option<WatchFile> = std::fs::read_to_string(&watch_file)
        .ok()
        .and_then(|json| serde_json::from_str(&json).ok());
    let st = app.state::<AppState>();
    let pst = app.state::<ProState>();
    *pst.license.lock().unwrap() = license::load(dir);
    set_active(&st, pst.license.lock().unwrap().is_some());
    let mut to_start: Vec<PathBuf> = Vec::new();
    {
        let mut s = pst.watch.lock().unwrap();
        s.persist = Some(watch_file);
        if let Some(w) = saved {
            s.intended = w.paths;
            if w.running {
                to_start = s
                    .intended
                    .iter()
                    .map(PathBuf::from)
                    .filter(|p| p.is_dir())
                    .collect();
            }
        }
    }
    if !to_start.is_empty() {
        let _ = start_watch(app, &st, &pst, to_start);
    }
}

pub fn start_checkpoint_scheduler(app: &AppHandle, dir: &Path) {
    let app = app.clone();
    let schedules = dir.join(checkpoint_schedule::SCHEDULE);
    let journal = dir.join(checkpoint::JOURNAL);
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(30));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            let app = app.clone();
            let schedules = schedules.clone();
            let journal = journal.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || {
                let pro = app.state::<ProState>();
                if require_license(&pro).is_err() {
                    return;
                }
                let Ok(lock) = pro.backup.try_lock() else {
                    return;
                };
                let result = checkpoint_schedule::tick(
                    &schedules,
                    &journal,
                    now_secs(),
                    &mut |args, stream| {
                        checkpoint::rclone(args, stream, |line| backup_line(&app, line))
                    },
                );
                drop(lock);
                if matches!(result, Ok(true)) {
                    let _ = app.emit("cairn://backup-updated", ());
                }
            })
            .await;
        }
    });
}

/// Schedules a timed relock after `minutes` — the Pro unlock timer. `s` must
/// be the already-locked `VaultShared` from `vault_unlock` (avoids re-locking
/// the mutex mid-command).
pub fn schedule_relock(
    app: &AppHandle,
    s: &mut VaultShared,
    key: String,
    path: PathBuf,
    minutes: u64,
) {
    if let Some(h) = s.relock.remove(&key) {
        h.abort();
    }
    let app2 = app.clone();
    let p2 = path.clone();
    let key2 = key.clone();
    let handle: JoinHandle<()> = tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(minutes * 60)).await;
        let user = crate::vault::current_user();
        let _ = crate::vault::lock(&p2, &user);
        let st = app2.state::<AppState>();
        let mut s = st.vault.lock().unwrap();
        if let Ok(e) = find_entry(&mut s, &key2) {
            e.locked = true;
            e.unlock_at = None;
        }
        s.relock.remove(&key2);
    });
    s.relock.insert(key, handle);
}

// ---------- watchdog ----------

fn watch_status(s: &WatchShared, stats: &WatchStats) -> watchdog::WatchdogStatus {
    watchdog::WatchdogStatus {
        running: s.guard.is_some(),
        watched_paths: s
            .guard
            .as_ref()
            .map(|g| g.paths.clone())
            .unwrap_or_default(),
        burst_count: stats.bursts,
        last_burst_at: stats.last_burst_at,
    }
}

fn stop_watch(s: &mut WatchShared) {
    s.guard = None; // dropping the watcher unregisters all paths
    if let Some(flag) = &s.stop {
        flag.store(true, Ordering::SeqCst);
    }
    s.stop = None;
    if let Some(join) = s.join.take() {
        let _ = join.join();
    }
}

/// Starts the guard + detector thread over `dirs`. Caller owns persistence —
/// `WatchShared.intended` must already hold the path list.
fn start_watch(
    app: &AppHandle,
    state: &AppState,
    pro: &ProState,
    mut dirs: Vec<PathBuf>,
) -> Result<(), String> {
    {
        let mut s = pro.watch.lock().unwrap();
        stop_watch(&mut s);
    }
    // Vault folders always ride the watchdog — protection shouldn't depend
    // on the user remembering to list them twice.
    let vault_paths: Vec<PathBuf> = state
        .vault
        .lock()
        .unwrap()
        .entries
        .iter()
        .map(|e| PathBuf::from(&e.path))
        .filter(|p| p.is_dir())
        .collect();
    for vp in vault_paths {
        if !dirs.iter().any(|d| norm(d) == norm(&vp)) {
            dirs.push(vp);
        }
    }

    let (tx, rx) = mpsc::channel::<notify::Event>();
    let guard = watchdog::start(&dirs, move |event| {
        let _ = tx.send(event);
    })?;

    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = stop.clone();
    let app2 = app.clone();
    let join = thread::spawn(move || {
        let mut detector = watchdog::BurstDetector::new();
        loop {
            if stop_flag.load(Ordering::SeqCst) {
                break;
            }
            match rx.recv_timeout(Duration::from_millis(300)) {
                Ok(event) => {
                    if !watchdog::is_delete_event(&event) {
                        continue;
                    }
                    if let Some(count) = detector.record(Instant::now()) {
                        let st = app2.state::<AppState>();
                        let pst = app2.state::<ProState>();
                        let at = {
                            let mut stats = pst.stats.lock().unwrap();
                            stats.bursts += 1;
                            stats.last_burst_at = Some(now_secs());
                            stats.last_burst_at
                        };
                        // Emergency: slam every vault folder shut.
                        let vault_paths: Vec<PathBuf> = {
                            let s = st.vault.lock().unwrap();
                            s.entries.iter().map(|e| PathBuf::from(&e.path)).collect()
                        };
                        let user = crate::vault::current_user();
                        for p in &vault_paths {
                            let _ = crate::vault::lock(p, &user);
                        }
                        {
                            let mut s = st.vault.lock().unwrap();
                            for e in s.entries.iter_mut() {
                                e.locked = true;
                                e.unlock_at = None;
                            }
                        }
                        // Top-priority alert — works even with the window hidden.
                        let secs = watchdog::BURST_WINDOW.as_secs();
                        let _ = app2
                            .notification()
                            .builder()
                            .title("Cairn — delete burst blocked")
                            .body(format!(
                                "{count} files removed inside {secs}s — vault folders re-locked."
                            ))
                            .show();
                        let _ = app2.emit(
                            "cairn://delete-burst",
                            watchdog::DeleteBurst {
                                count,
                                window_secs: secs,
                                at: at.unwrap_or_else(now_secs),
                            },
                        );
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    });

    let mut s = pro.watch.lock().unwrap();
    s.guard = Some(guard);
    s.stop = Some(stop);
    s.join = Some(join);
    Ok(())
}

#[tauri::command]
pub fn watchdog_status(state: State<ProState>) -> watchdog::WatchdogStatus {
    let s = state.watch.lock().unwrap();
    let stats = state.stats.lock().unwrap();
    watch_status(&s, &stats)
}

#[tauri::command]
pub fn watchdog_stop(state: State<ProState>) -> watchdog::WatchdogStatus {
    let mut s = state.watch.lock().unwrap();
    stop_watch(&mut s);
    s.intended.clear();
    save_watch(&s);
    let stats = state.stats.lock().unwrap();
    watch_status(&s, &stats)
}

#[tauri::command]
pub fn watchdog_start(
    app: AppHandle,
    state: State<AppState>,
    pro: State<ProState>,
    paths: Vec<String>,
) -> Result<watchdog::WatchdogStatus, String> {
    require_license(&pro)?;
    let dirs: Vec<PathBuf> = paths
        .iter()
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .collect();
    // start_watch folds in every vault folder — `dirs` may be empty here
    // only if both lists are empty.
    if dirs.is_empty() {
        return Err("no existing directories to watch".into());
    }
    {
        let mut s = pro.watch.lock().unwrap();
        s.intended = dirs
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
    }
    start_watch(&app, &state, &pro, dirs)?;
    let s = pro.watch.lock().unwrap();
    save_watch(&s);
    let stats = pro.stats.lock().unwrap();
    Ok(watch_status(&s, &stats))
}

#[tauri::command]
pub fn watchdog_unwatch(
    state: State<ProState>,
    path: String,
) -> Result<watchdog::WatchdogStatus, String> {
    let mut s = state.watch.lock().unwrap();
    let p = PathBuf::from(&path);
    let key = norm(&p);
    if let Some(g) = s.guard.as_mut() {
        g.unwatch(&p)?;
    }
    s.intended.retain(|i| norm(Path::new(i)) != key);
    save_watch(&s);
    let stats = state.stats.lock().unwrap();
    Ok(watch_status(&s, &stats))
}

// ---------- backup ----------

#[tauri::command]
pub fn backup_check() -> backup::BackupCheck {
    backup::check()
}

#[tauri::command]
pub async fn backup_remotes() -> Vec<String> {
    tauri::async_runtime::spawn_blocking(backup::remotes)
        .await
        .unwrap_or_default()
}

#[tauri::command]
pub async fn backup_run(
    app: AppHandle,
    state: State<'_, AppState>,
    pro: State<'_, ProState>,
    source: String,
    remote: String,
) -> Result<backup::BackupResult, String> {
    require_license(&pro)?;
    let dir = backup_dir(&state)?;
    backup_task(app, move |app| {
        let target = checkpoint::backup_target(
            &dir.join(checkpoint::JOURNAL),
            &source,
            &remote,
            &mut |args, stream| checkpoint::rclone(args, stream, |line| backup_line(app, line)),
        )?;
        let result = backup::run(&source, &target, target != remote, |line| {
            backup_line(app, line)
        })?;
        backup::append_history(
            &dir.join(HISTORY_FILE),
            backup::BackupRecord {
                at: now_secs(),
                source,
                remote: target,
                ok: result.ok,
                tail: result.log.clone(),
            },
        );
        let _ = app.emit("cairn://backup-done", result.ok);
        Ok(result)
    })
    .await
}

fn backup_dir(state: &AppState) -> Result<PathBuf, String> {
    state
        .data_dir
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "Backup data directory is unavailable.".into())
}

fn backup_line(app: &AppHandle, line: &str) {
    let _ = app.emit("cairn://backup-line", line);
}

async fn backup_task<T: Send + 'static>(
    app: AppHandle,
    task: impl FnOnce(&AppHandle) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let pro = app.state::<ProState>();
        let lock = pro
            .backup
            .try_lock()
            .map_err(|_| "Another backup operation is running.".to_string())?;
        let result = task(&app);
        drop(lock);
        let _ = app.emit("cairn://backup-updated", ());
        result
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn backup_checkpoint_status(
    state: State<AppState>,
    pro: State<ProState>,
    remote: String,
) -> Result<Option<checkpoint::Checkpoint>, String> {
    require_license(&pro)?;
    checkpoint::status(&backup_dir(&state)?.join(checkpoint::JOURNAL), &remote)
}

#[tauri::command]
pub async fn backup_checkpoint_stage(
    app: AppHandle,
    state: State<'_, AppState>,
    pro: State<'_, ProState>,
    source: String,
    remote: String,
) -> Result<checkpoint::Checkpoint, String> {
    require_license(&pro)?;
    let file = backup_dir(&state)?.join(checkpoint::JOURNAL);
    backup_task(app, move |app| {
        checkpoint::stage(&file, &source, &remote, &mut |args, stream| {
            checkpoint::rclone(args, stream, |line| backup_line(app, line))
        })
    })
    .await
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CheckpointAction {
    Keep,
    RemovePrevious,
    RemoveRetained,
}

#[tauri::command]
pub async fn backup_checkpoint_finish(
    app: AppHandle,
    state: State<'_, AppState>,
    pro: State<'_, ProState>,
    remote: String,
    action: CheckpointAction,
    target: String,
) -> Result<checkpoint::Checkpoint, String> {
    require_license(&pro)?;
    let dir = backup_dir(&state)?;
    let file = dir.join(checkpoint::JOURNAL);
    backup_task(app, move |app| {
        let mut run =
            |args: &[&str], stream| checkpoint::rclone(args, stream, |line| backup_line(app, line));
        match action {
            CheckpointAction::Keep => {
                checkpoint_schedule::require_room(
                    &dir.join(checkpoint_schedule::SCHEDULE),
                    &file,
                    &remote,
                )?;
                checkpoint::keep(&file, &remote, &target, &mut run)
            }
            CheckpointAction::RemovePrevious => {
                checkpoint::approve(&file, &remote, &target, &mut run)
            }
            CheckpointAction::RemoveRetained => {
                checkpoint::remove_retained(&file, &remote, &target, &mut run)
            }
        }
    })
    .await
}

#[tauri::command]
pub fn backup_checkpoint_schedule(
    state: State<AppState>,
    pro: State<ProState>,
    remote: String,
) -> Result<Option<checkpoint_schedule::Schedule>, String> {
    require_license(&pro)?;
    checkpoint_schedule::view(
        &backup_dir(&state)?.join(checkpoint_schedule::SCHEDULE),
        &remote,
    )
}

#[tauri::command]
pub async fn backup_checkpoint_configure(
    app: AppHandle,
    state: State<'_, AppState>,
    pro: State<'_, ProState>,
    settings: checkpoint_schedule::ScheduleInput,
) -> Result<checkpoint_schedule::Schedule, String> {
    require_license(&pro)?;
    let dir = backup_dir(&state)?;
    backup_task(app, move |app| {
        let remote = checkpoint::normalize_target(&settings.remote);
        checkpoint::require_drive(&remote, &mut |args, stream| {
            checkpoint::rclone(args, stream, |line| backup_line(app, line))
        })?;
        checkpoint_schedule::configure(
            &dir.join(checkpoint_schedule::SCHEDULE),
            &dir.join(checkpoint::JOURNAL),
            settings,
            now_secs(),
        )
    })
    .await
}

#[tauri::command]
pub async fn backup_checkpoint_compare(
    app: AppHandle,
    state: State<'_, AppState>,
    pro: State<'_, ProState>,
    remote: String,
    previous: Option<String>,
) -> Result<super::checkpoint_diff::FileChanges, String> {
    require_license(&pro)?;
    let file = backup_dir(&state)?.join(checkpoint::JOURNAL);
    backup_task(app, move |app| {
        checkpoint::compare_files(&file, &remote, previous.as_deref(), &mut |args, stream| {
            checkpoint::rclone(args, stream, |line| backup_line(app, line))
        })
    })
    .await
}

#[tauri::command]
pub fn backup_history(state: State<AppState>) -> Vec<backup::BackupRecord> {
    state
        .data_dir
        .lock()
        .unwrap()
        .as_ref()
        .map(|d| backup::load_history(&d.join(HISTORY_FILE)))
        .unwrap_or_default()
}

// ---------- license ----------

#[tauri::command]
pub fn license_status(pro: State<ProState>) -> Option<license::LicenseInfo> {
    pro.license.lock().unwrap().clone()
}

#[tauri::command]
pub fn license_activate(
    state: State<AppState>,
    pro: State<ProState>,
    key: String,
) -> Result<license::LicenseInfo, String> {
    let dir = state
        .data_dir
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "data dir unavailable".to_string())?;
    let info = license::activate(&dir, key.trim())?;
    *pro.license.lock().unwrap() = Some(info.clone());
    set_active(&state, true);
    Ok(info)
}
