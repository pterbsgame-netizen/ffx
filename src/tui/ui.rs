use crate::tui::app::{ActionKind, App, FieldKind, Screen};
use crate::units::{format_bytes, format_duration_human};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Gauge, List, ListItem, ListState, Paragraph, Wrap};

const ACCENT: Color = Color::Cyan;
const GREEN: Color = Color::Green;
const YELLOW: Color = Color::Yellow;
const RED: Color = Color::Red;
const MUTED: Color = Color::DarkGray;

pub fn render(frame: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Header
            Constraint::Min(10),   // Main
            Constraint::Length(2), // Footer hints
        ])
        .split(frame.area());

    render_header(frame, app, chunks[0]);

    match app.screen {
        Screen::FilePicker => render_file_picker(frame, app, chunks[1]),
        Screen::ActionPicker => render_action_picker(frame, app, chunks[1]),
        Screen::Configure => render_configure(frame, app, chunks[1]),
        Screen::Running => render_running(frame, app, chunks[1]),
        Screen::Done => render_done(frame, app, chunks[1]),
    }

    render_footer(frame, app, chunks[2]);
}

fn render_header(frame: &mut Frame, app: &App, area: Rect) {
    let status_span = if app.ffmpeg_found {
        Span::styled(
            " ffmpeg: OK ",
            Style::default()
                .fg(Color::Black)
                .bg(GREEN)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Span::styled(
            format!(" ffmpeg MISSING -> {} ", app.install_hint),
            Style::default()
                .fg(Color::Black)
                .bg(YELLOW)
                .add_modifier(Modifier::BOLD),
        )
    };

    let step = match app.screen {
        Screen::FilePicker => "1/3 Select File",
        Screen::ActionPicker => "2/3 Choose Action",
        Screen::Configure => "3/3 Configure & Run",
        Screen::Running => "Running ffmpeg...",
        Screen::Done => "Finished",
    };

    let line = Line::from(vec![
        Span::styled(
            " ffx ",
            Style::default()
                .fg(Color::Black)
                .bg(ACCENT)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(
            step,
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("   "),
        status_span,
    ]);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(MUTED));
    frame.render_widget(Paragraph::new(line).block(block), area);
}

fn render_file_picker(frame: &mut Frame, app: &App, area: Rect) {
    let body = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(6)])
        .split(area);

    // Top path / filter / direct input bar
    let top_text = if app.path_input_mode {
        Line::from(vec![
            Span::styled(
                "Paste/type path: ",
                Style::default().fg(YELLOW).add_modifier(Modifier::BOLD),
            ),
            Span::raw(&app.path_input),
            Span::styled("_", Style::default().fg(ACCENT)),
        ])
    } else if app.filter_mode {
        Line::from(vec![
            Span::styled(
                "Filter: ",
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ),
            Span::raw(&app.filter_query),
            Span::styled("_", Style::default().fg(ACCENT)),
        ])
    } else if let Some(err) = &app.picker_error {
        Line::from(Span::styled(err, Style::default().fg(RED)))
    } else {
        Line::from(vec![
            Span::styled("Dir: ", Style::default().fg(MUTED)),
            Span::styled(
                app.cwd.to_string_lossy().to_string(),
                Style::default().fg(Color::White),
            ),
            if !app.filter_query.is_empty() {
                Span::styled(
                    format!("  [filter: {}]", app.filter_query),
                    Style::default().fg(YELLOW),
                )
            } else {
                Span::raw("")
            },
        ])
    };

    frame.render_widget(
        Paragraph::new(top_text).block(Block::default().borders(Borders::ALL).border_style(
            Style::default().fg(if app.path_input_mode || app.filter_mode {
                ACCENT
            } else {
                MUTED
            }),
        )),
        body[0],
    );

    let items: Vec<ListItem> = app
        .filtered_indices
        .iter()
        .map(|&idx| {
            let e = &app.entries[idx];
            if e.is_dir {
                ListItem::new(Line::from(vec![
                    Span::styled(
                        "[DIR] ",
                        Style::default().fg(YELLOW).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(&e.name, Style::default().fg(Color::White)),
                ]))
            } else if e.is_media {
                ListItem::new(Line::from(vec![
                    Span::styled(
                        "[MED] ",
                        Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(&e.name, Style::default().fg(Color::White)),
                    Span::styled(
                        format!("  ({})", format_bytes(e.size_bytes)),
                        Style::default().fg(MUTED),
                    ),
                ]))
            } else {
                ListItem::new(Line::from(vec![
                    Span::styled("      ", Style::default().fg(MUTED)),
                    Span::styled(&e.name, Style::default().fg(MUTED)),
                ]))
            }
        })
        .collect();

    let list = List::new(items)
        .block(
            Block::default()
                .title(" Files (media highlighted) ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(ACCENT)),
        )
        .highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");

    let mut state = ListState::default();
    if !app.filtered_indices.is_empty() {
        state.select(Some(app.file_cursor));
    }
    frame.render_stateful_widget(list, body[1], &mut state);
}

fn render_action_picker(frame: &mut Frame, app: &App, area: Rect) {
    let banner_h = if area.height < 22 { 3 } else { 4 };
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(banner_h), Constraint::Min(8)])
        .split(area);

    render_selected_file_banner(frame, app, rows[0]);

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(48), Constraint::Percentage(52)])
        .split(rows[1]);

    let items: Vec<ListItem> = ActionKind::ALL
        .iter()
        .map(|a| ListItem::new(Line::from(a.title())))
        .collect();

    let list = List::new(items)
        .block(
            Block::default()
                .title(" What do you want to do? ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(ACCENT)),
        )
        .highlight_style(
            Style::default()
                .bg(ACCENT)
                .fg(Color::Black)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");

    let mut state = ListState::default();
    state.select(Some(app.action_cursor));
    frame.render_stateful_widget(list, cols[0], &mut state);

    // Right preview panel
    let action = ActionKind::ALL[app.action_cursor];
    let mut lines = vec![
        Line::from(Span::styled(
            action.title(),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(action.description()),
        Line::from(""),
    ];

    match app.preview_plan_for_action(action) {
        Ok(plan) => {
            lines.push(Line::from(Span::styled(
                "Output:",
                Style::default().fg(MUTED),
            )));
            lines.push(Line::from(Span::styled(
                plan.output.to_string_lossy().to_string(),
                Style::default().fg(GREEN),
            )));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "FFmpeg command preview:",
                Style::default().fg(YELLOW).add_modifier(Modifier::BOLD),
            )));
            for step in &plan.steps {
                lines.push(Line::from(Span::styled(
                    step.shell_command(),
                    Style::default().fg(Color::White),
                )));
            }
            if !plan.explanations.is_empty() {
                lines.push(Line::from(""));
                lines.push(Line::from(Span::styled(
                    "Why:",
                    Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
                )));
                for ex in plan.explanations.iter().take(3) {
                    lines.push(Line::from(vec![
                        Span::styled(format!("{} ", ex.flag), Style::default().fg(ACCENT)),
                        Span::styled(
                            format!("— {}", ex.meaning),
                            Style::default().fg(Color::Gray),
                        ),
                    ]));
                }
            }
        }
        Err(e) => {
            lines.push(Line::from(Span::styled(
                format!("Preview note: {e}"),
                Style::default().fg(YELLOW),
            )));
        }
    }

    frame.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }).block(
            Block::default()
                .title(" Preview ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(MUTED)),
        ),
        cols[1],
    );
}

