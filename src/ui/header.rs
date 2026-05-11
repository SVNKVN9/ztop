use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};

#[cfg(not(windows))]
use sysinfo::System;

use crate::{app::App, util::fmt_uptime};

pub fn draw(f: &mut Frame, app: &App, area: Rect) {
    let wide = area.width >= 110;
    #[cfg(not(windows))]
    let medium = area.width >= 80;

    let mut spans: Vec<Span> = vec![
        Span::raw("  "),
        Span::styled(
            "Ztop",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        gap(),
        dim("uptime "),
        white(&fmt_uptime(app.uptime_secs())),
    ];

    // Load average is a Unix-y concept. Windows has no equivalent
    // (sysinfo returns zeros), so we hide the slot entirely.
    #[cfg(not(windows))]
    if medium {
        let load = System::load_average();
        spans.extend([
            gap(),
            dim("load average "),
            white(&format!(
                "{:.2} {:.2} {:.2}",
                load.one, load.five, load.fifteen
            )),
        ]);
    }

    spans.extend([
        gap(),
        white(&app.processes.len().to_string()),
        dim(" processes"),
    ]);

    if wide {
        spans.extend([gap(), dim(&format!("tick #{}", app.tick))]);
    }

    let p = Paragraph::new(Line::from(spans))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::DarkGray)),
        )
        .alignment(Alignment::Left);
    f.render_widget(p, area);
}

fn gap() -> Span<'static> {
    Span::raw("    ")
}

fn dim(s: &str) -> Span<'static> {
    Span::styled(s.to_string(), Style::default().fg(Color::DarkGray))
}

fn white(s: &str) -> Span<'static> {
    Span::styled(s.to_string(), Style::default().fg(Color::White))
}
