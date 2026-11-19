use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::checkpoint::{Run, SAFE_DRIVE};

const EXAMPLE_LIMIT: usize = 25;
const ARCHIVE_VERSIONS: &str = "/_archive/????-??-??_??????/**";

#[derive(Default, Serialize)]
pub struct ChangeCount {
    pub(super) count: usize,
    pub(super) examples: Vec<String>,
}

impl ChangeCount {
    fn add(&mut self, path: String) {
        self.count += 1;
        if self.examples.len() < EXAMPLE_LIMIT {
            self.examples.push(path);
        }
    }
}

#[derive(Default, Serialize)]
pub struct FileChanges {
    pub(super) added: ChangeCount,
    pub(super) changed: ChangeCount,
    pub(super) removed: ChangeCount,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FileEntry {
    path: String,
    size: i64,
    mod_time: String,
    #[serde(default)]
    hashes: BTreeMap<String, String>,
}

impl FileEntry {
    fn differs(&self, other: &Self) -> bool {
        self.size != other.size
            || match (self.hashes.get("md5"), other.hashes.get("md5")) {
                (Some(left), Some(right)) => left != right,
                _ => self.mod_time != other.mod_time,
            }
    }
}

fn list(remote: &str, run: &mut Run<'_>) -> Result<BTreeMap<String, FileEntry>, String> {
    let mut args = vec![
        "lsjson",
        remote,
        "--recursive",
        "--files-only",
        "--hash",
        "--hash-type",
        "MD5",
        "--no-mimetype",
        "--exclude",
        ARCHIVE_VERSIONS,
        "--fast-list",
    ];
    args.extend_from_slice(SAFE_DRIVE);
    let files: Vec<FileEntry> =
        serde_json::from_slice(&run(&args, false)?).map_err(|err| err.to_string())?;
    let mut by_path = BTreeMap::new();
    for file in files {
        if by_path.insert(file.path.clone(), file).is_some() {
            return Err(format!(
                "Duplicate file paths prevent comparison in {remote}."
            ));
        }
    }
    Ok(by_path)
}

pub(super) fn compare(old: &str, new: &str, run: &mut Run<'_>) -> Result<FileChanges, String> {
    let mut before = list(old, run)?;
    let after = list(new, run)?;
    let mut changes = FileChanges::default();
    for (path, file) in after {
        match before.remove(&path) {
            None => changes.added.add(path),
            Some(old) if file.differs(&old) => changes.changed.add(path),
            Some(_) => {}
        }
    }
    for path in before.into_keys() {
        changes.removed.add(path);
    }
    Ok(changes)
}
