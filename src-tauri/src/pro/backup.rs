use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    io::{BufRead, BufReader},
    path::Path,
    process::{Command, Stdio},
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupCheck {
    pub found: bool,
    pub version: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupResult {
    pub ok: bool,
    pub log: String,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct BackupRecord {
    pub at: u64,
    pub source: String,
    pub remote: String,
    pub ok: bool,
    /// Last lines of rclone output — enough to see what was copied or why it failed.
    pub tail: String,
}

const HISTORY_KEEP: usize = 10;
const TAIL_KEEP: usize = 40;

pub fn check() -> BackupCheck {
    match crate::util::hidden(&mut Command::new("rclone"))
        .arg("version")
        .output()
    {
        Ok(o) if o.status.success() => {
            let first = String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            BackupCheck {
                found: true,
                version: Some(first),
            }
        }
        _ => BackupCheck {
            found: false,
            version: None,
        },
    }
}

/// Configured rclone remotes ("gdrive:", "od:"…) — the UI lists these as
/// the provider picker; `rclone config` is how more get added.
pub fn remotes() -> Vec<String> {
    crate::util::hidden(&mut Command::new("rclone"))
        .arg("listremotes")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// One-way `rclone copy` — never a mirror, never a delete. `--backup-dir`
/// moves files the copy would overwrite into a dated archive on the remote,
/// so every previous version stays recoverable.
///
/// rclone writes its log to stderr; we stream each line to `on_line` (live
/// progress events for the UI) and keep the tail for the run record.
pub fn run(
    source: &str,
    remote: &str,
    mut on_line: impl FnMut(&str),
) -> Result<BackupResult, String> {
    if source.trim().is_empty() || remote.trim().is_empty() {
        return Err("source and remote are required".into());
    }
    let ts = chrono::Local::now().format("%Y-%m-%d_%H%M%S");
    let archive = format!("{}/_archive/{}", remote.trim_end_matches('/'), ts);
    let mut child = crate::util::hidden(&mut Command::new("rclone"))
        .arg("copy")
        .arg(source)
        .arg(remote)
        .arg("--backup-dir")
        .arg(&archive)
        .args(["--stats-one-line", "--stats=3s", "--log-level", "INFO"])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to run rclone: {e}"))?;

    let mut tail: VecDeque<String> = VecDeque::with_capacity(TAIL_KEEP + 1);
    if let Some(stderr) = child.stderr.take() {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if tail.len() == TAIL_KEEP {
                tail.pop_front();
            }
            tail.push_back(line.clone());
            on_line(&line);
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    Ok(BackupResult {
        ok: status.success(),
        log: tail.into_iter().collect::<Vec<_>>().join("\n"),
    })
}

pub fn load_history(file: &Path) -> Vec<BackupRecord> {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|json| serde_json::from_str::<Vec<BackupRecord>>(&json).ok())
        .unwrap_or_default()
}

pub fn append_history(file: &Path, record: BackupRecord) {
    let mut history = load_history(file);
    history.insert(0, record);
    history.truncate(HISTORY_KEEP);
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(&history) {
        let _ = std::fs::write(file, json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_keeps_most_recent_runs() {
        let dir = std::env::temp_dir().join(format!("cairn-backup-test-{}", std::process::id()));
        let file = dir.join("history.json");
        let _ = std::fs::remove_dir_all(&dir);
        for i in 0..15 {
            append_history(
                &file,
                BackupRecord {
                    at: i,
                    source: "C:/src".into(),
                    remote: "gdrive:cairn".into(),
                    ok: i % 2 == 0,
                    tail: format!("line {i}"),
                },
            );
        }
        let history = load_history(&file);
        assert_eq!(history.len(), HISTORY_KEEP);
        assert_eq!(history[0].at, 14);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