fn render_configure(frame: &mut Frame, app: &App, area: Rect) {
    let compact = area.height < 22;
    let banner_h = if compact { 3 } else { 4 };
    let preview_h = if compact { 5 } else { 7 };
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(banner_h),  // Selected file info
            Constraint::Min(6),            // Form fields
            Constraint::Length(preview_h), // Live command preview
        ])
        .split(area);

    render_selected_file_banner(frame, app, rows[0]);

    // Form fields
    let items: Vec<ListItem> = app
        .fields
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let active = i == app.field_cursor;
            let val = f.display_value();
            let val_span = if val.is_empty() && matches!(f.kind, FieldKind::Text) {
                Span::styled(f.placeholder, Style::default().fg(MUTED))
            } else {
                Span::styled(
                    val,
                    Style::default()
                        .fg(if active { ACCENT } else { Color::White })
                        .add_modifier(if active {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                )
            };
            let cursor_span = if active && matches!(f.kind, FieldKind::Text) {
                Span::styled("_", Style::default().fg(ACCENT))
            } else {
                Span::raw("")
            };
            ListItem::new(Line::from(vec![
                Span::styled(
                    format!("{:<28} ", f.label),
                    Style::default().fg(if active { YELLOW } else { Color::Gray }),
                ),
                val_span,
                cursor_span,
            ]))
        })
        .collect();

    let mut state = ListState::default();
    if !app.fields.is_empty() {
        state.select(Some(app.field_cursor));
    }

    let list = List::new(items)
        .block(
            Block::default()
                .title(format!(" {} — Parameters ", app.current_action.title()))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(ACCENT)),
        )
        .highlight_symbol("> ");
    frame.render_stateful_widget(list, rows[1], &mut state);

    // Live command preview
    let (preview_lines, border_color) = match app.current_config_plan() {
        Ok((_, plan)) => {
            let mut l = vec![Line::from(vec![
                Span::styled("Summary: ", Style::default().fg(MUTED)),
                Span::styled(plan.summary, Style::default().fg(GREEN)),
                Span::raw("  ->  "),
                Span::styled(
                    plan.output.to_string_lossy().to_string(),
                    Style::default().fg(ACCENT),
                ),
            ])];
            for step in &plan.steps {
                l.push(Line::from(Span::styled(
                    step.shell_command(),
                    Style::default().fg(Color::White),
                )));
            }
            (l, MUTED)
        }
        Err(e) => (
            vec![Line::from(Span::styled(
                format!("Invalid input: {e}"),
                Style::default().fg(RED).add_modifier(Modifier::BOLD),
            ))],
            RED,
        ),
    };

    frame.render_widget(
        Paragraph::new(preview_lines)
            .wrap(Wrap { trim: false })
            .block(
                Block::default()
                    .title(" Live FFmpeg Command (press Enter to run) ")
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(border_color)),
            ),
        rows[2],
    );
}

