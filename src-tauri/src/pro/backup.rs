use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs,
    io::{BufRead, BufReader, Write},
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

pub(super) fn drive_filters<'a>(source: &str) -> impl Iterator<Item = &'a str> {
    const EXCLUDES: &[&str] = &[
        "/System Volume Information/**",
        "/$RECYCLE.BIN/**",
        "/Recovery/**",
        "/WindowsApps/**",
        "/WpSystem/**",
        "/DeliveryOptimization/**",
        "/pagefile.sys",
        "/swapfile.sys",
        "/hiberfil.sys",
        "/DumpStack.log.tmp",
        "/DumpStack.log",
        "/bootTel.dat",
        "/SmartAudioSaveDir/SmartAudio/S-1-5-*/**",
        "/Huawei Share/TransferStation/S-1-5-*/**",
        "**/.keys/**",
    ];
    let bytes = source.as_bytes();
    let drive_root = matches!(bytes, [letter, b':', b'/' | b'\\'] if letter.is_ascii_alphabetic());
    let paths: &[&'a str] = if drive_root { EXCLUDES } else { &[] };
    paths.iter().flat_map(|path| ["--exclude", *path])
}

pub(super) fn replace_json(file: &Path, value: &impl Serialize) -> Result<(), String> {
    let bytes = serde_json::to_vec(value).map_err(|err| err.to_string())?;
    let temp = file.with_extension("tmp");
    let write = || {
        let mut output = fs::File::create(&temp)?;
        output.write_all(&bytes)?;
        output.sync_all()?;
        drop(output);
        fs::rename(&temp, file)
    };
    write().map_err(|err| format!("Could not save backup data: {err}"))
}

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
    preserve_links: bool,
    on_line: impl FnMut(&str),
) -> Result<BackupResult, String> {
    if source.trim().is_empty() || remote.trim().is_empty() {
        return Err("source and remote are required".into());
    }
    let ts = chrono::Local::now().format("%Y-%m-%d_%H%M%S");
    let archive_path = format!("_archive/{ts}");
    let archive = format!("{}/{archive_path}", remote.trim_end_matches('/'));
    let exclude = format!("/{archive_path}/**");
    let mut command = Command::new("rclone");
    command
        .arg("copy")
        .arg(source)
        .arg(remote)
        .arg("--backup-dir")
        .arg(&archive)
        // rclone requires an exclusion when its archive is inside the destination.
        .arg("--exclude")
        .arg(&exclude);
    if preserve_links || drive_filters(source).next().is_some() {
        command.arg("--links");
    }
    command.args(drive_filters(source));
    stream_rclone(&mut command, on_line)
}

pub(super) fn stream_rclone(
    command: &mut Command,
    mut on_line: impl FnMut(&str),
) -> Result<BackupResult, String> {
    let mut child = crate::util::hidden(command)
        .args(["--stats-one-line", "--stats=3s", "--log-level", "INFO"])
        .stdin(Stdio::null())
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

    #[test]
    fn regular_copy_archives_replacements_and_preserves_local_deletions() {
        if !check().found {
            return;
        }
        let dir = std::env::temp_dir().join(format!("cairn-backup-copy-{}", std::process::id()));
        let source = dir.join("source");
        let dest = dir.join("destination");
        std::fs::create_dir_all(source.join("_archive")).unwrap();
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(source.join("_archive").join("notes.txt"), "source notes").unwrap();
        std::fs::write(source.join("edited.txt"), "new").unwrap();
        std::fs::write(dest.join("edited.txt"), "previous version").unwrap();
        std::fs::write(dest.join("deleted-locally.txt"), "kept").unwrap();

        let result = run(
            source.to_str().unwrap(),
            dest.to_str().unwrap(),
            true,
            |_| {},
        )
        .unwrap();
        assert!(result.ok, "{}", result.log);
        assert_eq!(
            std::fs::read_to_string(dest.join("edited.txt")).unwrap(),
            "new"
        );
        assert!(dest.join("_archive").join("notes.txt").is_file());
        assert!(dest.join("deleted-locally.txt").is_file());
        let archived = std::fs::read_dir(dest.join("_archive"))
            .unwrap()
            .flatten()
            .any(|entry| entry.path().join("edited.txt").is_file());
        assert!(archived);
        let _ = std::fs::remove_dir_all(dir);
    }
}
