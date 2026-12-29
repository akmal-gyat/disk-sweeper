# DiskSweeper

High-speed CLI + Interactive TUI disk analyzer & cleaner for Windows, built with Rust.

## Features

- **Fast Parallel Scanner**: Uses `jwalk` to scan directories in parallel while safely skipping permission-denied errors and broken symlinks.
- **3 Interactive TUI Tabs** (`ratatui` + `crossterm`):
  1. **Largest Folders**: Browse folders by size with visual percentage bars and file counts. Drill down into subfolders or go back up.
  2. **Dev Artifacts**: Automatically detects `node_modules`, `target`, `__pycache__`, `.venv`, `venv`, `.next`, `dist`, `build`, and `.gradle` with size and last-modified date.
  3. **Duplicate Files**: 2-stage detection (group by byte size, then parallel `blake3` hashing via `rayon` for files >= 1 MB by default).
- **Safe Deletion & Dry-Run**:
  - Move selected items to the **Recycle Bin** (`trash`).
  - Permanent delete option with extra confirmation.
  - `--dry-run` CLI flag to preview a summary in the terminal without deleting anything.

## Build

```powershell
cargo build --release
```

The compiled binary will be at `target/release/disk-sweeper.exe`.

## Usage

```powershell
# Scan current directory
.\target\release\disk-sweeper.exe

# Scan a specific path
.\target\release\disk-sweeper.exe D:\Projects

# Dry-run summary without launching TUI or deleting anything
.\target\release\disk-sweeper.exe D:\Projects --dry-run

# Custom minimum file size (in MB) for duplicate detection
.\target\release\disk-sweeper.exe D:\Projects --min-dup-mb 5
```

## Keyboard Shortcuts (TUI)

| Key | Action |
| --- | --- |
| `Tab` | Switch between tabs (Largest Folders / Dev Artifacts / Duplicate Files) |
| `↑` / `↓` or `j` / `k` | Navigate list |
| `Enter` | Open selected subfolder (in Largest Folders tab) |
| `Backspace` / `Esc` | Go back to parent folder (in Largest Folders tab) |
| `Space` | Mark / unmark current item for deletion |
| `d` | Move marked items to Recycle Bin (opens confirmation popup) |
| `Shift+D` | Permanently delete marked items (opens extra confirmation popup) |
| `y` / `Enter` | Confirm deletion in popup |
| `n` / `Esc` | Cancel deletion in popup |
| `q` | Quit |