fn render_running(frame: &mut Frame, app: &App, area: Rect) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(5),
            Constraint::Length(4),
            Constraint::Min(5),
        ])
        .split(area);

    let (label, ratio, stats) = if let Some(p) = &app.progress {
        let step_str = if p.total_steps > 1 {
            format!("[{}/{}] {}", p.step_index + 1, p.total_steps, p.step_label)
        } else {
            p.step_label.clone()
        };
        let r = p.fraction().unwrap_or(0.0);
        let mut parts = vec![format!("time: {}", format_duration_human(p.out_time_secs))];
        if let Some(tot) = p.total_duration_secs {
            parts.push(format!("of {}", format_duration_human(tot)));
        }
        if let Some(spd) = &p.speed {
            parts.push(format!("speed: {spd}"));
        }
        if let Some(b) = p.out_bytes {
            parts.push(format!("written: {}", format_bytes(b)));
        }
        (step_str, r, parts.join("   |   "))
    } else {
        ("Starting ffmpeg...".to_string(), 0.0, String::new())
    };

    let gauge = Gauge::default()
        .block(
            Block::default()
                .title(format!(" {label} "))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(ACCENT)),
        )
        .gauge_style(Style::default().fg(ACCENT).bg(Color::DarkGray))
        .ratio(ratio.clamp(0.0, 1.0))
        .label(format!("{:.0}%", ratio * 100.0));
    frame.render_widget(gauge, rows[0]);

    frame.render_widget(
        Paragraph::new(stats).block(
            Block::default()
                .title(" Stats ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(MUTED)),
        ),
        rows[1],
    );

    let cmd_text = app
        .active_plan_preview
        .as_ref()
        .map(|p| {
            p.steps
                .iter()
                .map(|s| s.shell_command())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();

    frame.render_widget(
        Paragraph::new(cmd_text).wrap(Wrap { trim: false }).block(
            Block::default()
                .title(" Command ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(MUTED)),
        ),
        rows[2],
    );
}

fn render_done(frame: &mut Frame, app: &App, area: Rect) {
    let mut lines = Vec::new();
    let border_color;

    if let Some(err) = &app.last_error {
        border_color = RED;
        lines.push(Line::from(Span::styled(
            "Failed",
            Style::default().fg(RED).add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(""));
        for l in err.lines() {
            lines.push(Line::from(Span::styled(
                l,
                Style::default().fg(Color::White),
            )));
        }
    } else if let Some(res) = &app.last_result {
        border_color = GREEN;
        lines.push(Line::from(Span::styled(
            format!("Success! Completed in {:.1}s", res.elapsed_secs),
            Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::styled("Output: ", Style::default().fg(MUTED)),
            Span::styled(
                res.output.to_string_lossy().to_string(),
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ),
        ]));
        if let Some(in_b) = res.input_bytes {
            let pct = res
                .saved_percent
                .map(|p| {
                    if p >= 0.0 {
                        format!(" (-{p:.1}%)")
                    } else {
                        format!(" (+{:.1}%)", -p)
                    }
                })
                .unwrap_or_default();
            lines.push(Line::from(vec![
                Span::styled("Size:   ", Style::default().fg(MUTED)),
                Span::raw(format!(
                    "{} -> {}{}",
                    format_bytes(in_b),
                    format_bytes(res.output_bytes),
                    pct
                )),
            ]));
        }
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "Command executed:",
            Style::default().fg(YELLOW),
        )));
        for cmd in &res.commands {
            lines.push(Line::from(cmd.as_str()));
        }
    } else {
        border_color = MUTED;
    }

    frame.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }).block(
            Block::default()
                .title(" Result ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(border_color)),
        ),
        area,
    );
}

