use crate::app::{App, CaptureTarget, Dialog, Screen, TrendMode, TrendRange};
use crate::config::GlyphMode;
use crate::history::{Comparisons, SessionRecord};
use crate::metrics::percent_change;
use crate::session::{TapSide, ROLLING_INTERVALS};
use ratatui::layout::{Alignment, Constraint, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Axis, Block, Borders, Cell, Chart, Clear, Dataset, Gauge, GraphType, Paragraph, Row, Table,
    TableState, Tabs, Wrap,
};
use ratatui::Frame;
use std::time::{Duration, Instant};

const BG: Color = Color::Rgb(21, 21, 21);
const TEXT: Color = Color::Rgb(232, 227, 227);
const DIM: Color = Color::Rgb(66, 66, 66);
const RED: Color = Color::Rgb(182, 100, 103);
const GREEN: Color = Color::Rgb(140, 151, 125);
const YELLOW: Color = Color::Rgb(217, 188, 140);
const BLUE: Color = Color::Rgb(141, 163, 185);
const MAGENTA: Color = Color::Rgb(169, 136, 176);
const CYAN: Color = Color::Rgb(138, 166, 162);

pub fn render(frame: &mut Frame, app: &App, now: Instant) {
    let area = frame.area();
    frame.render_widget(Block::new().style(Style::default().bg(BG).fg(TEXT)), area);
    if area.width < 52 || area.height < 18 {
        render_too_small(frame, area);
        return;
    }
    let [header, tabs, body, status, footer] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Length(2),
        Constraint::Min(10),
        Constraint::Length(1),
        Constraint::Length(2),
    ])
    .areas(area);
    render_header(frame, app, header);
    render_tabs(frame, app, tabs);
    let body = body.inner(if area.width >= 80 {
        Margin::new(2, 1)
    } else {
        Margin::new(1, 0)
    });
    match app.screen {
        Screen::Setup => render_setup(frame, app, body),
        Screen::Armed => render_armed(frame, app, body),
        Screen::Active => render_live(frame, app, body, now),
        Screen::Results => render_results(frame, app, body),
        Screen::History => render_history(frame, app, body),
        Screen::HistoryDetail => render_history_detail(frame, app, body),
        Screen::Trends => render_trends(frame, app, body),
        Screen::Settings => render_settings(frame, app, body),
        Screen::Help => render_under_help(frame, app, body, now),
    }
    render_status(frame, app, status, now);
    render_footer(frame, app, footer);
    if app.screen == Screen::Help {
        render_help(frame);
    }
    if app.custom_input.is_some() {
        render_custom_modal(frame, app);
    }
    if app.capture_target.is_some() {
        render_capture_modal(frame, app);
    }
    if let Some(dialog) = app.dialog {
        render_dialog(frame, dialog);
    }
}

fn render_header(frame: &mut Frame, app: &App, area: Rect) {
    let phase = match app.screen {
        Screen::Setup => "configure a session",
        Screen::Armed => "waiting for first tap",
        Screen::Active => "session in progress",
        Screen::Results => "session complete",
        Screen::History | Screen::HistoryDetail => "session archive",
        Screen::Trends => "long-term progress",
        Screen::Settings => "preferences",
        Screen::Help => "help",
    };
    let show_branding = area.width >= 72;
    let [left, right] = Layout::horizontal([
        Constraint::Length(if show_branding { 36 } else { 24 }),
        Constraint::Min(10),
    ])
    .areas(area);
    let mut title = vec![Span::styled(
        " TIRAMISU ",
        Style::default().fg(BG).bg(BLUE).bold(),
    )];
    if show_branding {
        title.extend([
            Span::styled("  Built with ", Style::default().fg(DIM)),
            Span::styled("<3", Style::default().fg(BLUE)),
            Span::styled(" by ", Style::default().fg(DIM)),
            Span::styled("asteria", Style::default().fg(BLUE)),
        ]);
    }
    frame.render_widget(Paragraph::new(Line::from(title)), left);
    frame.render_widget(
        Paragraph::new(phase).fg(DIM).alignment(Alignment::Right),
        right,
    );
}

fn render_tabs(frame: &mut Frame, app: &App, area: Rect) {
    let labels = ["SESSION", "HISTORY", "TRENDS", "SETTINGS"].map(Line::from);
    frame.render_widget(
        Tabs::new(labels)
            .select(app.active_tab.index())
            .divider("  ")
            .style(Style::default().fg(DIM).bg(BG))
            .highlight_style(
                Style::default()
                    .fg(BLUE)
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
            )
            .block(
                Block::new()
                    .borders(Borders::BOTTOM)
                    .border_style(Style::default().fg(DIM)),
            ),
        area,
    );
}

