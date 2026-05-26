use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};

use crate::{
    app::App,
    system::gpu::GpuRow,
    util::{bar, fmt_bytes_pair},
};

pub fn draw(f: &mut Frame, app: &App, area: Rect) {
    let snapshot = app.gpu.lock().map(|g| g.clone()).unwrap_or_default();
    // vram is the widest line: leading + label + brackets + bar + space +
    // "999.9 / 999.9 GB" (~16). Compute bar_w against that worst case so
    // vram doesn't overflow the panel.
    //
    //   2 border + 1 leading + 6 label + 1 space + ▕ + ▏ + 1 space
    //   + 16 bytes_pair = 28 chars of fixed overhead
    let bar_w = area.width.saturating_sub(28).max(2);
    let interior_w = area.width.saturating_sub(4) as usize;

    let mut lines: Vec<Line> = Vec::new();

    if snapshot.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled(
                "N/A (no GPU adapter reported by wgpu — driver missing?)",
                Style::default().fg(Color::DarkGray),
            ),
        ]));
    } else {
        for g in &snapshot {
            lines.push(Line::from(vec![
                Span::raw(" "),
                Span::styled(
                    truncate(&g.name, interior_w.max(8)),
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
            ]));
            lines.push(Line::from(vec![
                Span::raw(" "),
                Span::styled(
                    truncate(
                        &format!("{} · {}", g.device_type, g.backend),
                        interior_w.max(8),
                    ),
                    Style::default().fg(Color::DarkGray),
                ),
            ]));

            lines.push(usage_line(g, bar_w));
            lines.push(vram_line(g, bar_w));
            lines.push(temperature_line(g));
            lines.push(Line::from(""));
        }
    }

    let p = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::DarkGray))
            .title(Span::styled(" gpu ", Style::default().fg(Color::Cyan))),
    );
    f.render_widget(p, area);
}

fn usage_line(g: &GpuRow, bar_w: u16) -> Line<'static> {
    match g.usage {
        Some(u) => {
            let (fill, empty) = bar((u / 100.0) as f64, bar_w);
            Line::from(vec![
                Span::raw(" "),
                label("usage"),
                bracket_open(),
                Span::styled(fill, Style::default().fg(level_color(u))),
                Span::styled(empty, Style::default().fg(Color::DarkGray)),
                bracket_close(),
                Span::raw(" "),
                Span::styled(format!("{:>5.1}%", u), Style::default().fg(Color::White)),
            ])
        }
        None => na_line("usage", unsupported_reason(g, "live usage")),
    }
}

fn vram_line(g: &GpuRow, bar_w: u16) -> Line<'static> {
    match (g.vram_used, g.vram_total) {
        (Some(used), Some(total)) if total > 0 => {
            let ratio = used as f64 / total as f64;
            let (fill, empty) = bar(ratio, bar_w);
            Line::from(vec![
                Span::raw(" "),
                label("vram"),
                bracket_open(),
                Span::styled(fill, Style::default().fg(Color::Magenta)),
                Span::styled(empty, Style::default().fg(Color::DarkGray)),
                bracket_close(),
                Span::raw(" "),
                Span::styled(
                    fmt_bytes_pair(used, total),
                    Style::default().fg(Color::White),
                ),
            ])
        }
        _ => na_line("vram", unsupported_reason(g, "vram stats")),
    }
}

fn temperature_line(g: &GpuRow) -> Line<'static> {
    match g.temperature_c {
        Some(t) => {
            let color = if t > 85 {
                Color::Red
            } else if t > 70 {
                Color::Yellow
            } else {
                Color::Green
            };
            Line::from(vec![
                Span::raw(" "),
                label("temp"),
                Span::styled(format!("{} °C", t), Style::default().fg(color)),
            ])
        }
        None => na_line("temp", unsupported_reason(g, "temperature")),
    }
}

fn na_line(label_text: &str, reason: String) -> Line<'static> {
    Line::from(vec![
        Span::raw(" "),
        label(label_text),
        Span::styled(
            format!("N/A ({})", reason),
            Style::default().fg(Color::DarkGray),
        ),
    ])
}

fn label(s: &str) -> Span<'static> {
    Span::styled(format!("{:<6}", s), Style::default().fg(Color::DarkGray))
}

fn bracket_open() -> Span<'static> {
    Span::styled("▕", Style::default().fg(Color::DarkGray))
}

fn bracket_close() -> Span<'static> {
    Span::styled("▏", Style::default().fg(Color::DarkGray))
}

fn level_color(pct: f32) -> Color {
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

fn unsupported_reason(g: &GpuRow, what: &str) -> String {
    if g.is_nvidia() {
        if !cfg!(feature = "nvidia") {
            format!(
                "{} needs NVIDIA + nvml (compiled without `nvidia` feature)",
                what
            )
        } else {
            format!("{} unavailable (NVML init failed)", what)
        }
    } else if g.is_amd() {
        if cfg!(target_os = "linux") {
            format!("{} not exposed by amdgpu sysfs on this card/kernel", what)
        } else {
            format!("AMD {} only supported on Linux (amdgpu sysfs)", what)
        }
    } else if g.is_intel() {
        format!("{} not supported for Intel GPUs", what)
    } else {
        format!("{} not supported for this vendor", what)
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
