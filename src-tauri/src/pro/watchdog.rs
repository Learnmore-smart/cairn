use notify::{
    event::{ModifyKind, RenameMode},
    Event, EventKind, RecursiveMode, Watcher,
};
use serde::Serialize;
use std::{
    collections::VecDeque,
    path::PathBuf,
    time::{Duration, Instant},
};

pub const BURST_WINDOW: Duration = Duration::from_secs(3);
pub const BURST_THRESHOLD: usize = 20;
pub const BURST_COOLDOWN: Duration = Duration::from_secs(60);

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct WatchdogStatus {
    pub running: bool,
    pub watched_paths: Vec<String>,
    pub burst_count: u64,
    /// Epoch seconds of the most recent trip.
    pub last_burst_at: Option<u64>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DeleteBurst {
    pub count: usize,
    pub window_secs: u64,
    pub at: u64,
}

/// Sliding-window tripwire. Kept pure (time is injected) so the trip logic is
/// unit-testable without touching the filesystem.
pub struct BurstDetector {
    hits: VecDeque<Instant>,
    cooldown_until: Option<Instant>,
}

impl BurstDetector {
    pub fn new() -> Self {
        Self {
            hits: VecDeque::new(),
            cooldown_until: None,
        }
    }

    /// Records one deletion-like event; returns `Some(count)` exactly once per
    /// trip, then stays quiet until the cooldown lapses.
    pub fn record(&mut self, now: Instant) -> Option<usize> {
        while let Some(&t) = self.hits.front() {
            if now.duration_since(t) > BURST_WINDOW {
                self.hits.pop_front();
            } else {
                break;
            }
        }
        self.hits.push_back(now);
        if let Some(c) = self.cooldown_until {
            if now < c {
                return None;
            }
            self.cooldown_until = None;
        }
        if self.hits.len() > BURST_THRESHOLD {
            let count = self.hits.len();
            self.hits.clear();
            self.cooldown_until = Some(now + BURST_COOLDOWN);
            return Some(count);
        }
        None
    }
}

/// Deletes and moves that leave the watched tree both count.
pub fn is_delete_event(e: &Event) -> bool {
    matches!(e.kind, EventKind::Remove(_))
        || matches!(
            e.kind,
            EventKind::Modify(ModifyKind::Name(RenameMode::From))
        )
}

pub struct WatchGuard {
    // Dropping the watcher unregisters every watched path.
    watcher: notify::RecommendedWatcher,
    pub paths: Vec<String>,
}

impl WatchGuard {
    /// Stops watching one path. Matching is slash/case-insensitive (Windows).
    pub fn unwatch(&mut self, path: &std::path::Path) -> Result<(), String> {
        let key = path.to_string_lossy().replace('/', "\\").to_lowercase();
        let target = self
            .paths
            .iter()
            .find(|p| p.replace('/', "\\").to_lowercase() == key)
            .cloned();
        match target {
            Some(t) => {
                self.watcher
                    .unwatch(std::path::Path::new(&t))
                    .map_err(|e| format!("{t}: {e}"))?;
                self.paths.retain(|p| p != &t);
                Ok(())
            }
            None => Err(format!("{} is not watched", path.display())),
        }
    }
}

pub fn start(
    paths: &[PathBuf],
    sink: impl Fn(Event) + Send + 'static,
) -> Result<WatchGuard, String> {
    let mut watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
        if let Ok(event) = res {
            sink(event);
        }
    })
    .map_err(|e| format!("failed to create watcher: {e}"))?;

    let mut watched = Vec::new();
    for p in paths {
        watcher
            .watch(p, RecursiveMode::Recursive)
            .map_err(|e| format!("{}: {e}", p.display()))?;
        watched.push(p.to_string_lossy().into_owned());
    }
    Ok(WatchGuard {
        watcher,
        paths: watched,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detector_trips_once_then_cools_down() {
        let mut d = BurstDetector::new();
        let t0 = Instant::now();
        let mut tripped = None;
        for i in 0..BURST_THRESHOLD + 1 {
            tripped = d
                .record(t0 + Duration::from_millis(i as u64 * 50))
                .or(tripped);
        }
        assert_eq!(tripped, Some(BURST_THRESHOLD + 1));
        // During cooldown, another wave does not re-trip.
        for i in 0..BURST_THRESHOLD + 5 {
            assert!(d
                .record(t0 + Duration::from_millis(1100 + i as u64 * 50))
                .is_none());
        }
    }

    #[test]
    fn detector_ignores_slow_deletion() {
        let mut d = BurstDetector::new();
        let t0 = Instant::now();
        for i in 0..40 {
            assert!(d.record(t0 + Duration::from_secs(i * 2)).is_none());
        }
    }

    #[test]
    fn delete_events_cover_remove_and_move_out() {
        let rm = Event::new(EventKind::Remove(notify::event::RemoveKind::File));
        assert!(is_delete_event(&rm));
        let mv_out = Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::From)));
        assert!(is_delete_event(&mv_out));
        let mv_in = Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::To)));
        assert!(!is_delete_event(&mv_in));
        let write = Event::new(EventKind::Modify(ModifyKind::Data(
            notify::event::DataChange::Any,
        )));
        assert!(!is_delete_event(&write));
    }
}
