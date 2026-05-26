use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Paragraph, Row, Table},
};

use crate::{
    app::App,
    util::{bar, fmt_bytes, fmt_speed},
};

pub fn draw(f: &mut Frame, app: &App, area: Rect) {
    // Pick a layout that fits the current width.
    if area.width < 80 {
        // Two columns: cpu + memory. Network drops off (rare on narrow screens).
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
            .split(area);
        draw_cpu(f, app, cols[0]);
        draw_memory(f, app, cols[1]);
        return;
    }

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(40),
            Constraint::Percentage(30),
            Constraint::Percentage(30),
        ])
        .split(area);

    draw_cpu(f, app, cols[0]);
    draw_memory(f, app, cols[1]);
    draw_network(f, app, cols[2]);
}

fn draw_cpu(f: &mut Frame, app: &App, area: Rect) {
    let cpus = app.sys.cpus();
    let n_meters = cpus.len() + 1; // +1 for the aggregate "all" bar
    let max_rows = area.height.saturating_sub(2) as usize;
    let inner_w = area.width.saturating_sub(2);

    // Choose column count htop-style: only multi-column when (a) the panel
    // is too short to fit every core vertically AND (b) the panel is wide
    // enough that each column can still render a useful bar.
    const MIN_COL_W: u16 = 17; // 1 + 4 (label) + 1 + 2 (brackets) + 2 (bar) + 1 + 6 (percent)
    let max_cols_by_width = (inner_w / MIN_COL_W).max(1) as usize;
    let needed_cols = if max_rows == 0 {
        1
    } else {
        n_meters.div_ceil(max_rows)
    };
    let cols = needed_cols.min(max_cols_by_width).max(1);

    let per_col_w = inner_w / cols as u16;
    // Long label "core 12" when there's room; compact "c12" otherwise.
    let label_w: u16 = if per_col_w >= 23 { 8 } else { 4 };
    let bar_w = per_col_w.saturating_sub(1 + label_w + 1 + 2 + 1 + 6).max(2);

    let global = app.sys.global_cpu_info().cpu_usage();

    // Distribute meters column-major: fill column 0 top-to-bottom first,
    // then column 1, etc. Matches the reading order people expect from htop.
    let rows_per_col = n_meters.div_ceil(cols);
    let displayable_rows = rows_per_col.min(max_rows);

    let mut grid: Vec<Vec<Line<'static>>> = vec![Vec::with_capacity(displayable_rows); cols];
    let mut hidden = 0usize;
    for i in 0..n_meters {
        let col = i / rows_per_col;
        let row = i % rows_per_col;
        if row >= displayable_rows {
            hidden += 1;
            continue;
        }
        let (text, pct, bold) = if i == 0 {
            ("all".to_string(), global, true)
        } else {
            let n = i - 1;
            let text = if label_w == 8 {
                format!("core {:>2}", n)
            } else {
                format!("c{:>2}", n)
            };
            (text, cpus[n].cpu_usage(), false)
        };
        let padded = format!("{:<w$}", text, w = label_w as usize);
        grid[col].push(meter(&padded, pct, bar_w, bold));
    }

    // Stitch columns row-by-row. The leading space inside each meter doubles
    // as the gutter between columns, so no extra spacing is needed here.
    let mut lines: Vec<Line<'static>> = Vec::with_capacity(displayable_rows);
    for r in 0..displayable_rows {
        let mut spans: Vec<Span<'static>> = Vec::new();
        for col_lines in &grid {
            if let Some(l) = col_lines.get(r) {
                spans.extend(l.spans.iter().cloned());
            }
        }
        lines.push(Line::from(spans));
    }

    if hidden > 0
        && let Some(last) = lines.last_mut()
    {
        last.spans.push(Span::styled(
            format!("  (+{} hidden)", hidden),
            Style::default().fg(Color::DarkGray),
        ));
    }

    let p = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::DarkGray))
            .title(Span::styled(" cpu ", Style::default().fg(Color::Cyan))),
    );
    f.render_widget(p, area);
}

fn meter(label: &str, pct: f32, width: u16, bold_label: bool) -> Line<'static> {
    let (fill, empty) = bar((pct / 100.0) as f64, width);
    let fill_color = level(pct);
    let label_style = if bold_label {
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    Line::from(vec![
        Span::raw(" "),
        Span::styled(label.to_string(), label_style),
        Span::raw(" "),
        Span::styled("▕", Style::default().fg(Color::DarkGray)),
        Span::styled(fill, Style::default().fg(fill_color)),
        Span::styled(empty, Style::default().fg(Color::DarkGray)),
        Span::styled("▏", Style::default().fg(Color::DarkGray)),
        Span::raw(" "),
        Span::styled(format!("{:>5.1}%", pct), Style::default().fg(Color::White)),
    ])
}

fn level(pct: f32) -> Color {
    if pct > 85.0 {
        Color::Red
    } else if pct > 60.0 {
        Color::Yellow
    } else if pct > 20.0 {
        Color::Green
    } else {
        Color::DarkGray
    }
}

