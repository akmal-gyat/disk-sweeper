use crate::scanner::FileEntry;
use rayon::prelude::*;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct DuplicateGroup {
    pub hash: String,
    pub size: u64,
    pub wasted_bytes: u64,
    pub files: Vec<PathBuf>,
}

fn hash_file_blake3(path: &Path) -> std::io::Result<String> {
    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut hasher = blake3::Hasher::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

/// 2-stage duplicate detection:
/// 1. Group files by identical byte size (filtering >= `min_size`).
/// 2. Compute BLAKE3 hashes in parallel using `rayon` for size-colliding files.
pub fn find_duplicates(files: &[FileEntry], min_size: u64) -> Vec<DuplicateGroup> {
    let mut size_groups: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for entry in files {
        if entry.size >= min_size {
            size_groups
                .entry(entry.size)
                .or_default()
                .push(entry.path.clone());
        }
    }

    let candidates: Vec<(u64, PathBuf)> = size_groups
        .into_iter()
        .filter(|(_, paths)| paths.len() > 1)
        .flat_map(|(size, paths)| paths.into_iter().map(move |p| (size, p)))
        .collect();

    let hashed: Vec<(u64, String, PathBuf)> = candidates
        .into_par_iter()
        .filter_map(|(size, path)| {
            hash_file_blake3(&path)
                .ok()
                .map(|hash| (size, hash, path))
        })
        .collect();

    let mut hash_groups: HashMap<(u64, String), Vec<PathBuf>> = HashMap::new();
    for (size, hash, path) in hashed {
        hash_groups.entry((size, hash)).or_default().push(path);
    }

    let mut groups: Vec<DuplicateGroup> = hash_groups
        .into_iter()
        .filter(|(_, paths)| paths.len() > 1)
        .map(|((size, hash), mut files)| {
            files.sort();
            let wasted_bytes = size.saturating_mul(files.len() as u64 - 1);
            DuplicateGroup {
                hash,
                size,
                wasted_bytes,
                files,
            }
        })
        .collect();

    groups.sort_by(|a, b| b.wasted_bytes.cmp(&a.wasted_bytes));
    groups
}