fn render_selected_file_banner(frame: &mut Frame, app: &App, area: Rect) {
    let fname = app
        .selected_file
        .as_ref()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    let meta_line = if let Some(m) = &app.media_info {
        let mut bits = vec![format_bytes(m.size_bytes)];
        if let Some(d) = m.duration_secs {
            bits.push(format_duration_human(d));
        }
        if let Some(v) = &m.video {
            bits.push(format!("{} {}x{}", v.codec, v.width, v.height));
        }
        if let Some(a) = &m.audio {
            bits.push(format!("audio: {}", a.codec));
        }
        bits.join("  |  ")
    } else {
        "ffprobe metadata unavailable (dry-run / command preview still works)".to_string()
    };

    let text = if area.height <= 3 {
        vec![Line::from(vec![
            Span::styled("Input: ", Style::default().fg(MUTED)),
            Span::styled(
                fname,
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("  "),
            Span::styled(meta_line, Style::default().fg(ACCENT)),
        ])]
    } else {
        vec![
            Line::from(vec![
                Span::styled("Input: ", Style::default().fg(MUTED)),
                Span::styled(
                    fname,
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(Span::styled(meta_line, Style::default().fg(ACCENT))),
        ]
    };

    frame.render_widget(
        Paragraph::new(text).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(MUTED)),
        ),
        area,
    );
}

fn render_footer(frame: &mut Frame, app: &App, area: Rect) {
    let hint = match app.screen {
        Screen::FilePicker if app.path_input_mode => "Enter: open path   Esc: cancel",
        Screen::FilePicker if app.filter_mode => "Type to filter   Enter: apply   Esc: clear",
        Screen::FilePicker => {
            "Up/Down: move   Enter: open/select   Backspace: up dir   /: filter   p: paste path   q: quit"
        }
        Screen::ActionPicker => {
            "Up/Down: choose action   Enter: configure   Esc: change file   q: quit"
        }
        Screen::Configure => {
            "Up/Down/Tab: field   Left/Right/Space: toggle   Type: edit   Enter: run   Esc: back"
        }
        Screen::Running => "Esc / q: cancel ffmpeg cleanly",
        Screen::Done => "Enter: another action on this file   f/Esc: pick another file   q: quit",
    };

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            format!(" {hint}"),
            Style::default().fg(MUTED),
        ))),
        area,
    );
}
