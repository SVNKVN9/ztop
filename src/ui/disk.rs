use ratatui::{
    Frame,
    layout::{Constraint, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Row, Table},
};

use crate::{
    app::App,
    system::disk::kind_label,
    util::{bar, fmt_bytes},
};

pub fn draw(f: &mut Frame, app: &App, area: Rect) {
    // Decide which columns we can afford at this width.
    let show_fs = area.width >= 60;
    let show_type = area.width >= 50;
    let show_absolute = area.width >= 70;

    let header_style = Style::default()
        .fg(Color::DarkGray)
        .add_modifier(Modifier::BOLD);

    let mut header_cells = vec![Cell::from("mount").style(header_style)];
    if show_fs {
        header_cells.push(Cell::from("filesystem").style(header_style));
    }
    if show_type {
        header_cells.push(Cell::from("type").style(header_style));
    }
    if show_absolute {
        header_cells.push(Cell::from("used").style(header_style));
        header_cells.push(Cell::from("total").style(header_style));
    }
    header_cells.push(Cell::from("used %").style(header_style));
    header_cells.push(Cell::from("usage").style(header_style));
    let header = Row::new(header_cells).height(1);

    let mut widths: Vec<Constraint> = vec![Constraint::Length(14)];
    let mut fixed: u16 = 2 + 14;
    if show_fs {
        widths.push(Constraint::Length(11));
        fixed += 1 + 11;
    }
    if show_type {
        widths.push(Constraint::Length(8));
        fixed += 1 + 8;
    }
    if show_absolute {
        widths.push(Constraint::Length(12));
        widths.push(Constraint::Length(12));
        fixed += 1 + 12 + 1 + 12;
    }
    widths.push(Constraint::Length(7));
    fixed += 1 + 7;
    widths.push(Constraint::Min(8));

    let bar_w = area.width.saturating_sub(fixed + 3).max(4);

    let rows: Vec<Row> = app
        .disk_rows
        .iter()
        .take(area.height.saturating_sub(3) as usize)
        .map(|d| {
            let pct = if d.total > 0 {
                (d.used as f64 * 100.0 / d.total as f64) as f32
            } else {
                0.0
            };
            let fill_color = if pct > 90.0 {
                Color::Red
            } else if pct > 75.0 {
                Color::Yellow
            } else {
                Color::Green
            };
            let (fill, empty) = bar(pct as f64 / 100.0, bar_w);
            let bar_cell = Line::from(vec![
                Span::styled("▕", Style::default().fg(Color::DarkGray)),
                Span::styled(fill, Style::default().fg(fill_color)),
                Span::styled(empty, Style::default().fg(Color::DarkGray)),
                Span::styled("▏", Style::default().fg(Color::DarkGray)),
            ]);

            let mount = if d.removable {
                format!("{} ⏏", d.mount)
            } else {
                d.mount.clone()
            };

            let mut cells =
                vec![Cell::from(truncate(&mount, 14)).style(Style::default().fg(Color::White))];
            if show_fs {
                cells.push(Cell::from(truncate(&d.fs, 11)).style(Style::default().fg(Color::Gray)));
            }
            if show_type {
                cells.push(
                    Cell::from(kind_label(d.kind)).style(Style::default().fg(Color::DarkGray)),
                );
            }
            if show_absolute {
                cells.push(Cell::from(fmt_bytes(d.used)).style(Style::default().fg(Color::Gray)));
                cells.push(Cell::from(fmt_bytes(d.total)).style(Style::default().fg(Color::White)));
            }
            cells.push(Cell::from(format!("{:>5.1}%", pct)).style(Style::default().fg(fill_color)));
            cells.push(Cell::from(bar_cell));

            Row::new(cells).height(1)
        })
        .collect();

    let table = Table::new(rows, widths)
        .header(header)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::DarkGray))
                .title(Span::styled(" disk ", Style::default().fg(Color::Cyan))),
        )
        .column_spacing(1);
    f.render_widget(table, area);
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
