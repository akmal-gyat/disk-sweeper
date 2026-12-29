use crate::app::{ActiveTab, App, DuplicateRow};
use crate::cleaner::DeleteMode;
use humansize::{format_size, DECIMAL};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Tabs},
    Frame,
};

pub fn render(f: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Tabs header
            Constraint::Min(5),    // Main content
            Constraint::Length(3), // Footer / status + shortcuts
        ])
        .split(f.area());

    render_tabs(f, app, chunks[0]);

    match app.active_tab {
        ActiveTab::LargestFolders => render_largest_folders(f, app, chunks[1]),
        ActiveTab::DevArtifacts => render_dev_artifacts(f, app, chunks[1]),
        ActiveTab::DuplicateFiles => render_duplicates(f, app, chunks[1]),
        ActiveTab::StaleFiles => render_stale_files(f, app, chunks[1]),
    }

    render_footer(f, app, chunks[2]);

    if let Some(popup) = app.popup {
        render_confirm_popup(f, popup);
    }
}

fn render_tabs(f: &mut Frame, app: &App, area: Rect) {
    let titles = vec![
        Line::from(" 1. Largest Folders "),
        Line::from(format!(" 2. Dev Artifacts ({}) ", app.dev_artifacts.len())),
        Line::from(format!(
            " 3. Duplicate Files ({}) ",
            app.duplicate_groups.len()
        )),
        Line::from(format!(" 4. Stale Files ({}) ", app.stale_files.len())),
    ];

    let tabs = Tabs::new(titles)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(" DiskSweeper ")
                .border_style(Style::default().fg(Color::Cyan)),
        )
        .select(app.active_tab.index())
        .style(Style::default().fg(Color::Gray))
        .highlight_style(
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        );

    f.render_widget(tabs, area);
}

fn make_bar(ratio: f64, width: usize) -> String {
    let filled = ((ratio.clamp(0.0, 1.0)) * width as f64).round() as usize;
    let empty = width.saturating_sub(filled);
    format!("{}{}", "█".repeat(filled), "░".repeat(empty))
}

fn render_largest_folders(f: &mut Frame, app: &App, area: Rect) {
    let parent_size = app.scan.dir_size(&app.current_dir).max(1);
    let items: Vec<ListItem> = app
        .folder_items
        .iter()
        .map(|item| {
            let mark = if app.selected.contains_key(&item.path) {
                "[x]"
            } else {
                "[ ]"
            };
            let icon = if item.is_dir { "📁" } else { "📄" };
            let pct = (item.size as f64 / parent_size as f64) * 100.0;
            let bar = make_bar(item.size as f64 / parent_size as f64, 14);
            let size_str = format_size(item.size, DECIMAL);

            let line = Line::from(vec![
                Span::styled(
                    format!("{} ", mark),
                    Style::default().fg(if app.selected.contains_key(&item.path) {
                        Color::Green
                    } else {
                        Color::DarkGray
                    }),
                ),
                Span::raw(format!("{} ", icon)),
                Span::styled(
                    format!("{:<32}", truncate(&item.name, 32)),
                    Style::default().fg(if item.is_dir {
                        Color::Cyan
                    } else {
                        Color::White
                    }),
                ),
                Span::styled(
                    format!("{:>10} ", size_str),
                    Style::default().fg(Color::Yellow),
                ),
                Span::styled(format!("{} {:>5.1}% ", bar, pct), Style::default().fg(Color::Blue)),
                Span::styled(
                    format!("({} files)", item.file_count),
                    Style::default().fg(Color::DarkGray),
                ),
            ]);
            ListItem::new(line)
        })
        .collect();

    let title = format!(" Path: {} ", app.current_dir.display());
    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(title))
        .highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ");

    let mut state = ListState::default();
    if !app.folder_items.is_empty() {
        state.select(Some(app.folder_cursor));
    }
    f.render_stateful_widget(list, area, &mut state);
}

fn render_dev_artifacts(f: &mut Frame, app: &App, area: Rect) {
    let items: Vec<ListItem> = app
        .dev_artifacts
        .iter()
        .map(|art| {
            let mark = if app.selected.contains_key(&art.path) {
                "[x]"
            } else {
                "[ ]"
            };
            let size_str = format_size(art.size, DECIMAL);
            let date_str = art
                .modified
                .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_else(|| "unknown".to_string());

            let line = Line::from(vec![
                Span::styled(
                    format!("{} ", mark),
                    Style::default().fg(if app.selected.contains_key(&art.path) {
                        Color::Green
                    } else {
                        Color::DarkGray
                    }),
                ),
                Span::styled(
                    format!("{:<14} ", art.name),
                    Style::default().fg(Color::Magenta),
                ),
                Span::styled(
                    format!("{:>10} ", size_str),
                    Style::default().fg(Color::Yellow),
                ),
                Span::styled(
                    format!("{:<16} ", date_str),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::raw(art.path.display().to_string()),
            ]);
            ListItem::new(line)
        })
        .collect();

    let total_art_size: u64 = app.dev_artifacts.iter().map(|a| a.size).sum();
    let title = format!(
        " Dev Artifacts (Total: {}) ",
        format_size(total_art_size, DECIMAL)
    );
    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(title))
        .highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ");

    let mut state = ListState::default();
    if !app.dev_artifacts.is_empty() {
        state.select(Some(app.artifact_cursor));
    }
    f.render_stateful_widget(list, area, &mut state);
}

