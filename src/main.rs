mod app;
mod cleaner;
mod duplicates;
mod scanner;
mod stale;
mod ui;

use anyhow::Result;
use app::App;
use clap::Parser;
use crossterm::{
    event::{self, Event, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use duplicates::find_duplicates;
use humansize::{format_size, DECIMAL};
use ratatui::{backend::CrosstermBackend, Terminal};
use scanner::scan_directory;
use stale::find_stale_files;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Parser, Debug)]
#[command(
    name = "disk-sweeper",
    version,
    about = "High-speed CLI + Interactive TUI disk analyzer & cleaner for Windows"
)]
struct Cli {
    /// Target directory to scan (defaults to current directory)
    #[arg(default_value = ".")]
    path: PathBuf,

    /// Minimum file size in MB for duplicate detection
    #[arg(long, default_value_t = 1)]
    min_dup_mb: u64,

    /// Dry-run mode: print summary in terminal without deleting anything
    #[arg(long)]
    dry_run: bool,

    /// Minimum days unused for Stale Files tab
    #[arg(long, default_value_t = 90)]
    stale_days: u64,
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    println!("Scanning {} ...", cli.path.display());
    let scan = scan_directory(&cli.path);
    let min_dup_bytes = cli.min_dup_mb.saturating_mul(1024 * 1024);
    let dups = find_duplicates(&scan.file_entries, min_dup_bytes);
    let stale_files = find_stale_files(&scan.file_entries);

    if cli.dry_run {
        print_dry_run_summary(&scan, &dups);
        return Ok(());
    }

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::new(scan, dups, stale_files, cli.stale_days);
    let res = run_tui(&mut terminal, &mut app);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    res
}

fn run_tui(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
) -> Result<()> {
    while !app.should_quit {
        terminal.draw(|f| ui::render(f, app))?;

        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    app.handle_key(key);
                }
            }
        }
    }
    Ok(())
}

fn print_dry_run_summary(scan: &scanner::ScanResult, dups: &[duplicates::DuplicateGroup]) {
    println!("\n=== DiskSweeper Dry-Run Summary ===");
    println!("Root:        {}", scan.root.display());
    println!(
        "Total Size:  {} ({} files, {} scan errors)",
        format_size(scan.total_size, DECIMAL),
        scan.total_files,
        scan.errors
    );

    println!("\nTop 10 Largest Items in Root:");
    for item in scan.get_children(&scan.root).iter().take(10) {
        println!(
            "  {:>10}  {}",
            format_size(item.size, DECIMAL),
            item.path.display()
        );
    }

    let total_art: u64 = scan.dev_artifacts.iter().map(|a| a.size).sum();
    println!(
        "\nDev Artifacts Found: {} (Total: {})",
        scan.dev_artifacts.len(),
        format_size(total_art, DECIMAL)
    );
    for art in scan.dev_artifacts.iter().take(10) {
        println!(
            "  {:>10}  [{}] {}",
            format_size(art.size, DECIMAL),
            art.name,
            art.path.display()
        );
    }

    let total_wasted: u64 = dups.iter().map(|g| g.wasted_bytes).sum();
    println!(
        "\nDuplicate Groups Found: {} (Potential Savings: {})",
        dups.len(),
        format_size(total_wasted, DECIMAL)
    );
    for g in dups.iter().take(5) {
        println!(
            "  Save {:>10} ({} files x {})",
            format_size(g.wasted_bytes, DECIMAL),
            g.files.len(),
            format_size(g.size, DECIMAL)
        );
        for f in &g.files {
            println!("    - {}", f.display());
        }
    }
    println!("\n[DRY-RUN] No files were deleted.");
}
