use ratatui::{
    Frame,
    layout::{Constraint, Rect},
    style::{Color, Modifier, Style},
    text::Span,
    widgets::{Block, Borders, Cell, Row, Table},
};

use crate::{
    app::App,
    system::process::{Category, ProcRow},
    util::{fmt_bytes, fmt_secs},
};

pub fn draw(f: &mut Frame, app: &mut App, area: Rect) {
    app.proc_rect = Some(area);

    let visible = area.height.saturating_sub(3) as usize;
    app.visible_rows = visible;
    app.clamp_selection();

    let walk = app.visible_processes();
    let total = walk.len();
    let end = (app.scroll + visible).min(total);

    let header_style = Style::default()
        .fg(Color::Black)
        .bg(Color::Cyan)
        .add_modifier(Modifier::BOLD);
    let header = Row::new(vec![
        Cell::from("pid").style(header_style),
        Cell::from("user").style(header_style),
        Cell::from("category").style(header_style),
        Cell::from("cpu%").style(header_style),
        Cell::from("memory").style(header_style),
        Cell::from("time").style(header_style),
        Cell::from("name").style(header_style),
    ])
    .height(1);

    let mut rows: Vec<Row> = Vec::with_capacity(end.saturating_sub(app.scroll));
    for (visible_idx, &(depth, real_idx)) in walk[app.scroll..end].iter().enumerate() {
        let abs_idx = app.scroll + visible_idx;
        let p = &app.processes[real_idx];
        rows.push(row_for(app, p, depth, abs_idx == app.selected));
    }

    let mut title = format!(
        " processes   sort {}{}   {}   {} ",
        app.sort_by.label(),
        if app.sort_desc { "↓" } else { "↑" },
        if app.tree_view { "tree" } else { "flat" },
        app.category_label(),
    );
    if !app.filter.is_empty() {
        title.push_str(&format!(" filter `{}` ", app.filter));
    }
    if !app.search.is_empty() {
        title.push_str(&format!(" search `{}` ", app.search));
    }

    let table = Table::new(
        rows,
        [
            Constraint::Length(7),
            Constraint::Length(14),
            Constraint::Length(8),
            Constraint::Length(7),
            Constraint::Length(11),
            Constraint::Length(11),
            Constraint::Min(20),
        ],
    )
    .header(header)
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::DarkGray))
            .title(Span::styled(
                title,
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )),
    )
    .column_spacing(1);
    f.render_widget(table, area);
}

fn row_for(app: &App, p: &ProcRow, depth: u16, selected: bool) -> Row<'static> {
    let row_bg = if selected {
        Style::default().bg(Color::DarkGray)
    } else {
        Style::default()
    };
    let base = if selected {
        Style::default().bg(Color::DarkGray).fg(Color::White)
    } else {
        Style::default().fg(Color::Gray)
    };

    let cat_style = match p.category {
        Category::System => Style::default().fg(Color::Red),
        Category::User => Style::default().fg(Color::Green),
        Category::Startup => Style::default().fg(Color::Yellow),
        Category::Other => Style::default().fg(Color::DarkGray),
    };
    let cat_style = cat_style.patch(row_bg);

    let cpu_style = cpu_color(p.cpu).patch(row_bg);
    let mem_style = mem_color(p.mem, app.sys.total_memory()).patch(row_bg);

    let mut name_display = String::new();
    if app.tree_view && depth > 0 {
        for _ in 0..depth.saturating_sub(1) {
            name_display.push_str("│ ");
        }
        name_display.push_str("├ ");
    }
    if app.h_scroll == 0 {
        name_display.push_str(&p.name);
    } else {
        let skip = app.h_scroll as usize;
        name_display.extend(p.name.chars().skip(skip));
    }

    Row::new(vec![
        Cell::from(p.pid.to_string()).style(base.add_modifier(Modifier::BOLD)),
        Cell::from(truncate(&p.user, 14)).style(base),
        Cell::from(category_label(p.category)).style(cat_style),
        Cell::from(format!("{:>5.1}", p.cpu)).style(cpu_style),
        Cell::from(fmt_bytes(p.mem)).style(mem_style),
        Cell::from(fmt_secs(p.run_secs)).style(base),
        Cell::from(name_display).style(name_style(&app.search, &p.name, selected)),
    ])
    .height(1)
}

fn category_label(c: Category) -> &'static str {
    match c {
        Category::System => "system",
        Category::User => "user",
        Category::Startup => "startup",
        Category::Other => "other",
    }
}

fn cpu_color(pct: f32) -> Style {
    let c = if pct > 100.0 {
        Color::Red
    } else if pct > 30.0 {
        Color::Yellow
    } else if pct > 1.0 {
        Color::Green
    } else {
        Color::DarkGray
    };
    Style::default().fg(c)
}

fn mem_color(used: u64, total: u64) -> Style {
    if total == 0 {
        return Style::default().fg(Color::Gray);
    }
    let pct = used as f64 * 100.0 / total as f64;
    let c = if pct > 10.0 {
        Color::Red
    } else if pct > 2.0 {
        Color::Yellow
    } else {
        Color::Gray
    };
    Style::default().fg(c)
}

fn name_style(needle: &str, hay: &str, selected: bool) -> Style {
    let base = if selected {
        Style::default().bg(Color::DarkGray).fg(Color::White)
    } else {
        Style::default().fg(Color::White)
    };
    if !needle.is_empty()
        && hay
            .to_ascii_lowercase()
            .contains(&needle.to_ascii_lowercase())
    {
        base.add_modifier(Modifier::BOLD).fg(Color::Yellow)
    } else {
        base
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
