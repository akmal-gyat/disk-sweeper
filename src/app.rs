use crate::cleaner::{delete_items, DeleteMode};
use crate::duplicates::DuplicateGroup;
use crate::scanner::{DevArtifact, FolderItem, ScanResult};
use crate::stale::StaleFile;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use humansize::{format_size, DECIMAL};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    LargestFolders,
    DevArtifacts,
    DuplicateFiles,
    StaleFiles,
}

impl ActiveTab {
    pub fn next(self) -> Self {
        match self {
            Self::LargestFolders => Self::DevArtifacts,
            Self::DevArtifacts => Self::DuplicateFiles,
            Self::DuplicateFiles => Self::StaleFiles,
            Self::StaleFiles => Self::LargestFolders,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::LargestFolders => 0,
            Self::DevArtifacts => 1,
            Self::DuplicateFiles => 2,
            Self::StaleFiles => 3,
        }
    }
}

#[derive(Debug, Clone)]
pub enum DuplicateRow {
    GroupHeader {
        size: u64,
        count: usize,
        wasted_bytes: u64,
        hash_prefix: String,
    },
    FileItem {
        path: PathBuf,
        size: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfirmPopup {
    pub mode: DeleteMode,
    pub count: usize,
    pub total_bytes: u64,
}

pub struct App {
    pub scan: ScanResult,
    pub active_tab: ActiveTab,
    pub current_dir: PathBuf,
    pub folder_items: Vec<FolderItem>,
    pub folder_cursor: usize,

    pub dev_artifacts: Vec<DevArtifact>,
    pub artifact_cursor: usize,

    pub duplicate_groups: Vec<DuplicateGroup>,
    pub duplicate_rows: Vec<DuplicateRow>,
    pub duplicate_cursor: usize,

    pub all_stale_files: Vec<StaleFile>,
    pub stale_files: Vec<StaleFile>,
    pub stale_days: u64,
    pub stale_cursor: usize,

    pub selected: HashMap<PathBuf, u64>,
    pub popup: Option<ConfirmPopup>,
    pub status_message: String,
    pub should_quit: bool,
}

impl App {
    pub fn new(
        scan: ScanResult,
        duplicate_groups: Vec<DuplicateGroup>,
        all_stale_files: Vec<StaleFile>,
        stale_days: u64,
    ) -> Self {
        let current_dir = scan.root.clone();
        let folder_items = scan.get_children(&current_dir);
        let dev_artifacts = scan.dev_artifacts.clone();
        let duplicate_rows = Self::build_duplicate_rows(&duplicate_groups);
        let stale_files: Vec<StaleFile> = all_stale_files
            .iter()
            .filter(|f| f.days_unused >= stale_days)
            .cloned()
            .collect();

        let status_message = format!(
            "Scanned {} files ({}) | {} errors",
            scan.total_files,
            format_size(scan.total_size, DECIMAL),
            scan.errors
        );

        Self {
            scan,
            active_tab: ActiveTab::LargestFolders,
            current_dir,
            folder_items,
            folder_cursor: 0,
            dev_artifacts,
            artifact_cursor: 0,
            duplicate_groups,
            duplicate_rows,
            duplicate_cursor: 0,
            all_stale_files,
            stale_files,
            stale_days,
            stale_cursor: 0,
            selected: HashMap::new(),
            popup: None,
            status_message,
            should_quit: false,
        }
    }

    fn build_duplicate_rows(groups: &[DuplicateGroup]) -> Vec<DuplicateRow> {
        let mut rows = Vec::new();
        for g in groups {
            let prefix: String = g.hash.chars().take(12).collect();
            rows.push(DuplicateRow::GroupHeader {
                size: g.size,
                count: g.files.len(),
                wasted_bytes: g.wasted_bytes,
                hash_prefix: prefix,
            });
            for f in &g.files {
                rows.push(DuplicateRow::FileItem {
                    path: f.clone(),
                    size: g.size,
                });
            }
        }
        rows
    }

    pub fn current_list_len(&self) -> usize {
        match self.active_tab {
            ActiveTab::LargestFolders => self.folder_items.len(),
            ActiveTab::DevArtifacts => self.dev_artifacts.len(),
            ActiveTab::DuplicateFiles => self.duplicate_rows.len(),
            ActiveTab::StaleFiles => self.stale_files.len(),
        }
    }

    pub fn current_cursor(&self) -> usize {
        match self.active_tab {
            ActiveTab::LargestFolders => self.folder_cursor,
            ActiveTab::DevArtifacts => self.artifact_cursor,
            ActiveTab::DuplicateFiles => self.duplicate_cursor,
            ActiveTab::StaleFiles => self.stale_cursor,
        }
    }

    fn set_cursor(&mut self, val: usize) {
        match self.active_tab {
            ActiveTab::LargestFolders => self.folder_cursor = val,
            ActiveTab::DevArtifacts => self.artifact_cursor = val,
            ActiveTab::DuplicateFiles => self.duplicate_cursor = val,
            ActiveTab::StaleFiles => self.stale_cursor = val,
        }
    }

    pub fn selected_total_bytes(&self) -> u64 {
        self.selected.values().sum()
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        if let Some(popup) = self.popup {
            match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => {
                    self.execute_delete(popup.mode);
                    self.popup = None;
                }
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                    self.popup = None;
                    self.status_message = "Deletion cancelled.".to_string();
                }
                _ => {}
            }
            return;
        }

        match key.code {
            KeyCode::Char('q') => {
                self.should_quit = true;
            }
            KeyCode::Tab => {
                self.active_tab = self.active_tab.next();
            }
            KeyCode::Up | KeyCode::Char('k') => {
                let cur = self.current_cursor();
                if cur > 0 {
                    self.set_cursor(cur - 1);
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                let len = self.current_list_len();
                let cur = self.current_cursor();
                if cur + 1 < len {
                    self.set_cursor(cur + 1);
                }
            }
            KeyCode::Enter => {
                if self.active_tab == ActiveTab::LargestFolders {
                    if let Some(item) = self.folder_items.get(self.folder_cursor) {
                        if item.is_dir {
                            self.current_dir = item.path.clone();
                            self.folder_items = self.scan.get_children(&self.current_dir);
                            self.folder_cursor = 0;
                        }
                    }
                }
            }
            KeyCode::Backspace | KeyCode::Esc => {
                if self.active_tab == ActiveTab::LargestFolders
                    && self.current_dir != self.scan.root
                {
                    if let Some(parent) = self.current_dir.parent() {
                        self.current_dir = parent.to_path_buf();
                        self.folder_items = self.scan.get_children(&self.current_dir);
                        self.folder_cursor = 0;
                    }
                }
            }
            KeyCode::Char(' ') => {
                self.toggle_current_selection();
            }
            KeyCode::Char('t') if self.active_tab == ActiveTab::StaleFiles => {
                self.cycle_stale_days();
            }
            KeyCode::Char('o') => {
                self.open_current_in_explorer();
            }
            KeyCode::Char('a') => {
                self.toggle_select_all_current_tab();
            }
            KeyCode::Char('d') if !key.modifiers.contains(KeyModifiers::SHIFT) => {
                self.open_delete_popup(DeleteMode::Trash);
            }
            KeyCode::Char('D') => {
                self.open_delete_popup(DeleteMode::Permanent);
            }
            _ => {}
        }
    }

    fn toggle_current_selection(&mut self) {
        let target: Option<(PathBuf, u64)> = match self.active_tab {
            ActiveTab::LargestFolders => self
                .folder_items
                .get(self.folder_cursor)
                .map(|i| (i.path.clone(), i.size)),
            ActiveTab::DevArtifacts => self
                .dev_artifacts
                .get(self.artifact_cursor)
                .map(|a| (a.path.clone(), a.size)),
            ActiveTab::DuplicateFiles => match self.duplicate_rows.get(self.duplicate_cursor) {
                Some(DuplicateRow::FileItem { path, size }) => Some((path.clone(), *size)),
                _ => None,
            },
            ActiveTab::StaleFiles => self
                .stale_files
                .get(self.stale_cursor)
                .map(|s| (s.path.clone(), s.size)),
        };

        if let Some((path, size)) = target {
            if self.selected.contains_key(&path) {
                self.selected.remove(&path);
            } else {
                self.selected.insert(path, size);
            }
        }
    }

    fn current_target_item(&self) -> Option<(PathBuf, u64)> {
        match self.active_tab {
            ActiveTab::LargestFolders => self
                .folder_items
                .get(self.folder_cursor)
                .map(|i| (i.path.clone(), i.size)),
            ActiveTab::DevArtifacts => self
                .dev_artifacts
                .get(self.artifact_cursor)
                .map(|a| (a.path.clone(), a.size)),
            ActiveTab::DuplicateFiles => match self.duplicate_rows.get(self.duplicate_cursor) {
                Some(DuplicateRow::FileItem { path, size }) => Some((path.clone(), *size)),
                _ => None,
            },
            ActiveTab::StaleFiles => self
                .stale_files
                .get(self.stale_cursor)
                .map(|s| (s.path.clone(), s.size)),
        }
    }

    fn open_current_in_explorer(&mut self) {
        if let Some((path, _)) = self.current_target_item() {
            // Hapus prefix verbatim Windows (\\?\) biar explorer.exe nggak bingung
            let clean_path = path
                .to_string_lossy()
                .trim_start_matches(r"\\?\")
                .to_string();

            let result = Command::new("explorer")
                .arg(format!("/select,{}", clean_path))
                .spawn();

            match result {
                Ok(_) => {
                    self.status_message = format!("Opened in Explorer: {}", clean_path);
                }
                Err(e) => {
                    self.status_message = format!("Failed to open Explorer: {}", e);
                }
            }
        }
    }

    fn toggle_select_all_current_tab(&mut self) {
        let items: Vec<(PathBuf, u64)> = match self.active_tab {
            ActiveTab::LargestFolders => self
                .folder_items
                .iter()
                .map(|i| (i.path.clone(), i.size))
                .collect(),
            ActiveTab::DevArtifacts => self
                .dev_artifacts
                .iter()
                .map(|a| (a.path.clone(), a.size))
                .collect(),
            ActiveTab::DuplicateFiles => self
                .duplicate_rows
                .iter()
                .filter_map(|r| match r {
                    DuplicateRow::FileItem { path, size } => Some((path.clone(), *size)),
                    _ => None,
                })
                .collect(),
            ActiveTab::StaleFiles => self
                .stale_files
                .iter()
                .map(|s| (s.path.clone(), s.size))
                .collect(),
        };

        if items.is_empty() {
            return;
        }

        let all_selected = items.iter().all(|(p, _)| self.selected.contains_key(p));
        if all_selected {
            for (p, _) in &items {
                self.selected.remove(p);
            }
            self.status_message = "Cleared selection in current tab.".to_string();
        } else {
            for (p, s) in items {
                self.selected.insert(p, s);
            }
            self.status_message = format!(
                "Selected {} items ({}).",
                self.selected.len(),
                format_size(self.selected_total_bytes(), DECIMAL)
            );
        }
    }

    fn open_delete_popup(&mut self, mode: DeleteMode) {
        if self.selected.is_empty() {
            self.status_message =
                "No items selected. Press Space to mark items first.".to_string();
            return;
        }
        self.popup = Some(ConfirmPopup {
            mode,
            count: self.selected.len(),
            total_bytes: self.selected_total_bytes(),
        });
    }

    fn execute_delete(&mut self, mode: DeleteMode) {
        let items: Vec<(PathBuf, u64)> = self
            .selected
            .iter()
            .map(|(p, s)| (p.clone(), *s))
            .collect();
        let res = delete_items(&items, mode, false);

        let deleted_set: HashSet<PathBuf> = res.deleted.iter().cloned().collect();
        for p in &deleted_set {
            self.selected.remove(p);
        }

        // Remove deleted items from views
        self.folder_items.retain(|i| !deleted_set.contains(&i.path));
        if self.folder_cursor >= self.folder_items.len() && !self.folder_items.is_empty() {
            self.folder_cursor = self.folder_items.len() - 1;
        }

        self.dev_artifacts.retain(|a| !deleted_set.contains(&a.path));
        if self.artifact_cursor >= self.dev_artifacts.len() && !self.dev_artifacts.is_empty() {
            self.artifact_cursor = self.dev_artifacts.len() - 1;
        }

        for g in &mut self.duplicate_groups {
            g.files.retain(|f| !deleted_set.contains(f));
            g.wasted_bytes = if g.files.len() > 1 {
                g.size.saturating_mul(g.files.len() as u64 - 1)
            } else {
                0
            };
        }
        self.duplicate_groups.retain(|g| g.files.len() > 1);
        self.duplicate_rows = Self::build_duplicate_rows(&self.duplicate_groups);
        if self.duplicate_cursor >= self.duplicate_rows.len() && !self.duplicate_rows.is_empty() {
            self.duplicate_cursor = self.duplicate_rows.len() - 1;
        }

        self.all_stale_files.retain(|s| !deleted_set.contains(&s.path));
        self.stale_files.retain(|s| !deleted_set.contains(&s.path));
        if self.stale_cursor >= self.stale_files.len() && !self.stale_files.is_empty() {
            self.stale_cursor = self.stale_files.len() - 1;
        }

        let action = match mode {
            DeleteMode::Trash => "Moved to Recycle Bin",
            DeleteMode::Permanent => "Permanently deleted",
        };
        if res.failed.is_empty() {
            self.status_message = format!(
                "{}: {} items ({} freed).",
                action,
                res.deleted.len(),
                format_size(res.freed_bytes, DECIMAL)
            );
        } else {
            self.status_message = format!(
                "{}: {} ok ({} freed), {} failed.",
                action,
                res.deleted.len(),
                format_size(res.freed_bytes, DECIMAL),
                res.failed.len()
            );
        }
    }

    fn cycle_stale_days(&mut self) {
        self.stale_days = match self.stale_days {
            30 => 90,
            90 => 180,
            180 => 365,
            _ => 30,
        };
        self.stale_files = self
            .all_stale_files
            .iter()
            .filter(|f| f.days_unused >= self.stale_days)
            .cloned()
            .collect();
        self.stale_cursor = 0;
        self.status_message = format!(
            "Stale filter: > {} days unused ({} files).",
            self.stale_days,
            self.stale_files.len()
        );
    }
}
