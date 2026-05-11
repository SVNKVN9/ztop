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
    let label_w: u16 = 8; // " all    " / " core 12"
    // 2 border + label + 1 space + 2 brackets + 1 space + 7 percent
    let bar_w = area
        .width
        .saturating_sub(2 + label_w + 1 + 2 + 1 + 7)
        .max(4);

    // How many cores can we fit? Use the remaining vertical space.
    let max_rows = area.height.saturating_sub(2) as usize;
    let global = app.sys.global_cpu_info().cpu_usage();

    let mut lines: Vec<Line> = Vec::with_capacity(max_rows);
    lines.push(meter("all", global, bar_w, true));

    for (i, c) in cpus.iter().enumerate() {
        if lines.len() >= max_rows {
            break;
        }
        let label = format!("core {:>2}", i);
        lines.push(meter(&label, c.cpu_usage(), bar_w, false));
    }

    if cpus.len() + 1 > max_rows && !lines.is_empty() {
        // Note that some cores are hidden when the panel is short.
        let hidden = cpus.len() + 1 - max_rows;
        if let Some(last) = lines.last_mut() {
            last.spans.push(Span::styled(
                format!("  (+{} hidden)", hidden),
                Style::default().fg(Color::DarkGray),
            ));
        }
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
        Span::styled(format!("{:<7}", label), label_style),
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
    sorted.sort_by(|a, b| (b.rx_speed + b.tx_speed).cmp(&(a.rx_speed + a.tx_speed)));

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