fn render_setup(frame: &mut Frame, app: &App, area: Rect) {
    // Short terminals drop the blank rows between sections instead of
    // squashing the value boxes.
    let roomy = area.height >= 11;
    let panel = center(
        area,
        area.width.min(94),
        if roomy { 11 } else { 8 }.min(area.height),
    );
    let [title, controls, start, hint] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(5),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .spacing(u16::from(roomy))
    .areas(panel);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("NEW SESSION", Style::default().fg(TEXT).bold()),
            Span::styled(
                "  Configure the session, then start it.",
                Style::default().fg(DIM),
            ),
        ])),
        title,
    );
    let control_areas = Layout::horizontal([Constraint::Ratio(1, 3); 3])
        .spacing(1)
        .split(controls);
    let values = [
        (
            "TAP TARGET",
            format!(
                "{}{}",
                app.tap_count,
                if tap_preset(app.tap_count) {
                    ""
                } else {
                    " custom"
                }
            ),
        ),
        ("DIVISION", app.stream_type.to_string()),
        (
            "MODE",
            if app.strict_alternation {
                "STRICT".into()
            } else {
                "FREE".into()
            },
        ),
    ];
    for (index, ((label, value), target)) in values.iter().zip(control_areas.iter()).enumerate() {
        render_control(frame, *target, label, value, app.setup_control == index);
    }
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" Enter ", Style::default().fg(BG).bg(BLUE).bold()),
            Span::styled("  START SESSION", Style::default().fg(BLUE).bold()),
        ]))
        .alignment(Alignment::Center),
        start,
    );
    let keys = format!(
        "{} / {} keys",
        app.config.left_key.to_string().to_uppercase(),
        app.config.right_key.to_string().to_uppercase()
    );
    let detail = format!("{keys}  ·  timing begins on your first accepted tap");
    let hint_text = if Line::raw(detail.as_str()).width() <= usize::from(hint.width) {
        detail
    } else {
        keys
    };
    frame.render_widget(
        Paragraph::new(hint_text)
            .fg(DIM)
            .alignment(Alignment::Center),
        hint,
    );
}

/// One setup value in a titled box. Only the focused box shows ▲ and ▼, so
/// it is clear which value the up and down keys will change.
fn render_control(frame: &mut Frame, area: Rect, label: &str, value: &str, focused: bool) {
    let accent = if focused { BLUE } else { DIM };
    let arrow = |glyph: &'static str| {
        Line::styled(if focused { glyph } else { "" }, Style::default().fg(BLUE))
    };
    frame.render_widget(
        Paragraph::new(vec![
            arrow("▲"),
            Line::styled(
                value,
                Style::default()
                    .fg(if focused { BLUE } else { TEXT })
                    .bold(),
            ),
            arrow("▼"),
        ])
        .alignment(Alignment::Center)
        .block(
            Block::bordered()
                .title(Line::styled(
                    format!(" {label} "),
                    Style::default().fg(accent),
                ))
                .title_alignment(Alignment::Center)
                .border_style(Style::default().fg(accent)),
        ),
        area,
    );
}

fn render_armed(frame: &mut Frame, app: &App, area: Rect) {
    let panel = center(area, area.width.min(68), area.height.min(15));
    let [state, keys, facts, previous] = Layout::vertical([
        Constraint::Length(4),
        Constraint::Length(6),
        Constraint::Length(2),
        Constraint::Min(2),
    ])
    .areas(panel);
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled("READY", Style::default().fg(BLUE).bold()),
            Line::raw("Waiting for your first tap"),
        ])
        .alignment(Alignment::Center),
        state,
    );
    render_key_wells(frame, app, keys, Instant::now(), false);
    frame.render_widget(
        Paragraph::new(format!(
            "{} taps  ·  {} division  ·  {}",
            app.tap_count,
            app.stream_type,
            if app.strict_alternation {
                "strict alternation"
            } else {
                "free tapping"
            }
        ))
        .fg(DIM)
        .alignment(Alignment::Center),
        facts,
    );
    let comparisons = app
        .history
        .comparisons(app.stream_type, app.strict_alternation);
    let reference = match (comparisons.previous_bpm, comparisons.previous_ur) {
        (Some(bpm), Some(ur)) => {
            format!("Previous matching session  {bpm:.1} BPM  ·  {ur:.1} interval UR")
        }
        _ => "No previous matching session yet".into(),
    };
    frame.render_widget(
        Paragraph::new(reference)
            .fg(DIM)
            .alignment(Alignment::Center),
        previous,
    );
}

fn render_live(frame: &mut Frame, app: &App, area: Rect, now: Instant) {
    let Some(session) = &app.session else { return };
    let compact = area.width < 78 || area.height < 24;
    let [progress, middle, charts] = Layout::vertical([
        Constraint::Length(5),
        Constraint::Length(if compact { 5 } else { 7 }),
        Constraint::Min(7),
    ])
    .spacing(1)
    .areas(area);
    render_progress(frame, session, progress, now);
    let [keys, metrics] =
        Layout::horizontal([Constraint::Percentage(44), Constraint::Percentage(56)])
            .spacing(1)
            .areas(middle);
    render_key_wells(frame, app, keys, now, true);
    render_live_metrics(frame, session, metrics, now);
    let chart_areas = if compact {
        Layout::vertical([Constraint::Ratio(1, 2); 2]).split(charts)
    } else {
        Layout::horizontal([Constraint::Ratio(1, 2); 2])
            .spacing(1)
            .split(charts)
    };
    render_series_chart(
        frame,
        chart_areas[0],
        "PACE  /  ROLLING BPM",
        &session.rolling_bpm(),
        BLUE,
        None,
        chart_marker(app.config.chart_glyphs),
    );
    render_series_chart(
        frame,
        chart_areas[1],
        "CONSISTENCY  /  Δ MS",
        &session.deviations_ms(),
        CYAN,
        Some(0.0),
        chart_marker(app.config.chart_glyphs),
    );
}

fn render_progress(frame: &mut Frame, session: &crate::session::Session, area: Rect, now: Instant) {
    let [heading, gauge] = Layout::vertical([Constraint::Length(2), Constraint::Min(2)])
        .areas(area.inner(Margin::new(1, 0)));
    let ratio = session.tap_count() as f64 / session.target_taps as f64;
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                format!("{} / {}", session.tap_count(), session.target_taps),
                Style::default().fg(TEXT).bold(),
            ),
            Span::styled("  TAPS", Style::default().fg(DIM)),
            Span::styled(
                format!(
                    "    {} remaining    {}",
                    session.remaining(),
                    format_duration(session.elapsed(now))
                ),
                Style::default().fg(DIM),
            ),
        ])),
        heading,
    );
    frame.render_widget(
        Gauge::default()
            .ratio(ratio.clamp(0.0, 1.0))
            .label(format!("{:.0}%", ratio * 100.0))
            .gauge_style(Style::default().fg(BLUE).bg(DIM).bold()),
        gauge,
    );
}