fn draw_memory(f: &mut Frame, app: &App, area: Rect) {
    let total_mem = app.sys.total_memory();
    let used_mem = app.sys.used_memory();
    let total_swap = app.sys.total_swap();
    let used_swap = app.sys.used_swap();

    let mem_pct = ratio_pct(used_mem, total_mem);
    let swap_pct = ratio_pct(used_swap, total_swap);

    // Show absolute "used / total" only if there's room.
    let with_absolute = area.width >= 38;
    // 2 border + 9 label + 1 space + 2 brackets + 1 space + 7 percent (+ values when wide)
    let fixed = 2 + 9 + 1 + 2 + 1 + 7 + if with_absolute { 22 } else { 0 };
    let bar_w = area.width.saturating_sub(fixed).max(4);

    let lines = vec![
        Line::from(""),
        bar_line("memory", mem_pct, bar_w, used_mem, total_mem, with_absolute),
        Line::from(""),
        bar_line(
            "swap",
            swap_pct,
            bar_w,
            used_swap,
            total_swap,
            with_absolute,
        ),
        Line::from(""),
        Line::from(vec![
            Span::raw("  "),
            Span::styled(
                format!("available  {}", fmt_bytes(app.sys.available_memory())),
                Style::default().fg(Color::DarkGray),
            ),
        ]),
    ];

    let p = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::DarkGray))
            .title(Span::styled(" memory ", Style::default().fg(Color::Cyan))),
    );
    f.render_widget(p, area);
}

fn bar_line(
    label: &str,
    pct_val: f32,
    width: u16,
    used: u64,
    total: u64,
    show_absolute: bool,
) -> Line<'static> {
    let (fill, empty) = bar((pct_val / 100.0) as f64, width);
    let fill_color = level(pct_val);
    let mut spans = vec![
        Span::raw(" "),
        Span::styled(format!("{:<8}", label), Style::default().fg(Color::Cyan)),
        Span::raw(" "),
        Span::styled("▕", Style::default().fg(Color::DarkGray)),
        Span::styled(fill, Style::default().fg(fill_color)),
        Span::styled(empty, Style::default().fg(Color::DarkGray)),
        Span::styled("▏", Style::default().fg(Color::DarkGray)),
        Span::raw(" "),
        Span::styled(
            format!("{:>5.1}%", pct_val),
            Style::default().fg(Color::White),
        ),
    ];
    if show_absolute {
        spans.push(Span::raw("  "));
        spans.push(Span::styled(
            format!("{} / {}", fmt_bytes(used), fmt_bytes(total)),
            Style::default().fg(Color::Gray),
        ));
    }
    Line::from(spans)
}

fn ratio_pct(used: u64, total: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        (used as f64 * 100.0 / total as f64) as f32
    }
}

fn draw_network(f: &mut Frame, app: &App, area: Rect) {
    let header_style = Style::default()
        .fg(Color::DarkGray)
        .add_modifier(Modifier::BOLD);
    let header = Row::new(vec![
        Cell::from("interface").style(header_style),
        Cell::from("download").style(header_style),
        Cell::from("upload").style(header_style),
    ])
    .height(1);

    let mut sorted: Vec<_> = app.ifaces.values().collect();
    sorted.sort_by_key(|s| std::cmp::Reverse(s.rx_speed + s.tx_speed));

    let rows: Vec<Row> = sorted
        .iter()
        .take(area.height.saturating_sub(3) as usize)
        .map(|s| {
            Row::new(vec![
                Cell::from(truncate(&s.name, 18)).style(Style::default().fg(Color::Gray)),
                Cell::from(fmt_speed(s.rx_speed))
                    .style(Style::default().fg(speed_color(s.rx_speed))),
                Cell::from(fmt_speed(s.tx_speed))
                    .style(Style::default().fg(speed_color(s.tx_speed))),
            ])
            .height(1)
        })
        .collect();

    let total_rx: u64 = app.ifaces.values().map(|s| s.rx_speed).sum();
    let total_tx: u64 = app.ifaces.values().map(|s| s.tx_speed).sum();

    let mut all_rows = rows;
    all_rows.push(
        Row::new(vec![
            Cell::from("total").style(Style::default().fg(Color::Cyan)),
            Cell::from(fmt_speed(total_rx)).style(Style::default().fg(Color::Green)),
            Cell::from(fmt_speed(total_tx)).style(Style::default().fg(Color::Yellow)),
        ])
        .height(1),
    );

    let table = Table::new(
        all_rows,
        [
            Constraint::Min(8),
            Constraint::Length(13),
            Constraint::Length(13),
        ],
    )
    .header(header)
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::DarkGray))
            .title(Span::styled(" network ", Style::default().fg(Color::Cyan))),
    )
    .column_spacing(1);
    f.render_widget(table, area);
}

fn speed_color(bps: u64) -> Color {
    if bps > 1_000_000 {
        Color::Green
    } else if bps > 0 {
        Color::Gray
    } else {
        Color::DarkGray
    }
}

fn truncate(s: &str, w: usize) -> String {
    if s.chars().count() <= w {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(w.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
