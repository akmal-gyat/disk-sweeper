use chrono::{DateTime, Local};
use jwalk::WalkDir;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const DEV_ARTIFACT_NAMES: &[&str] = &[
    "node_modules",
    "target",
    "__pycache__",
    ".venv",
    "venv",
    ".next",
    "dist",
    "build",
    ".gradle",
];

#[derive(Debug, Clone)]
pub struct FolderItem {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub file_count: u64,
    pub is_dir: bool,
}

#[derive(Debug, Clone)]
pub struct DevArtifact {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<DateTime<Local>>,
}

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub path: PathBuf,
    pub size: u64,
}

#[derive(Debug, Clone, Default)]
struct DirAcc {
    size: u64,
    file_count: u64,
    modified: Option<SystemTime>,
}

pub struct ScanResult {
    pub root: PathBuf,
    pub total_size: u64,
    pub total_files: u64,
    pub errors: usize,
    dir_stats: HashMap<PathBuf, DirAcc>,
    children_dirs: HashMap<PathBuf, HashSet<PathBuf>>,
    children_files: HashMap<PathBuf, Vec<FolderItem>>,
    pub dev_artifacts: Vec<DevArtifact>,
    pub file_entries: Vec<FileEntry>,
}

impl ScanResult {
    /// Returns direct children (both directories and files) of `dir`, sorted by size descending.
    pub fn get_children(&self, dir: &Path) -> Vec<FolderItem> {
        let mut items = Vec::new();

        if let Some(subdirs) = self.children_dirs.get(dir) {
            for sub in subdirs {
                let stats = self.dir_stats.get(sub).cloned().unwrap_or_default();
                let name = sub
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| sub.display().to_string());
                items.push(FolderItem {
                    name,
                    path: sub.clone(),
                    size: stats.size,
                    file_count: stats.file_count,
                    is_dir: true,
                });
            }
        }

        if let Some(files) = self.children_files.get(dir) {
            items.extend(files.iter().cloned());
        }

        items.sort_by(|a, b| b.size.cmp(&a.size));
        items
    }

    pub fn dir_size(&self, dir: &Path) -> u64 {
        self.dir_stats.get(dir).map(|s| s.size).unwrap_or(0)
    }
}

pub fn scan_directory(root: &Path) -> ScanResult {
    let canonical_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut dir_stats: HashMap<PathBuf, DirAcc> = HashMap::new();
    let mut children_dirs: HashMap<PathBuf, HashSet<PathBuf>> = HashMap::new();
    let mut children_files: HashMap<PathBuf, Vec<FolderItem>> = HashMap::new();
    let mut artifact_roots: HashSet<PathBuf> = HashSet::new();
    let mut file_entries: Vec<FileEntry> = Vec::new();
    let mut total_size: u64 = 0;
    let mut total_files: u64 = 0;
    let mut errors: usize = 0;

    let walker = WalkDir::new(&canonical_root)
        .skip_hidden(false)
        .follow_links(false);

    for entry_res in walker {
        let entry = match entry_res {
            Ok(e) => e,
            Err(_) => {
                errors += 1;
                continue;
            }
        };

        let path = entry.path();
        if path == canonical_root {
            continue;
        }

        let file_type = entry.file_type();

        if file_type.is_dir() {
            if let Some(parent) = path.parent() {
                children_dirs
                    .entry(parent.to_path_buf())
                    .or_default()
                    .insert(path.clone());
            }

            let acc = dir_stats.entry(path.clone()).or_default();
            if acc.modified.is_none() {
                if let Ok(meta) = entry.metadata() {
                    acc.modified = meta.modified().ok();
                }
            }

            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if DEV_ARTIFACT_NAMES.contains(&name) {
                    // Only record top-level dev artifact (skip nested ones like node_modules inside node_modules)
                    let has_artifact_ancestor = path
                        .ancestors()
                        .skip(1)
                        .any(|anc| artifact_roots.contains(anc));
                    if !has_artifact_ancestor {
                        artifact_roots.insert(path);
                    }
                }
            }
        } else if file_type.is_file() {
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => {
                    errors += 1;
                    continue;
                }
            };

            let size = meta.len();
            total_size += size;
            total_files += 1;

            file_entries.push(FileEntry {
                path: path.clone(),
                size,
            });

            if let Some(parent) = path.parent() {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                children_files
                    .entry(parent.to_path_buf())
                    .or_default()
                    .push(FolderItem {
                        name,
                        path: path.clone(),
                        size,
                        file_count: 1,
                        is_dir: false,
                    });
            }

            // Aggregate size and file_count up to canonical_root
            let mut current = path.parent();
            while let Some(dir) = current {
                let acc = dir_stats.entry(dir.to_path_buf()).or_default();
                acc.size += size;
                acc.file_count += 1;
                if dir == canonical_root {
                    break;
                }
                current = dir.parent();
            }
        }
    }

    let mut dev_artifacts: Vec<DevArtifact> = artifact_roots
        .into_iter()
        .map(|path| {
            let stats = dir_stats.get(&path).cloned().unwrap_or_default();
            let modified = stats.modified.map(DateTime::<Local>::from);
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            DevArtifact {
                name,
                path,
                size: stats.size,
                modified,
            }
        })
        .collect();

    dev_artifacts.sort_by(|a, b| b.size.cmp(&a.size));

    ScanResult {
        root: canonical_root,
        total_size,
        total_files,
        errors,
        dir_stats,
        children_dirs,
        children_files,
        dev_artifacts,
        file_entries,
    }
}
