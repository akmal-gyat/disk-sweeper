use crate::scanner::FileEntry;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

pub const MIN_STALE_FILE_BYTES: u64 = 10 * 1024 * 1024; // 10 MB

const SAFETY_EXCLUDED_DIRS: &[&str] = &[
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "appdata",
    ".git",
    "node_modules",
    "target",
    "vsbuildtools",
    "rust",
];

#[derive(Debug, Clone)]
pub struct StaleFile {
    pub path: PathBuf,
    pub size: u64,
    pub days_unused: u64,
}

fn is_in_excluded_dir(path: &Path) -> bool {
    for comp in path.components() {
        if let Component::Normal(name) = comp {
            if let Some(s) = name.to_str() {
                let lower = s.to_ascii_lowercase();
                if SAFETY_EXCLUDED_DIRS.contains(&lower.as_str()) {
                    return true;
                }
            }
        }
    }
    false
}

/// Finds regular files >= 10 MB outside system/toolchain directories,
/// computing `days_unused` from `max(accessed, modified)` against `SystemTime::now()`.
/// Sorted by file size descending.
pub fn find_stale_files(files: &[FileEntry]) -> Vec<StaleFile> {
    let now = SystemTime::now();
    let mut results = Vec::new();

    for entry in files {
        if entry.size < MIN_STALE_FILE_BYTES || is_in_excluded_dir(&entry.path) {
            continue;
        }

        let meta = match std::fs::metadata(&entry.path) {
            Ok(m) if m.is_file() => m,
            _ => continue,
        };

        let accessed = meta.accessed().ok();
        let modified = meta.modified().ok();
        let last_used = match (accessed, modified) {
            (Some(a), Some(m)) => a.max(m),
            (Some(a), None) => a,
            (None, Some(m)) => m,
            (None, None) => continue,
        };

        let days_unused = now
            .duration_since(last_used)
            .map(|d| d.as_secs() / 86_400)
            .unwrap_or(0);

        results.push(StaleFile {
            path: entry.path.clone(),
            size: entry.size,
            days_unused,
        });
    }

    results.sort_by(|a, b| b.size.cmp(&a.size));
    results
}