fn render_key_wells(frame: &mut Frame, app: &App, area: Rect, now: Instant, live: bool) {
    let Some(session) = &app.session else { return };
    let [left, right] = Layout::horizontal([Constraint::Ratio(1, 2); 2])
        .spacing(1)
        .areas(area);
    for (side, target, key) in [
        (TapSide::Left, left, app.config.left_key),
        (TapSide::Right, right, app.config.right_key),
    ] {
        let accepted = session.last_accepted().is_some_and(|event| {
            event.side == side
                && now.saturating_duration_since(event.at) < Duration::from_millis(120)
        });
        let rejected = session.last_rejected().is_some_and(|event| {
            event.side == side
                && now.saturating_duration_since(event.at) < Duration::from_millis(160)
        });
        let expected = session.expected_key().is_none_or(|value| value == key);
        let color = if rejected {
            RED
        } else if accepted {
            BLUE
        } else if session.strict_alternation && !expected {
            DIM
        } else {
            TEXT
        };
        let fill = if accepted {
            Style::default().fg(BG).bg(BLUE)
        } else if rejected {
            Style::default().fg(BG).bg(RED)
        } else {
            Style::default().fg(color).bg(BG)
        };
        let lines = if live {
            vec![
                Line::styled(key.to_string().to_uppercase(), fill.bold()),
                Line::styled(
                    format!("{} taps", session.side_count(side)),
                    Style::default().fg(DIM),
                ),
            ]
        } else {
            vec![Line::styled(key.to_string().to_uppercase(), fill.bold())]
        };
        frame.render_widget(
            Paragraph::new(lines).alignment(Alignment::Center).block(
                Block::bordered()
                    .title(if side == TapSide::Left {
                        " LEFT "
                    } else {
                        " RIGHT "
                    })
                    .border_style(Style::default().fg(color)),
            ),
            target,
        );
    }
}

fn render_live_metrics(
    frame: &mut Frame,
    session: &crate::session::Session,
    area: Rect,
    now: Instant,
) {
    let values = [
        ("BPM", format_optional(session.bpm()), BLUE),
        ("INTERVAL UR", format_optional(session.interval_ur()), CYAN),
        ("TPS", format_optional(session.taps_per_second()), TEXT),
        (
            "REJECTED",
            session.rejected_count().to_string(),
            if session.rejected_count() > 0 {
                RED
            } else {
                DIM
            },
        ),
    ];
    let [top, bottom] = Layout::vertical([Constraint::Ratio(1, 2); 2]).areas(area);
    let [a, b] = Layout::horizontal([Constraint::Ratio(1, 2); 2]).areas(top);
    let [c, d] = Layout::horizontal([Constraint::Ratio(1, 2); 2]).areas(bottom);
    for ((label, value, color), target) in values.into_iter().zip([a, b, c, d]) {
        frame.render_widget(
            Paragraph::new(vec![
                Line::styled(label, Style::default().fg(DIM)),
                Line::styled(value, Style::default().fg(color).bold()),
            ])
            .alignment(Alignment::Center),
            target,
        );
    }
    let _ = now;
}

fn render_series_chart(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    values: &[f64],
    color: Color,
    centerline: Option<f64>,
    marker: Marker,
) {
    if values.is_empty() {
        frame.render_widget(
            Paragraph::new("collecting samples…")
                .fg(DIM)
                .alignment(Alignment::Center)
                .block(section(title)),
            area,
        );
        return;
    }
    let max_points = area.width.saturating_sub(10).max(8) as usize;
    let start = values.len().saturating_sub(max_points);
    let points: Vec<(f64, f64)> = values[start..]
        .iter()
        .enumerate()
        .map(|(index, value)| (index as f64, *value))
        .collect();
    let min = points
        .iter()
        .map(|(_, value)| *value)
        .reduce(f64::min)
        .unwrap_or(0.0);
    let max = points
        .iter()
        .map(|(_, value)| *value)
        .reduce(f64::max)
        .unwrap_or(1.0);
    let padding = ((max - min).abs() * 0.15).max(1.0);
    let mut datasets = vec![Dataset::default()
        .marker(marker)
        .graph_type(GraphType::Line)
        .style(Style::default().fg(color))
        .data(&points)];
    let reference;
    if let Some(value) = centerline {
        reference = vec![
            (0.0, value),
            ((points.len().saturating_sub(1)) as f64, value),
        ];
        datasets.push(
            Dataset::default()
                .marker(marker)
                .graph_type(GraphType::Line)
                .style(Style::default().fg(DIM))
                .data(&reference),
        );
    }
    frame.render_widget(
        Chart::new(datasets)
            .block(section(title))
            .x_axis(
                Axis::default()
                    .bounds([0.0, points.len().saturating_sub(1).max(1) as f64])
                    .style(Style::default().fg(DIM)),
            )
            .y_axis(
                Axis::default()
                    .bounds([min - padding, max + padding])
                    .labels([
                        format!("{:.0}", min - padding),
                        format!("{:.0}", max + padding),
                    ])
                    .style(Style::default().fg(DIM)),
            ),
        area,
    );
}

