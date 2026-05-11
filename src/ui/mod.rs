pub mod disk;
pub mod footer;
pub mod gpu;
pub mod header;
pub mod overview;
pub mod process;

use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
};

use crate::app::App;

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.size();
    let plan = plan_layout(area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(plan.constraints)
        .split(area);

    let mut idx = 0;
    header::draw(f, app, chunks[idx]);
    idx += 1;

    if plan.show_overview {
        overview::draw(f, app, chunks[idx]);
        idx += 1;
    }

    if plan.show_disk_gpu {
        let (disk_pct, gpu_pct) = if chunks[idx].width >= 100 {
            (65u16, 35u16)
        } else {
            (60u16, 40u16)
        };
        let second = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(disk_pct),
                Constraint::Percentage(gpu_pct),
            ])
            .split(chunks[idx]);
        disk::draw(f, app, second[0]);
        gpu::draw(f, app, second[1]);
        idx += 1;
    }

    process::draw(f, app, chunks[idx]);
    idx += 1;
    footer::draw(f, app, chunks[idx]);
}

struct Plan {
    constraints: Vec<Constraint>,
    show_overview: bool,
    show_disk_gpu: bool,
}

fn plan_layout(area: Rect) -> Plan {
    // Always: header (3) + process (>=5) + footer (3) = 11.
    // We add overview / disk-gpu only when there's space left.
    let h = area.height;
    let show_disk_gpu = h >= 30;
    let show_overview = h >= 18;
    let overview_height: u16 = if h >= 32 {
        12
    } else if h >= 26 {
        10
    } else {
        7
    };
    let disk_gpu_height: u16 = if h >= 36 { 9 } else { 7 };

    let mut constraints = vec![Constraint::Length(3)];
    if show_overview {
        constraints.push(Constraint::Length(overview_height));
    }
    if show_disk_gpu {
        constraints.push(Constraint::Length(disk_gpu_height));
    }
    constraints.push(Constraint::Min(5));
    constraints.push(Constraint::Length(3));

    Plan {
        constraints,
        show_overview,
        show_disk_gpu,
    }
}
