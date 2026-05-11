use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};

use crate::app::{App, Mode};

pub fn draw(f: &mut Frame, app: &App, area: Rect) {
    let line = match app.mode {
        Mode::Search => prompt_line("search:", &app.prompt_input, "Enter=jump  Esc=cancel"),
        Mode::Filter => prompt_line("filter:", &app.prompt_input, "Esc=close"),
        Mode::SignalPrompt => {
            prompt_line("signal #:", &app.prompt_input, "9=KILL 15=TERM  Esc=cancel")
        }
        Mode::RenicePrompt => prompt_line("nice:", &app.prompt_input, "-20..19  Esc=cancel"),
        Mode::ConfirmKill => Line::from(vec![
            Span::styled(
                "  kill selected process? ",
                Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "[y]",
                Style::default()
                    .fg(Color::Green)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" yes   "),
            Span::styled(
                "[any]",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" cancel"),
        ]),
        Mode::Normal => help_line(app, area.width),
    };

    let border = match app.mode {
        Mode::ConfirmKill => Color::Red,
        Mode::Search | Mode::Filter | Mode::SignalPrompt | Mode::RenicePrompt => Color::Yellow,
        Mode::Normal => Color::DarkGray,
    };

    let p = Paragraph::new(line)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(border)),
        )
        .alignment(Alignment::Left);
    f.render_widget(p, area);
}

fn prompt_line(label: &str, input: &str, hint: &str) -> Line<'static> {
    Line::from(vec![
        Span::raw("  "),
        Span::styled(
            label.to_string(),
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        Span::styled(input.to_string(), Style::default().fg(Color::White)),
        Span::styled("█", Style::default().fg(Color::Yellow)),
        Span::raw("    "),
        Span::styled(hint.to_string(), Style::default().fg(Color::DarkGray)),
    ])
}

fn help_line(app: &App, width: u16) -> Line<'static> {
    if let Some((msg, _)) = &app.message {
        return Line::from(vec![
            Span::raw("  "),
            Span::styled(
                msg.clone(),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
        ]);
    }

    let key = |k: &str| {
        Span::styled(
            k.to_string(),
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
    };
    let lbl = |s: &str| Span::styled(s.to_string(), Style::default().fg(Color::Gray));
    let gap = || Span::raw("   ");

    // Verbose set — drop labels as the terminal narrows.
    let entries: &[(&str, &str, u8)] = &[
        ("q", " quit", 0),
        ("↑↓", " select", 0),
        ("/", " search", 0),
        ("\\", " filter", 0),
        ("s", " sort", 0),
        ("r", " reverse", 1),
        ("t", " tree", 0),
        ("c", " category", 1),
        ("F9", " kill", 0),
        ("F7", " nice", 2),
        ("F8", " signal", 2),
    ];

    // priority threshold: 0 always shown, 1 if width>=110, 2 if width>=140
    let mut spans: Vec<Span> = vec![Span::raw("  ")];
    let mut first = true;
    for &(k, l, pri) in entries {
        let keep = match pri {
            0 => true,
            1 => width >= 110,
            _ => width >= 140,
        };
        if !keep {
            continue;
        }
        if !first {
            spans.push(gap());
        }
        first = false;
        spans.push(key(k));
        spans.push(lbl(l));
    }
    Line::from(spans)
}