fn render_results(frame: &mut Frame, app: &App, area: Rect) {
    let Some(result) = &app.result else { return };
    let compact = area.width < 78 || area.height < 26;
    let [heroes, facts, comparisons, traces] = Layout::vertical([
        Constraint::Length(7),
        Constraint::Length(3),
        Constraint::Length(6),
        Constraint::Min(6),
    ])
    .spacing(1)
    .areas(area);
    let [speed, consistency] = Layout::horizontal([Constraint::Ratio(1, 2); 2])
        .spacing(1)
        .areas(heroes);
    render_hero(
        frame,
        speed,
        "SPEED",
        &format!("{:.1}", result.record.bpm),
        "BPM",
        result.bpm_pb,
        BLUE,
    );
    render_hero(
        frame,
        consistency,
        "CONSISTENCY",
        &format_optional(result.record.interval_ur),
        "INTERVAL UR",
        result.ur_pb,
        CYAN,
    );
    frame.render_widget(
        Paragraph::new(format!(
            "{} taps  ·  {}  ·  {:.2} TPS  ·  {}  ·  {}",
            result.record.completed_taps,
            format_duration(Duration::from_secs_f64(result.record.duration_seconds)),
            result.record.taps_per_second,
            result.record.stream_type,
            if result.record.strict_alternation {
                "strict"
            } else {
                "free"
            }
        ))
        .fg(DIM)
        .alignment(Alignment::Center),
        facts,
    );
    render_comparisons(
        frame,
        comparisons,
        result.record.bpm,
        result.record.interval_ur,
        result.comparisons,
    );
    let trace_areas = if compact {
        Layout::vertical([Constraint::Ratio(1, 2); 2]).split(traces)
    } else {
        Layout::horizontal([Constraint::Ratio(1, 2); 2])
            .spacing(1)
            .split(traces)
    };
    render_series_chart(
        frame,
        trace_areas[0],
        "SESSION PACE",
        &result.record.rolling_bpm,
        BLUE,
        None,
        chart_marker(app.config.chart_glyphs),
    );
    render_series_chart(
        frame,
        trace_areas[1],
        "SESSION CONSISTENCY",
        &result.record.interval_deviation_ms,
        CYAN,
        Some(0.0),
        chart_marker(app.config.chart_glyphs),
    );
}

fn render_hero(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    value: &str,
    unit: &str,
    pb: bool,
    color: Color,
) {
    let badge = if pb { "  NEW PB" } else { "" };
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled(
                format!("{title}{badge}"),
                Style::default().fg(if pb { GREEN } else { DIM }).bold(),
            ),
            Line::styled(value, Style::default().fg(color).bold()),
            Line::styled(unit, Style::default().fg(DIM)),
        ])
        .alignment(Alignment::Center)
        .block(section("")),
        area,
    );
}

fn render_comparisons(
    frame: &mut Frame,
    area: Rect,
    bpm: f64,
    ur: Option<f64>,
    values: Comparisons,
) {
    let rows = [
        ("Previous", values.previous_bpm, values.previous_ur),
        ("Personal best", values.best_bpm, values.best_ur),
        ("Recent average", values.rolling_bpm, values.rolling_ur),
    ]
    .map(|(name, base_bpm, base_ur)| {
        Row::new(vec![
            Cell::from(name),
            delta_cell(bpm, base_bpm, false),
            delta_cell_option(ur, base_ur, true),
        ])
    });
    frame.render_widget(
        Table::new(
            rows,
            [
                Constraint::Percentage(38),
                Constraint::Percentage(31),
                Constraint::Percentage(31),
            ],
        )
        .header(Row::new(["BASELINE", "BPM", "INTERVAL UR"]).fg(DIM))
        .block(section("COMPARISON  /  SAME DIVISION + MODE")),
        area,
    );
}

fn render_history(frame: &mut Frame, app: &App, area: Rect) {
    if app.history.sessions().is_empty() {
        render_empty(
            frame,
            area,
            "NO SESSIONS YET",
            "Complete a run in the Session tab to build your archive.",
        );
        return;
    }
    if area.width < 92 {
        render_history_list(frame, app, area);
        return;
    }
    let [list, detail] =
        Layout::horizontal([Constraint::Percentage(43), Constraint::Percentage(57)])
            .spacing(1)
            .areas(area);
    render_history_list(frame, app, list);
    if let Some(record) = app.selected_record() {
        render_record_summary(frame, detail, record, false, app.config.chart_glyphs);
    }
}

fn render_history_list(frame: &mut Frame, app: &App, area: Rect) {
    let rows = app
        .history
        .sessions()
        .iter()
        .rev()
        .enumerate()
        .map(|(index, record)| {
            let badge = result_badge(app, index);
            Row::new(vec![
                record.timestamp.format("%m-%d %H:%M").to_string(),
                format!("{:.1}", record.bpm),
                format_optional(record.interval_ur),
                badge,
            ])
            .height(1)
        });
    let mut state = TableState::default();
    state.select(Some(app.history_selected));
    frame.render_stateful_widget(
        Table::new(
            rows,
            [
                Constraint::Length(12),
                Constraint::Length(8),
                Constraint::Length(9),
                Constraint::Min(4),
            ],
        )
        .header(Row::new(["WHEN", "BPM", "UR", ""]).fg(DIM))
        .row_highlight_style(Style::default().fg(TEXT).bg(DIM).bold())
        .highlight_symbol("▌ ")
        .block(section("SESSIONS  /  NEWEST FIRST")),
        area,
        &mut state,
    );
}

fn render_history_detail(frame: &mut Frame, app: &App, area: Rect) {
    let Some(record) = app.selected_record() else {
        render_empty(
            frame,
            area,
            "SESSION NOT FOUND",
            "Press Esc to return to History.",
        );
        return;
    };
    render_record_summary(frame, area, record, true, app.config.chart_glyphs);
}

