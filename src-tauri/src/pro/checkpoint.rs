use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::ErrorKind,
    path::Path,
    process::{Command, Stdio},
};

const GENERATION: &str = ".cairn-checkpoint-";
const STAMP: &str = "%Y-%m-%d_%H%M%S_%9f";
pub(super) const SAFE_DRIVE: &[&str] =
    &["--drive-skip-shortcuts=true", "--drive-trashed-only=false"];
pub(super) const JOURNAL: &str = "cairn-checkpoints.json";
pub(super) type Run<'a> = dyn FnMut(&[&str], bool) -> Result<Vec<u8>, String> + 'a;

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checkpoint {
    base: String,
    source: String,
    active: Folder,
    pub(super) pending: Option<Pending>,
    #[serde(default)]
    retained: Vec<Folder>,
}

impl Checkpoint {
    pub(super) fn saved_count(&self) -> usize {
        1 + self.retained.len()
    }

    pub(super) fn check_source(&self, source: &str) -> Result<(), String> {
        same_source(&self.source, source)
    }
}

#[derive(Clone, Deserialize, Serialize)]
struct Folder {
    remote: String,
    id: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Pending {
    pub(super) remote: String,
    folder_id: Option<String>,
    pub(super) phase: Phase,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(super) enum Phase {
    Uploading,
    Ready,
    Removing,
}

fn load(file: &Path) -> Result<Vec<Checkpoint>, String> {
    match fs::read(file) {
        Ok(bytes) => {
            let entries: Vec<Checkpoint> =
                serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            for entry in &entries {
                if parse_target(&entry.base).is_err()
                    || entry.base.contains(GENERATION)
                    || !valid_id(&entry.active.id)
                    || (entry.active.remote != entry.base
                        && !is_generation(&entry.base, &entry.active.remote))
                    || entry.retained.iter().any(|folder| {
                        !valid_id(&folder.id)
                            || folder.id == entry.active.id
                            || folder.remote == entry.active.remote
                            || (folder.remote != entry.base
                                && !is_generation(&entry.base, &folder.remote))
                    })
                    || entry.pending.as_ref().is_some_and(|pending| {
                        !is_generation(&entry.base, &pending.remote)
                            || pending.remote == entry.active.remote
                            || match &pending.folder_id {
                                Some(id) => !valid_id(id) || id == &entry.active.id,
                                None => pending.phase != Phase::Uploading,
                            }
                    })
                {
                    return Err("Invalid checkpoint journal. Cloud cleanup is disabled.".into());
                }
            }
            Ok(entries)
        }
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(err) => Err(format!("Could not read checkpoint journal: {err}")),
    }
}

fn save(file: &Path, entries: &[Checkpoint]) -> Result<(), String> {
    super::backup::replace_json(file, &entries)
}

fn is_generation(base: &str, remote: &str) -> bool {
    remote
        .strip_prefix(base)
        .and_then(|suffix| suffix.strip_prefix(GENERATION))
        .is_some_and(|stamp| chrono::NaiveDateTime::parse_from_str(stamp, STAMP).is_ok())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

pub(super) fn normalize_target(remote: &str) -> String {
    match remote.trim().split_once(':') {
        Some((name, path)) => format!("{name}:{}", path.trim_matches('/')),
        None => remote.trim().into(),
    }
}

pub(super) fn parse_target(remote: &str) -> Result<(&str, &str), String> {
    remote
        .split_once(':')
        .filter(|(name, path)| {
            !name.is_empty()
                && !name.starts_with('-')
                && name
                    .chars()
                    .all(|c| c.is_alphanumeric() || " _.-".contains(c))
                && !path.contains(['\\', ':'])
                && !path.chars().any(char::is_control)
                && path
                    .split('/')
                    .all(|part| !part.trim().is_empty() && !matches!(part.trim(), "." | ".."))
        })
        .ok_or_else(|| "Choose a named Google Drive remote and a dedicated backup folder.".into())
}

pub(super) fn require_drive(remote: &str, run: &mut Run<'_>) -> Result<(), String> {
    let (name, _) = parse_target(remote)?;
    let remotes = run(
        &["listremotes", "--type", "drive", "--exact", "--name", name],
        false,
    )?;
    if String::from_utf8_lossy(&remotes)
        .lines()
        .any(|line| line == format!("{name}:"))
    {
        Ok(())
    } else {
        Err(
            "Backup checkpoints require a Google Drive remote configured directly in rclone."
                .into(),
        )
    }
}

#[derive(Deserialize)]
struct DriveFolder {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "ID", default)]
    id: String,
}

// Google Drive allows duplicate directory names. Resolve each component and
// refuse ambiguous paths before giving rclone a path for a write.
fn folder_id(remote: &str, run: &mut Run<'_>) -> Result<Option<String>, String> {
    let (name, path) = parse_target(remote)?;
    let mut parent = format!("{name}:");
    let mut id = None;
    for part in path.split('/') {
        let mut args = vec![
            "lsjson",
            &parent,
            "--dirs-only",
            "--no-modtime",
            "--no-mimetype",
        ];
        args.extend_from_slice(SAFE_DRIVE);
        let entries: Vec<DriveFolder> =
            serde_json::from_slice(&run(&args, false)?).map_err(|e| e.to_string())?;
        let mut matches = entries.into_iter().filter(|folder| folder.name == part);
        let Some(folder) = matches.next() else {
            return Ok(None);
        };
        if matches.next().is_some() || !valid_id(&folder.id) {
            return Err(format!("Google Drive folder is ambiguous: {parent}{part}"));
        }
        id = Some(folder.id);
        parent.push_str(part);
        parent.push('/');
    }
    Ok(id)
}

fn require_id(remote: &str, expected: &str, run: &mut Run<'_>) -> Result<(), String> {
    if folder_id(remote, run)?.as_deref() == Some(expected) {
        Ok(())
    } else {
        Err(format!("Cloud folder changed or is missing: {remote}"))
    }
}

pub(super) fn source_dir(source: &str) -> Result<std::path::PathBuf, String> {
    let dir = Path::new(source);
    if !dir.is_absolute() || !dir.is_dir() {
        return Err("Choose an existing, absolute local folder for the checkpoint.".into());
    }
    dir.canonicalize()
        .map_err(|e| format!("Could not open the local source: {e}"))
}

fn same_source(saved: &str, selected: &str) -> Result<(), String> {
    if source_dir(saved)? == source_dir(selected)? {
        Ok(())
    } else {
        Err(format!(
            "This checkpoint belongs to the local folder {saved}."
        ))
    }
}

fn overlaps(left: &str, right: &str) -> bool {
    left == right
        || left
            .strip_prefix(right)
            .is_some_and(|tail| right.ends_with(':') || tail.starts_with('/'))
        || right
            .strip_prefix(left)
            .is_some_and(|tail| left.ends_with(':') || tail.starts_with('/'))
}

fn require_files(source: &str, run: &mut Run<'_>) -> Result<(), String> {
    #[derive(Deserialize)]
    struct Size {
        count: u64,
    }
    source_dir(source)?;
    let mut args = vec!["size", source, "--json", "--links"];
    args.extend(super::backup::drive_filters(source));
    let size: Size = serde_json::from_slice(&run(&args, false)?).map_err(|e| e.to_string())?;
    if size.count > 0 {
        Ok(())
    } else {
        Err("The local source contains no files. Check that the correct drive is connected.".into())
    }
}

fn verify(source: &str, replacement: &str, one_way: bool, run: &mut Run<'_>) -> Result<(), String> {
    require_files(source, run)?;
    let mut args = vec!["check", source, replacement, "--links"];
    if one_way {
        args.push("--one-way");
    }
    args.extend(super::backup::drive_filters(source));
    args.extend_from_slice(SAFE_DRIVE);
    run(&args, true).map_err(|err| format!("Checkpoint verification failed. {err}"))?;
    Ok(())
}

pub(super) fn status(file: &Path, remote: &str) -> Result<Option<Checkpoint>, String> {
    let base = normalize_target(remote);
    Ok(load(file)?.into_iter().find(|entry| entry.base == base))
}

pub(super) fn backup_target(
    file: &Path,
    source: &str,
    remote: &str,
    run: &mut Run<'_>,
) -> Result<String, String> {
    let base = normalize_target(remote);
    let entries = load(file)?;
    if let Some(entry) = entries.iter().find(|entry| entry.base == base) {
        same_source(&entry.source, source)?;
        if entry.pending.is_some() {
            return Err(
                "Finish the backup checkpoint before running another backup to this folder.".into(),
            );
        }
        require_drive(&entry.active.remote, run)?;
        require_id(&entry.active.remote, &entry.active.id, run)?;
        return Ok(entry.active.remote.clone());
    }
    if entries.iter().any(|entry| {
        overlaps(&entry.base, &base)
            || overlaps(&entry.active.remote, &base)
            || entry
                .pending
                .as_ref()
                .is_some_and(|pending| overlaps(&pending.remote, &base))
            || entry
                .retained
                .iter()
                .any(|folder| overlaps(&folder.remote, &base))
    }) {
        return Err("Use the original backup settings for this checkpoint destination.".into());
    }
    Ok(remote.into())
}

pub(super) fn stage(
    file: &Path,
    source: &str,
    remote: &str,
    run: &mut Run<'_>,
) -> Result<Checkpoint, String> {
    let base = normalize_target(remote);
    require_drive(&base, run)?;
    require_files(source, run)?;
    let mut entries = load(file)?;
    let index = match entries.iter().position(|entry| entry.base == base) {
        Some(index) => index,
        None => {
            if base.contains(GENERATION) || entries.iter().any(|entry| overlaps(&entry.base, &base))
            {
                return Err("Choose a dedicated folder outside other backup destinations.".into());
            }
            let id = folder_id(&base, run)?.ok_or_else(|| {
                "No previous backup folder exists. Run a regular backup first.".to_string()
            })?;
            entries.push(Checkpoint {
                source: source.into(),
                base: base.clone(),
                active: Folder {
                    remote: base.clone(),
                    id,
                },
                pending: None,
                retained: Vec::new(),
            });
            entries.len() - 1
        }
    };
    let mut entry = entries[index].clone();
    same_source(&entry.source, source)?;
    require_id(&entry.active.remote, &entry.active.id, run)?;
    let mut candidate = match entry.pending.take() {
        Some(saved) => saved,
        None => {
            let stamp = chrono::Local::now().format(STAMP);
            let remote = format!("{base}{GENERATION}{stamp}");
            if folder_id(&remote, run)?.is_some() {
                return Err("The dated folder already exists. Start the checkpoint again.".into());
            }
            Pending {
                remote,
                folder_id: None,
                phase: Phase::Uploading,
            }
        }
    };
    candidate.phase = Phase::Uploading;
    entry.pending = Some(candidate.clone());
    entries[index] = entry.clone();
    save(file, &entries)?;

    if let Some(id) = &candidate.folder_id {
        require_id(&candidate.remote, id, run)?;
    } else {
        let mut args = vec![
            "mkdir",
            &candidate.remote,
            "--dry-run=false",
            "--interactive=false",
        ];
        args.extend_from_slice(SAFE_DRIVE);
        run(&args, false)?;
        let id = folder_id(&candidate.remote, run)?
            .filter(|id| id != &entry.active.id)
            .ok_or_else(|| "Could not identify the new checkpoint folder.".to_string())?;
        candidate.folder_id = Some(id);
        entry.pending = Some(candidate.clone());
        entries[index] = entry.clone();
        save(file, &entries)?;
    }

    // Sync is confined to the new folder, so a retry can remove files
    // left over from an interrupted attempt. The previous backup stays frozen.
    let mut args = vec![
        "sync",
        &entry.source,
        &candidate.remote,
        "--checksum",
        "--links",
        "--create-empty-src-dirs",
        "--delete-after",
        "--drive-use-trash=true",
        "--delete-excluded=false",
        "--dry-run=false",
        "--interactive=false",
    ];
    args.extend(super::backup::drive_filters(&entry.source));
    args.extend_from_slice(SAFE_DRIVE);
    run(&args, true)?;
    verify(&entry.source, &candidate.remote, false, run)?;
    require_id(
        &candidate.remote,
        candidate.folder_id.as_deref().unwrap(),
        run,
    )?;
    candidate.phase = Phase::Ready;
    entry.pending = Some(candidate);
    entries[index] = entry.clone();
    save(file, &entries)?;
    Ok(entry)
}

pub(super) fn approve(
    file: &Path,
    remote: &str,
    candidate_remote: &str,
    run: &mut Run<'_>,
) -> Result<Checkpoint, String> {
    finish(file, remote, candidate_remote, false, run)
}

pub(super) fn keep(
    file: &Path,
    remote: &str,
    candidate_remote: &str,
    run: &mut Run<'_>,
) -> Result<Checkpoint, String> {
    finish(file, remote, candidate_remote, true, run)
}

fn finish(
    file: &Path,
    remote: &str,
    candidate_remote: &str,
    keep_previous: bool,
    run: &mut Run<'_>,
) -> Result<Checkpoint, String> {
    let base = normalize_target(remote);
    let mut entries = load(file)?;
    let index = entries
        .iter()
        .position(|entry| entry.base == base)
        .ok_or_else(|| "No checkpoint is awaiting approval.".to_string())?;
    let mut entry = entries[index].clone();
    let mut candidate = entry
        .pending
        .take()
        .filter(|pending| pending.remote == candidate_remote && pending.phase != Phase::Uploading)
        .ok_or_else(|| "Verify this replacement backup before approving cleanup.".to_string())?;
    let id = candidate
        .folder_id
        .clone()
        .ok_or_else(|| "Replacement folder is missing.".to_string())?;
    require_drive(&candidate.remote, run)?;
    require_id(&candidate.remote, &id, run)?;
    let old_id = folder_id(&entry.active.remote, run)?;
    if keep_previous || old_id.is_some() || candidate.phase != Phase::Removing {
        if old_id.as_deref() != Some(entry.active.id.as_str()) {
            return Err("The previous cloud folder changed. Cleanup stopped.".into());
        }
        if keep_previous {
            entry.retained.insert(0, entry.active.clone());
        } else {
            verify(&entry.source, &candidate.remote, false, run)?;
            require_id(&candidate.remote, &id, run)?;
            candidate.phase = Phase::Removing;
            entry.pending = Some(candidate.clone());
            entries[index] = entry.clone();
            save(file, &entries)?;
            purge(&entry.active, run)?;
        }
    }
    entry.active = Folder {
        remote: candidate.remote,
        id,
    };
    entry.pending = None;
    entries[index] = entry.clone();
    save(file, &entries)?;
    Ok(entry)
}

fn purge(folder: &Folder, run: &mut Run<'_>) -> Result<(), String> {
    require_id(&folder.remote, &folder.id, run)?;
    let mut args = vec![
        "purge",
        &folder.remote,
        "--drive-use-trash=false",
        "--dry-run=false",
        "--interactive=false",
    ];
    args.extend_from_slice(SAFE_DRIVE);
    run(&args, true)?;
    if folder_id(&folder.remote, run)?.is_some() {
        return Err("The previous folder is still present. Cleanup was not completed.".into());
    }
    Ok(())
}

pub(super) fn remove_retained(
    file: &Path,
    remote: &str,
    retained_id: &str,
    run: &mut Run<'_>,
) -> Result<Checkpoint, String> {
    let base = normalize_target(remote);
    let mut entries = load(file)?;
    let entry = entries
        .iter_mut()
        .find(|entry| entry.base == base)
        .ok_or_else(|| "No checkpoint exists for this destination.".to_string())?;
    if entry.pending.is_some() {
        return Err("Finish the pending checkpoint before removing a retained backup.".into());
    }
    let index = entry
        .retained
        .iter()
        .position(|folder| folder.id == retained_id)
        .ok_or_else(|| "That retained backup was not found.".to_string())?;
    let retained = &entry.retained[index];
    require_drive(&entry.active.remote, run)?;
    require_id(&entry.active.remote, &entry.active.id, run)?;
    if folder_id(&retained.remote, run)?.is_some() {
        verify(&entry.source, &entry.active.remote, true, run)?;
        require_id(&entry.active.remote, &entry.active.id, run)?;
        purge(retained, run)?;
    }
    entry.retained.remove(index);
    let result = entry.clone();
    save(file, &entries)?;
    Ok(result)
}

pub(super) fn compare_files(
    file: &Path,
    remote: &str,
    previous: Option<&str>,
    run: &mut Run<'_>,
) -> Result<super::checkpoint_diff::FileChanges, String> {
    let entry = status(file, remote)?.ok_or_else(|| "No checkpoint to compare.".to_string())?;
    let (old, replacement) = match previous {
        Some(id) => {
            let old = entry
                .retained
                .iter()
                .find(|folder| folder.id == id)
                .ok_or_else(|| "That retained backup was not found.".to_string())?;
            (old, entry.active.clone())
        }
        None => {
            let candidate = entry
                .pending
                .filter(|pending| pending.phase != Phase::Uploading)
                .and_then(|pending| {
                    pending.folder_id.map(|id| Folder {
                        remote: pending.remote,
                        id,
                    })
                })
                .ok_or_else(|| {
                    "Verify the replacement backup before comparing files.".to_string()
                })?;
            (&entry.active, candidate)
        }
    };
    require_drive(&replacement.remote, run)?;
    require_id(&old.remote, &old.id, run)?;
    require_id(&replacement.remote, &replacement.id, run)?;
    super::checkpoint_diff::compare(&old.remote, &replacement.remote, run)
}

pub(super) fn rclone(
    args: &[&str],
    stream: bool,
    on_line: impl FnMut(&str),
) -> Result<Vec<u8>, String> {
    let mut command = Command::new("rclone");
    command.args(args);
    if stream {
        let result = super::backup::stream_rclone(&mut command, on_line)?;
        return if result.ok {
            Ok(Vec::new())
        } else {
            Err(result.log)
        };
    }
    let output = crate::util::hidden(&mut command)
        .stdin(Stdio::null())
        .output()
        .map_err(|err| format!("Could not run rclone: {err}"))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(format!(
            "rclone {} failed. {}",
            args[0],
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}