fn render_duplicates(f: &mut Frame, app: &App, area: Rect) {
    let items: Vec<ListItem> = app
        .duplicate_rows
        .iter()
        .map(|row| match row {
            DuplicateRow::GroupHeader {
                size,
                count,
                wasted_bytes,
                hash_prefix,
            } => ListItem::new(Line::from(vec![
                Span::styled(
                    format!("── Group [{}] ", hash_prefix),
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("{} x {} files ", format_size(*size, DECIMAL), count),
                    Style::default().fg(Color::Yellow),
                ),
                Span::styled(
                    format!("(Save: {})", format_size(*wasted_bytes, DECIMAL)),
                    Style::default().fg(Color::Green),
                ),
            ])),
            DuplicateRow::FileItem { path, size } => {
                let mark = if app.selected.contains_key(path) {
                    "[x]"
                } else {
                    "[ ]"
                };
                ListItem::new(Line::from(vec![
                    Span::raw("   "),
                    Span::styled(
                        format!("{} ", mark),
                        Style::default().fg(if app.selected.contains_key(path) {
                            Color::Green
                        } else {
                            Color::DarkGray
                        }),
                    ),
                    Span::raw(path.display().to_string()),
                    Span::styled(
                        format!(" ({})", format_size(*size, DECIMAL)),
                        Style::default().fg(Color::DarkGray),
                    ),
                ]))
            }
        })
        .collect();

    let total_wasted: u64 = app.duplicate_groups.iter().map(|g| g.wasted_bytes).sum();
    let title = format!(
        " Duplicate Files (Potential Savings: {}) ",
        format_size(total_wasted, DECIMAL)
    );
    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(title))
        .highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ");

    let mut state = ListState::default();
    if !app.duplicate_rows.is_empty() {
        state.select(Some(app.duplicate_cursor));
    }
    f.render_stateful_widget(list, area, &mut state);
}

fn render_stale_files(f: &mut Frame, app: &App, area: Rect) {
    let items: Vec<ListItem> = app
        .stale_files
        .iter()
        .map(|sf| {
            let mark = if app.selected.contains_key(&sf.path) {
                "[x]"
            } else {
                "[ ]"
            };
            let size_str = format_size(sf.size, DECIMAL);
            let age_str = format!("{}d ago", sf.days_unused);

            let line = Line::from(vec![
                Span::styled(
                    format!("{} ", mark),
                    Style::default().fg(if app.selected.contains_key(&sf.path) {
                        Color::Green
                    } else {
                        Color::DarkGray
                    }),
                ),
                Span::styled(
                    format!("{:>10} ", size_str),
                    Style::default().fg(Color::Yellow),
                ),
                Span::styled(
                    format!("{:<10} ", age_str),
                    Style::default().fg(Color::Magenta),
                ),
                Span::raw(sf.path.display().to_string()),
            ]);
            ListItem::new(line)
        })
        .collect();

    let total_stale_size: u64 = app.stale_files.iter().map(|s| s.size).sum();
    let title = format!(
        " Stale Files (> {} days unused | Total: {}) ",
        app.stale_days,
        format_size(total_stale_size, DECIMAL)
    );
    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(title))
        .highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ");

    let mut state = ListState::default();
    if !app.stale_files.is_empty() {
        state.select(Some(app.stale_cursor));
    }
    f.render_stateful_widget(list, area, &mut state);
}

fn render_footer(f: &mut Frame, app: &App, area: Rect) {
    let selected_info = if app.selected.is_empty() {
        "0 selected".to_string()
    } else {
        format!(
            "{} selected ({})",
            app.selected.len(),
            format_size(app.selected_total_bytes(), DECIMAL)
        )
    };

    let text = vec![
        Line::from(vec![
            Span::styled("Status: ", Style::default().fg(Color::Cyan)),
            Span::raw(&app.status_message),
            Span::raw(" | "),
            Span::styled(selected_info, Style::default().fg(Color::Green)),
        ]),
        Line::from(Span::styled(
            "Tab: Switch | ↑/↓/j/k: Move | Enter: Open | Backspace/Esc: Up | Space: Mark | t: Stale Days | d: Trash | Shift+D: Perm Delete | q: Quit",
            Style::default().fg(Color::DarkGray),
        )),
    ];

    let footer = Paragraph::new(text).block(Block::default().borders(Borders::ALL));
    f.render_widget(footer, area);
}

fn render_confirm_popup(f: &mut Frame, popup: crate::app::ConfirmPopup) {
    let area = centered_rect(60, 30, f.area());
    f.render_widget(Clear, area);

    let (title, warning, color) = match popup.mode {
        DeleteMode::Trash => (
            " Confirm Move to Recycle Bin ",
            "Move selected items to Recycle Bin?",
            Color::Yellow,
        ),
        DeleteMode::Permanent => (
            " ⚠ PERMANENT DELETE ⚠ ",
            "PERMANENTLY delete selected items? This CANNOT be undone!",
            Color::Red,
        ),
    };

    let text = vec![
        Line::from(""),
        Line::from(Span::styled(
            warning,
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(format!(
            "Items: {} | Total Size: {}",
            popup.count,
            format_size(popup.total_bytes, DECIMAL)
        )),
        Line::from(""),
        Line::from(Span::styled(
            "Press [y] or [Enter] to confirm, [n] or [Esc] to cancel.",
            Style::default().fg(Color::White),
        )),
    ];

    let block = Paragraph::new(text)
        .block(
            Block::default()
                .title(title)
                .borders(Borders::ALL)
                .border_style(Style::default().fg(color)),
        )
        .alignment(ratatui::layout::Alignment::Center);

    f.render_widget(block, area);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

fn truncate(s: &str, max_len: usize) -> String {
    if s.chars().count() <= max_len {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_len.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