fn render_record_summary(
    frame: &mut Frame,
    area: Rect,
    record: &SessionRecord,
    detailed: bool,
    glyphs: GlyphMode,
) {
    let [heading, heroes, facts, charts] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Length(6),
        Constraint::Length(4),
        Constraint::Min(6),
    ])
    .spacing(1)
    .areas(area);
    frame.render_widget(
        Paragraph::new(format!(
            "{}   {} taps   {}",
            record.timestamp.format("%Y-%m-%d %H:%M:%S"),
            record.target_taps,
            if record.strict_alternation {
                "strict"
            } else {
                "free"
            }
        ))
        .fg(DIM),
        heading,
    );
    let [speed, consistency] = Layout::horizontal([Constraint::Ratio(1, 2); 2])
        .spacing(1)
        .areas(heroes);
    render_hero(
        frame,
        speed,
        "SPEED",
        &format!("{:.1}", record.bpm),
        "BPM",
        false,
        BLUE,
    );
    render_hero(
        frame,
        consistency,
        "CONSISTENCY",
        &format_optional(record.interval_ur),
        "INTERVAL UR",
        false,
        CYAN,
    );
    frame.render_widget(
        Paragraph::new(vec![
            Line::raw(format!(
                "Duration  {}     TPS  {:.2}",
                format_duration(Duration::from_secs_f64(record.duration_seconds)),
                record.taps_per_second
            )),
            Line::styled(
                format!(
                    "Division  {}     Rejected  {}",
                    record.stream_type,
                    record.rejected_count()
                ),
                Style::default().fg(DIM),
            ),
        ]),
        facts,
    );
    let chart_areas = Layout::horizontal([Constraint::Ratio(1, 2); 2])
        .spacing(1)
        .split(charts);
    render_series_chart(
        frame,
        chart_areas[0],
        "PACE TRACE",
        &record.rolling_bpm,
        BLUE,
        None,
        chart_marker(glyphs),
    );
    render_series_chart(
        frame,
        chart_areas[1],
        "DEVIATION TRACE",
        &record.interval_deviation_ms,
        CYAN,
        Some(0.0),
        chart_marker(glyphs),
    );
    if !detailed {
        frame.render_widget(
            Paragraph::new("Enter  open detail")
                .fg(DIM)
                .alignment(Alignment::Right),
            heading,
        );
    }
}

fn render_trends(frame: &mut Frame, app: &App, area: Rect) {
    let records = trend_records(app);
    if records.is_empty() {
        render_empty(
            frame,
            area,
            "NO TREND DATA",
            "Complete sessions, then return here to see progress over time.",
        );
        return;
    }
    let compact = area.width < 86;
    let stats = app.history.statistics();
    let [filters, summary, charts, scatter] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Length(4),
        Constraint::Min(7),
        Constraint::Min(6),
    ])
    .spacing(1)
    .areas(area);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("RANGE  ", Style::default().fg(DIM)),
            Span::styled(
                range_name(app.trend_range),
                Style::default().fg(BLUE).bold(),
            ),
            Span::raw("       "),
            Span::styled("MODE  ", Style::default().fg(DIM)),
            Span::styled(mode_name(app.trend_mode), Style::default().fg(BLUE).bold()),
        ]))
        .block(section("FILTERS")),
        filters,
    );
    let summary_values = [
        ("BEST BPM", format_optional(stats.highest_bpm)),
        ("BEST UR", format_optional(stats.best_ur)),
        ("AVG BPM", format_optional(stats.average_bpm)),
        ("AVG UR", format_optional(stats.average_ur)),
        ("TOP TPS", format_optional(stats.highest_tps)),
        ("SESSIONS", stats.total_sessions.to_string()),
        ("TAPS", stats.total_taps.to_string()),
        (
            "PRACTICE",
            format_duration(Duration::from_secs_f64(stats.total_seconds)),
        ),
    ];
    render_summary_strip(frame, summary, &summary_values);
    let bpm: Vec<f64> = records.iter().map(|record| record.bpm).collect();
    let ur: Vec<f64> = records
        .iter()
        .filter_map(|record| record.interval_ur)
        .collect();
    let chart_areas = if compact {
        Layout::vertical([Constraint::Ratio(1, 2); 2]).split(charts)
    } else {
        Layout::horizontal([Constraint::Ratio(1, 2); 2])
            .spacing(1)
            .split(charts)
    };
    render_series_chart(
        frame,
        chart_areas[0],
        "BPM  /  PER SESSION",
        &bpm,
        BLUE,
        None,
        chart_marker(app.config.chart_glyphs),
    );
    render_series_chart(
        frame,
        chart_areas[1],
        "INTERVAL UR  /  PER SESSION",
        &ur,
        CYAN,
        None,
        chart_marker(app.config.chart_glyphs),
    );
    render_scatter(frame, scatter, &records);
}

fn render_scatter(frame: &mut Frame, area: Rect, records: &[&SessionRecord]) {
    let points: Vec<(f64, f64)> = records
        .iter()
        .filter_map(|record| record.interval_ur.map(|ur| (record.bpm, ur)))
        .collect();
    if points.is_empty() {
        frame.render_widget(
            Paragraph::new("Need sessions with Interval UR")
                .fg(DIM)
                .alignment(Alignment::Center)
                .block(section("SPEED × CONSISTENCY")),
            area,
        );
        return;
    }
    let x_min = points.iter().map(|(x, _)| *x).reduce(f64::min).unwrap();
    let x_max = points.iter().map(|(x, _)| *x).reduce(f64::max).unwrap();
    let y_min = points.iter().map(|(_, y)| *y).reduce(f64::min).unwrap();
    let y_max = points.iter().map(|(_, y)| *y).reduce(f64::max).unwrap();
    let data = Dataset::default()
        .marker(Marker::Braille)
        .graph_type(GraphType::Scatter)
        .style(Style::default().fg(MAGENTA))
        .data(&points);
    frame.render_widget(
        Chart::new(vec![data])
            .block(section("SPEED × CONSISTENCY"))
            .x_axis(
                Axis::default()
                    .bounds(padded(x_min, x_max))
                    .labels([format!("{x_min:.0}"), format!("{x_max:.0}")])
                    .style(Style::default().fg(DIM)),
            )
            .y_axis(
                Axis::default()
                    .bounds(padded(y_min, y_max))
                    .labels([format!("{y_min:.0}"), format!("{y_max:.0}")])
                    .style(Style::default().fg(DIM)),
            ),
        area,
    );
}

