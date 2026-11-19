use super::checkpoint::{
    approve, backup_target, compare_files, keep, remove_retained, stage, status, Phase, Run,
};
use super::checkpoint_schedule::{self, ScheduleInput, ScheduleOutcome, DAY};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::PathBuf};

const BASE: &str = "gdrive:backup";

struct Fixture {
    dir: PathBuf,
    source: String,
    journal: PathBuf,
    folders: BTreeMap<String, String>,
    verify: bool,
    upload: bool,
    purges: usize,
    lost_purge_response: bool,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("cairn-checkpoint-{}-{name}", std::process::id()));
        std::fs::create_dir_all(dir.join("source")).unwrap();
        Self {
            source: dir.join("source").to_string_lossy().into_owned(),
            journal: dir.join("journal.json"),
            dir,
            folders: BTreeMap::from([(BASE.into(), "original".into())]),
            verify: true,
            upload: true,
            purges: 0,
            lost_purge_response: false,
        }
    }

    fn run(&mut self, args: &[&str], _: bool) -> Result<Vec<u8>, String> {
        let result = match args[0] {
            "listremotes" => return Ok(b"gdrive:\n".to_vec()),
            "lsjson" => {
                if args.contains(&"--files-only") {
                    let files = if args[1] == BASE {
                        [("changed", "abc"), ("removed", "def")]
                    } else {
                        [("added", "def"), ("changed", "xyz")]
                    };
                    return Ok(serde_json::to_vec(&files.map(|(path, md5)| {
                        json!({
                            "Path": path, "Size": 10, "ModTime": "2026-11-18T12:00:00Z",
                            "Hashes": {"md5": md5},
                        })
                    }))
                    .unwrap());
                }
                assert_eq!(args[1], "gdrive:");
                Value::Array(
                    self.folders
                        .iter()
                        .map(|(path, id)| json!({"Name": &path[7..], "ID": id}))
                        .collect(),
                )
            }
            "size" => json!({"count": 1}),
            "mkdir" => {
                assert!(!self.folders.contains_key(args[1]));
                self.folders
                    .insert(args[1].into(), format!("id-{}", args[1].len()));
                Value::Null
            }
            "sync" => {
                assert!(args[2].starts_with("gdrive:backup.cairn-checkpoint-"));
                assert!(self.folders.contains_key(args[2]));
                if !self.upload {
                    return Err("copy failed".into());
                }
                Value::Null
            }
            "check" if self.verify => Value::Null,
            "check" => return Err("check failed".into()),
            "purge" => {
                assert_eq!(args[1], BASE);
                assert!(args.contains(&"--drive-use-trash=false"));
                self.purges += 1;
                self.folders.remove(args[1]);
                if self.lost_purge_response {
                    return Err("connection lost after purge".into());
                }
                Value::Null
            }
            other => panic!("unexpected rclone command: {other}"),
        };
        Ok(serde_json::to_vec(&result).unwrap())
    }

    fn with_runner<T>(&mut self, f: impl FnOnce(&std::path::Path, &str, &mut Run<'_>) -> T) -> T {
        let journal = self.journal.clone();
        let source = self.source.clone();
        f(&journal, &source, &mut |args, stream| {
            self.run(args, stream)
        })
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn failed_copy_or_verification_cannot_remove_the_previous_backup() {
    let mut f = Fixture::new("failed");
    f.upload = false;
    assert!(f
        .with_runner(|file, src, run| stage(file, src, BASE, run))
        .is_err());
    let pending = status(&f.journal, BASE).unwrap().unwrap().pending.unwrap();
    assert!(matches!(pending.phase, Phase::Uploading));
    assert!(f
        .with_runner(|file, _, run| approve(file, BASE, &pending.remote, run))
        .is_err());
    f.upload = true;
    f.verify = false;
    assert!(f
        .with_runner(|file, src, run| stage(file, src, BASE, run))
        .is_err());
    assert_eq!(f.purges, 0);
    assert!(f.folders.contains_key(BASE));
}

#[test]
fn approval_is_scoped_and_promotion_routes_future_backups() {
    let mut f = Fixture::new("approve");
    let pending = f
        .with_runner(|file, src, run| stage(file, src, BASE, run))
        .unwrap()
        .pending
        .unwrap();
    assert!(matches!(pending.phase, Phase::Ready));
    assert!(f
        .with_runner(|file, src, run| backup_target(file, src, BASE, run))
        .is_err());
    assert!(f
        .with_runner(|file, _, run| approve(file, BASE, "other", run))
        .is_err());
    f.verify = false;
    assert!(f
        .with_runner(|file, _, run| approve(file, BASE, &pending.remote, run))
        .is_err());
    f.verify = true;
    f.folders
        .insert(BASE.into(), "replacement-by-someone-else".into());
    assert!(f
        .with_runner(|file, _, run| approve(file, BASE, &pending.remote, run))
        .is_err());
    assert_eq!(f.purges, 0);
    f.folders.insert(BASE.into(), "original".into());
    f.with_runner(|file, _, run| approve(file, BASE, &pending.remote, run))
        .unwrap();
    assert_eq!(f.purges, 1);
    assert_eq!(
        f.with_runner(|file, src, run| backup_target(file, src, BASE, run))
            .unwrap(),
        pending.remote,
    );
}

#[test]
fn interrupted_cleanup_can_resume_without_deleting_a_replacement_folder() {
    let mut f = Fixture::new("cleanup");
    let pending = f
        .with_runner(|file, src, run| stage(file, src, BASE, run))
        .unwrap()
        .pending
        .unwrap();
    f.lost_purge_response = true;
    assert!(f
        .with_runner(|file, _, run| approve(file, BASE, &pending.remote, run))
        .is_err());
    let saved = status(&f.journal, BASE).unwrap().unwrap().pending.unwrap();
    assert!(matches!(saved.phase, Phase::Removing));
    f.folders
        .insert(BASE.into(), "replacement-by-someone-else".into());
    assert!(f
        .with_runner(|file, _, run| approve(file, BASE, &pending.remote, run))
        .is_err());
    f.folders.remove(BASE);
    f.verify = false;
    f.with_runner(|file, _, run| approve(file, BASE, &pending.remote, run))
        .unwrap();
    assert_eq!(f.purges, 1);
}

#[test]
fn compare_and_keep_both_then_optionally_remove_the_retained_backup() {
    let mut f = Fixture::new("keep");
    let candidate = f
        .with_runner(|file, src, run| stage(file, src, BASE, run))
        .unwrap()
        .pending
        .unwrap()
        .remote;
    let summary = f
        .with_runner(|file, _, run| compare_files(file, BASE, None, run))
        .unwrap();
    assert_eq!(summary.added.examples, ["added"]);
    assert_eq!(summary.changed.examples, ["changed"]);
    assert_eq!(summary.removed.examples, ["removed"]);
    f.with_runner(|file, _, run| keep(file, BASE, &candidate, run))
        .unwrap();
    assert_eq!(f.purges, 0);
    assert!(f.folders.contains_key(BASE));
    assert_eq!(
        f.with_runner(|file, src, run| backup_target(file, src, BASE, run))
            .unwrap(),
        candidate,
    );
    f.verify = false;
    assert!(f
        .with_runner(|file, _, run| remove_retained(file, BASE, "original", run))
        .is_err());
    assert!(f.folders.contains_key(BASE));
    f.verify = true;
    f.with_runner(|file, _, run| remove_retained(file, BASE, "original", run))
        .unwrap();
    assert_eq!(f.purges, 1);
    assert!(!f.folders.contains_key(BASE));
    assert!(f.folders.contains_key(&candidate));
}

#[test]
fn scheduled_checkpoints_stop_at_the_saved_cap_without_purging() {
    let mut f = Fixture::new("schedule-cap");
    let schedule = f.dir.join("schedule.json");
    checkpoint_schedule::configure(
        &schedule,
        &f.journal,
        ScheduleInput {
            source: f.source.clone(),
            remote: BASE.into(),
            enabled: true,
            interval_days: 1,
            max_saved: 2,
        },
        0,
    )
    .unwrap();
    assert!(!f
        .with_runner(|journal, _, run| checkpoint_schedule::tick(&schedule, journal, DAY - 1, run))
        .unwrap());
    assert!(f
        .with_runner(|journal, _, run| checkpoint_schedule::tick(&schedule, journal, DAY, run))
        .unwrap());
    assert_eq!(
        checkpoint_schedule::view(&schedule, BASE)
            .unwrap()
            .unwrap()
            .outcome,
        ScheduleOutcome::Completed
    );
    assert!(f
        .with_runner(|journal, _, run| checkpoint_schedule::tick(&schedule, journal, 2 * DAY, run))
        .unwrap());
    assert_eq!(
        checkpoint_schedule::view(&schedule, BASE)
            .unwrap()
            .unwrap()
            .outcome,
        ScheduleOutcome::Limit
    );
    assert!(checkpoint_schedule::require_room(&schedule, &f.journal, BASE).is_err());
    assert_eq!(f.folders.len(), 2);
    assert_eq!(f.purges, 0);
}

#[test]
fn a_scheduled_run_leaves_a_manually_staged_backup_for_review() {
    let mut f = Fixture::new("schedule-review");
    let schedule = f.dir.join("schedule.json");
    checkpoint_schedule::configure(
        &schedule,
        &f.journal,
        ScheduleInput {
            source: f.source.clone(),
            remote: BASE.into(),
            enabled: true,
            interval_days: 1,
            max_saved: 3,
        },
        0,
    )
    .unwrap();
    f.with_runner(|journal, src, run| stage(journal, src, BASE, run))
        .unwrap();
    f.with_runner(|journal, _, run| checkpoint_schedule::tick(&schedule, journal, DAY, run))
        .unwrap();
    assert_eq!(
        checkpoint_schedule::view(&schedule, BASE)
            .unwrap()
            .unwrap()
            .outcome,
        ScheduleOutcome::Review
    );
    assert!(status(&f.journal, BASE).unwrap().unwrap().pending.is_some());
    assert_eq!(f.purges, 0);
}
