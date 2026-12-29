use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteMode {
    Trash,
    Permanent,
}

#[derive(Debug, Default)]
pub struct DeleteResult {
    pub deleted: Vec<PathBuf>,
    pub failed: Vec<(PathBuf, String)>,
    pub freed_bytes: u64,
}

pub fn delete_items(items: &[(PathBuf, u64)], mode: DeleteMode, dry_run: bool) -> DeleteResult {
    let mut result = DeleteResult::default();

    for (path, size) in items {
        if dry_run {
            result.deleted.push(path.clone());
            result.freed_bytes += *size;
            continue;
        }

        let op = match mode {
            DeleteMode::Trash => trash::delete(path).map_err(|e| e.to_string()),
            DeleteMode::Permanent => {
                if path.is_dir() {
                    fs::remove_dir_all(path).map_err(|e| e.to_string())
                } else {
                    fs::remove_file(path).map_err(|e| e.to_string())
                }
            }
        };

        match op {
            Ok(()) => {
                result.deleted.push(path.clone());
                result.freed_bytes += *size;
            }
            Err(err) => {
                result.failed.push((path.clone(), err));
            }
        }
    }

    result
}