fn render_settings(frame: &mut Frame, app: &App, area: Rect) {
    let panel = center(area, area.width.min(88), area.height.min(22));
    let [input, defaults, appearance, data] = Layout::vertical([
        Constraint::Length(6),
        Constraint::Length(8),
        Constraint::Length(5),
        Constraint::Min(4),
    ])
    .spacing(1)
    .areas(panel);
    render_settings_group(
        frame,
        input,
        "INPUT",
        app.settings_row,
        0,
        &[
            ("Left tapping key", app.config.left_key.to_string()),
            ("Right tapping key", app.config.right_key.to_string()),
        ],
    );
    render_settings_group(
        frame,
        defaults,
        "SESSION DEFAULTS",
        app.settings_row,
        2,
        &[
            ("Tap target", app.config.default_tap_count.to_string()),
            ("Division", app.config.default_stream_type.to_string()),
            (
                "Mode",
                if app.config.default_strict_alternation {
                    "strict".into()
                } else {
                    "free".into()
                },
            ),
        ],
    );
    render_settings_group(
        frame,
        appearance,
        "APPEARANCE",
        app.settings_row,
        5,
        &[("Chart glyphs", app.config.chart_glyphs.to_string())],
    );
    let capability = if app.keyboard_enhanced {
        "repeat detection active"
    } else {
        "basic keyboard events"
    };
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled(
                capability,
                Style::default().fg(if app.keyboard_enhanced { GREEN } else { YELLOW }),
            ),
            Line::from(vec![
                Span::styled("C", Style::default().fg(BLUE).bold()),
                Span::raw(" clear history    "),
                Span::styled("R", Style::default().fg(BLUE).bold()),
                Span::raw(" reset settings"),
            ]),
        ])
        .block(section("DATA & INPUT STATUS")),
        data,
    );
}

fn render_settings_group(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    selected: usize,
    offset: usize,
    values: &[(&str, String)],
) {
    let rows = values.iter().enumerate().map(|(index, (label, value))| {
        let focused = selected == offset + index;
        Row::new(vec![
            if focused { "▌" } else { " " }.into(),
            (*label).into(),
            format!("‹ {value} ›"),
        ])
        .style(if focused {
            Style::default().fg(BLUE).bold()
        } else {
            Style::default().fg(TEXT)
        })
    });
    frame.render_widget(
        Table::new(
            rows,
            [
                Constraint::Length(2),
                Constraint::Percentage(55),
                Constraint::Min(14),
            ],
        )
        .block(section(title)),
        area,
    );
}

fn render_under_help(frame: &mut Frame, app: &App, area: Rect, now: Instant) {
    match app.previous_screen {
        Screen::Setup => render_setup(frame, app, area),
        Screen::Results => render_results(frame, app, area),
        Screen::History => render_history(frame, app, area),
        Screen::HistoryDetail => render_history_detail(frame, app, area),
        Screen::Trends => render_trends(frame, app, area),
        Screen::Settings => render_settings(frame, app, area),
        Screen::Armed => render_armed(frame, app, area),
        Screen::Active => render_live(frame, app, area, now),
        Screen::Help => {}
    }
}

fn render_help(frame: &mut Frame) {
    let area = center(frame.area(), frame.area().width.min(68), 17);
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled("NAVIGATION", Style::default().fg(BLUE).bold()),
            Line::raw("Tab / Shift+Tab    move between top-level tabs"),
            Line::raw("Arrow keys / HJKL  move focus and change values"),
            Line::raw("Enter               select, start, or open detail"),
            Line::raw("?                   open or close this overlay"),
            Line::raw("Esc                 back or cancel"),
            Line::raw(""),
            Line::styled("SESSION", Style::default().fg(BLUE).bold()),
            Line::raw("R retry · D delete detail · M trend mode · W trend range"),
            Line::raw(""),
            Line::styled(
                format!("PACE uses the latest {ROLLING_INTERVALS} accepted intervals."),
                Style::default().fg(DIM),
            ),
            Line::styled(
                "Interval UR measures spacing consistency, not beatmap hit error.",
                Style::default().fg(DIM),
            ),
        ])
        .wrap(Wrap { trim: true })
        .block(
            Block::bordered()
                .title(" HELP ")
                .border_style(Style::default().fg(BLUE))
                .style(Style::default().bg(BG)),
        ),
        area,
    );
}

fn render_custom_modal(frame: &mut Frame, app: &App) {
    let area = center(frame.area(), 52, 8);
    frame.render_widget(Clear, area);
    let input = app.custom_input.as_deref().unwrap_or("");
    let error = app.custom_error.as_deref().unwrap_or("2 to 100000 taps");
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled(format!("> {input}_"), Style::default().fg(TEXT).bold()),
            Line::raw(""),
            Line::styled(
                error,
                Style::default().fg(if app.custom_error.is_some() { RED } else { DIM }),
            ),
            Line::styled("Enter confirm   Esc cancel", Style::default().fg(DIM)),
        ])
        .alignment(Alignment::Center)
        .block(modal(" CUSTOM TAP TARGET ")),
        area,
    );
}

fn render_capture_modal(frame: &mut Frame, app: &App) {
    let area = center(frame.area(), 52, 7);
    frame.render_widget(Clear, area);
    let side = if app.capture_target == Some(CaptureTarget::Left) {
        "left"
    } else {
        "right"
    };
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled(
                format!("Press the new {side} tapping key"),
                Style::default().fg(TEXT).bold(),
            ),
            Line::raw(""),
            Line::styled("Esc cancel", Style::default().fg(DIM)),
        ])
        .alignment(Alignment::Center)
        .block(modal(" CAPTURE KEY ")),
        area,
    );
}

fn render_dialog(frame: &mut Frame, dialog: Dialog) {
    let area = center(frame.area(), 54, 7);
    frame.render_widget(Clear, area);
    let text = match dialog {
        Dialog::CancelSession => "Cancel this session?",
        Dialog::DeleteSession => "Delete this history entry?",
        Dialog::ClearHistory => "Clear all session history?",
        Dialog::ResetSettings => "Reset every setting to its default?",
    };
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled(text, Style::default().fg(TEXT).bold()),
            Line::raw(""),
            Line::from(vec![
                Span::styled("Y / Enter", Style::default().fg(RED).bold()),
                Span::raw(" confirm    "),
                Span::styled("N / Esc", Style::default().fg(BLUE).bold()),
                Span::raw(" keep"),
            ]),
        ])
        .alignment(Alignment::Center)
        .block(modal(" CONFIRM ")),
        area,
    );
}

fn render_status(frame: &mut Frame, app: &App, area: Rect, now: Instant) {
    if let Some(status) = app.visible_status(now) {
        frame.render_widget(
            Paragraph::new(status).fg(BLUE).alignment(Alignment::Center),
            area,
        );
    }
}

fn render_footer(frame: &mut Frame, app: &App, area: Rect) {
    let hints = match app.screen {
        Screen::Setup => vec![
            ("Tab", "next tab"),
            ("←→", "focus"),
            ("↑↓", "change"),
            ("Enter", "start"),
            ("?", "help"),
            ("Q", "quit"),
        ],
        Screen::Armed => vec![("Z / X", "begin"), ("Esc", "cancel")],
        Screen::Active => vec![("Esc", "cancel run")],
        Screen::Results => vec![
            ("R", "retry"),
            ("Enter", "view detail"),
            ("Esc", "setup"),
            ("Q", "quit"),
        ],
        Screen::History => vec![
            ("Tab", "next tab"),
            ("↑↓", "select"),
            ("Enter", "detail"),
            ("?", "help"),
        ],
        Screen::HistoryDetail => vec![("Esc", "list"), ("D", "delete"), ("?", "help")],
        Screen::Trends => vec![
            ("Tab", "next tab"),
            ("W", "range"),
            ("M", "mode"),
            ("?", "help"),
        ],
        Screen::Settings => vec![
            ("Tab", "next tab"),
            ("↑↓", "focus"),
            ("←→", "change"),
            ("Enter", "edit"),
        ],
        Screen::Help => vec![("? / Esc", "close help")],
    };
    let mut spans = Vec::new();
    for (index, (key, action)) in hints.into_iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("   "));
        }
        spans.push(Span::styled(
            format!(" {key} "),
            Style::default().fg(BG).bg(DIM).bold(),
        ));
        spans.push(Span::styled(format!(" {action}"), Style::default().fg(DIM)));
    }
    frame.render_widget(
        Paragraph::new(Line::from(spans))
            .alignment(Alignment::Center)
            .block(
                Block::new()
                    .borders(Borders::TOP)
                    .border_style(Style::default().fg(DIM)),
            ),
        area,
    );
}

fn render_summary_strip(frame: &mut Frame, area: Rect, values: &[(&str, String)]) {
    let targets = Layout::horizontal(vec![
        Constraint::Ratio(1, values.len() as u32);
        values.len()
    ])
    .split(area);
    for ((label, value), target) in values.iter().zip(targets.iter()) {
        frame.render_widget(
            Paragraph::new(vec![
                Line::styled(*label, Style::default().fg(DIM)),
                Line::styled(value, Style::default().fg(TEXT).bold()),
            ])
            .alignment(Alignment::Center),
            *target,
        );
    }
}

fn render_empty(frame: &mut Frame, area: Rect, title: &str, detail: &str) {
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled(title, Style::default().fg(BLUE).bold()),
            Line::raw(""),
            Line::styled(detail, Style::default().fg(DIM)),
            Line::raw(""),
            Line::styled("Tab returns to Session", Style::default().fg(DIM)),
        ])
        .alignment(Alignment::Center),
        center(area, area.width.min(68), 7),
    );
}

fn render_too_small(frame: &mut Frame, area: Rect) {
    frame.render_widget(
        Paragraph::new(format!(
            "TIRAMISU\n\nTerminal too small: {}×{}\nResize to at least 52×18",
            area.width, area.height
        ))
        .fg(TEXT)
        .alignment(Alignment::Center),
        area,
    );
}

fn trend_records(app: &App) -> Vec<&SessionRecord> {
    let mut values: Vec<&SessionRecord> = app
        .history
        .sessions()
        .iter()
        .filter(|record| match app.trend_mode {
            TrendMode::All => true,
            TrendMode::Free => !record.strict_alternation,
            TrendMode::Strict => record.strict_alternation,
        })
        .collect();
    if let Some(limit) = app.trend_range.limit() {
        let start = values.len().saturating_sub(limit);
        values = values[start..].to_vec();
    }
    values
}

fn result_badge(app: &App, selected: usize) -> String {
    let Some(record) = app.history.sessions().iter().rev().nth(selected) else {
        return String::new();
    };
    let older: Vec<&SessionRecord> = app
        .history
        .sessions()
        .iter()
        .rev()
        .skip(selected + 1)
        .filter(|value| {
            value.stream_type == record.stream_type
                && value.strict_alternation == record.strict_alternation
        })
        .collect();
    if older.iter().all(|value| record.bpm > value.bpm) {
        "PB".into()
    } else {
        String::new()
    }
}

fn delta_cell(current: f64, baseline: Option<f64>, lower_better: bool) -> Cell<'static> {
    let Some(base) = baseline else {
        return Cell::from("No baseline").fg(DIM);
    };
    let absolute = current - base;
    let percent = percent_change(current, base).unwrap_or(0.0);
    let better = if lower_better {
        absolute < 0.0
    } else {
        absolute > 0.0
    };
    Cell::from(format!("{base:.1}  {absolute:+.1}  {percent:+.1}%")).fg(
        if absolute.abs() < f64::EPSILON {
            DIM
        } else if better {
            GREEN
        } else {
            RED
        },
    )
}

fn delta_cell_option(
    current: Option<f64>,
    baseline: Option<f64>,
    lower_better: bool,
) -> Cell<'static> {
    match current {
        Some(value) => delta_cell(value, baseline, lower_better),
        None => Cell::from("Not enough taps").fg(DIM),
    }
}

fn section(title: &str) -> Block<'_> {
    Block::bordered()
        .title(format!(" {title} "))
        .border_style(Style::default().fg(DIM))
        .style(Style::default().bg(BG).fg(TEXT))
}
fn modal(title: &str) -> Block<'_> {
    Block::bordered()
        .title(title)
        .border_style(Style::default().fg(BLUE))
        .style(Style::default().bg(BG).fg(TEXT))
}

fn center(area: Rect, width: u16, height: u16) -> Rect {
    let [_, middle, _] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(width.min(area.width)),
        Constraint::Fill(1),
    ])
    .areas(area);
    let [_, centered, _] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(height.min(area.height)),
        Constraint::Fill(1),
    ])
    .areas(middle);
    centered
}

fn padded(min: f64, max: f64) -> [f64; 2] {
    let padding = ((max - min).abs() * 0.1).max(1.0);
    [min - padding, max + padding]
}
fn format_optional(value: Option<f64>) -> String {
    value
        .map(|number| format!("{number:.2}"))
        .unwrap_or_else(|| "--".into())
}
fn format_duration(value: Duration) -> String {
    let seconds = value.as_secs();
    if seconds >= 60 {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    } else {
        format!("{:.2}s", value.as_secs_f64())
    }
}
fn range_name(value: TrendRange) -> &'static str {
    match value {
        TrendRange::Ten => "10",
        TrendRange::TwentyFive => "25",
        TrendRange::Fifty => "50",
        TrendRange::All => "ALL",
    }
}
fn mode_name(value: TrendMode) -> &'static str {
    match value {
        TrendMode::All => "ALL",
        TrendMode::Free => "FREE",
        TrendMode::Strict => "STRICT",
    }
}
fn tap_preset(value: usize) -> bool {
    [100, 200, 500].contains(&value)
}

fn chart_marker(mode: GlyphMode) -> Marker {
    match mode {
        GlyphMode::Ascii => Marker::Dot,
        GlyphMode::Auto | GlyphMode::Unicode => Marker::Braille,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{backend::TestBackend, Terminal};

    fn buffer_text(app: &App, width: u16, height: u16) -> String {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| render(frame, app, Instant::now()))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn setup_renders_control_strip_and_tabs_at_regular_size() {
        let app = App::test_app();
        let text = buffer_text(&app, 100, 30);
        assert!(text.contains("TIRAMISU"));
        assert!(text.contains("SESSION"));
        assert!(text.contains("TAP TARGET"));
        assert!(text.contains("START SESSION"));
    }

    #[test]
    fn setup_fits_the_minimum_terminal_size() {
        let app = App::test_app();
        let text = buffer_text(&app, 52, 18);
        assert!(!text.contains("too small"), "{text}");
        for expected in ["TAP TARGET", "DIVISION", "MODE", "START SESSION"] {
            assert!(text.contains(expected), "missing {expected}:\n{text}");
        }
    }

    #[test]
    fn setup_shows_arrows_only_on_the_focused_control() {
        let mut app = App::test_app();
        for focus in 0..3 {
            app.setup_control = focus;
            for (width, height) in [(52, 18), (80, 24), (120, 40)] {
                let text = buffer_text(&app, width, height);
                assert_eq!(text.matches('▲').count(), 1, "{width}×{height}:\n{text}");
                assert_eq!(text.matches('▼').count(), 1, "{width}×{height}:\n{text}");
            }
        }
    }

    #[test]
    fn setup_footer_describes_the_controls() {
        let app = App::test_app();
        let text = buffer_text(&app, 100, 30);
        assert!(text.contains("←→  focus"), "{text}");
        assert!(text.contains("↑↓  change"), "{text}");
    }

    #[test]
    fn empty_history_has_guided_state() {
        let mut app = App::test_app();
        app.screen = Screen::History;
        app.active_tab = crate::app::Tab::History;
        let text = buffer_text(&app, 100, 30);
        assert!(text.contains("NO SESSIONS YET"));
    }

    #[test]
    fn too_small_state_reports_actual_dimensions() {
        let app = App::test_app();
        let text = buffer_text(&app, 40, 12);
        assert!(text.contains("40×12"));
    }
}
