use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseEvent, MouseEventKind,
};

use crate::{
    app::{App, Mode},
    system::process::{kill_pid, signal_from_number, signal_pid},
};

// Returns true when the app should exit.
pub fn handle(app: &mut App, ev: Event) -> bool {
    match ev {
        Event::Key(k) if k.kind == KeyEventKind::Press => handle_key(app, k),
        Event::Mouse(m) => {
            handle_mouse(app, m);
            false
        }
        _ => false,
    }
}

fn handle_key(app: &mut App, k: KeyEvent) -> bool {
    match app.mode {
        Mode::Search => return handle_prompt(app, k, PromptKind::Search),
        Mode::Filter => return handle_prompt(app, k, PromptKind::Filter),
        Mode::SignalPrompt => return handle_prompt(app, k, PromptKind::Signal),
        Mode::RenicePrompt => return handle_prompt(app, k, PromptKind::Renice),
        Mode::ConfirmKill => return handle_confirm_kill(app, k),
        Mode::Normal => {}
    }

    // Plain (no-modifier) chars only — otherwise Ctrl-q would also quit.
    let no_mods = !k
        .modifiers
        .intersects(KeyModifiers::ALT | KeyModifiers::CONTROL);

    match k.code {
        KeyCode::Esc => return true,
        KeyCode::Char('q') | KeyCode::Char('Q') if no_mods => return true,
        KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => return true,

        KeyCode::Up => app.move_selection(-1),
        KeyCode::Down => app.move_selection(1),
        KeyCode::Left => app.h_scroll_by(-4),
        KeyCode::Right => app.h_scroll_by(4),
        KeyCode::PageUp => app.page(-1),
        KeyCode::PageDown => app.page(1),
        KeyCode::Home => app.jump_top(),
        KeyCode::End => app.jump_bottom(),

        KeyCode::Char('/') => {
            app.mode = Mode::Search;
            app.prompt_input = app.search.clone();
        }
        KeyCode::Char('\\') => {
            app.mode = Mode::Filter;
            app.prompt_input = app.filter.clone();
        }
        KeyCode::Char('n') if no_mods => app.search_next(false),
        KeyCode::Char('N') if no_mods => app.search_next(true),

        KeyCode::Char('s') if no_mods => app.cycle_sort(),
        KeyCode::Char('r') if no_mods => app.toggle_sort_dir(),
        KeyCode::Char('t') if no_mods => app.toggle_tree(),
        KeyCode::Char('c') if no_mods => app.cycle_category(),

        KeyCode::F(9) | KeyCode::Char('k') => {
            if app.selected_pid().is_some() {
                app.mode = Mode::ConfirmKill;
            }
        }
        KeyCode::F(7) => {
            if app.selected_pid().is_some() {
                app.mode = Mode::RenicePrompt;
                app.prompt_input.clear();
            }
        }
        KeyCode::F(8) => {
            if app.selected_pid().is_some() {
                app.mode = Mode::SignalPrompt;
                app.prompt_input.clear();
            }
        }
        _ => {}
    }
    false
}

#[derive(Copy, Clone)]
enum PromptKind {
    Search,
    Filter,
    Signal,
    Renice,
}

fn handle_prompt(app: &mut App, k: KeyEvent, kind: PromptKind) -> bool {
    match k.code {
        KeyCode::Esc => {
            app.mode = Mode::Normal;
            app.prompt_input.clear();
        }
        KeyCode::Enter => {
            commit_prompt(app, kind);
            app.mode = Mode::Normal;
            app.prompt_input.clear();
        }
        KeyCode::Backspace => {
            app.prompt_input.pop();
            if matches!(kind, PromptKind::Filter) {
                let s = app.prompt_input.clone();
                app.set_filter(s);
            }
        }
        KeyCode::Char(c) => {
            app.prompt_input.push(c);
            if matches!(kind, PromptKind::Filter) {
                let s = app.prompt_input.clone();
                app.set_filter(s);
            }
        }
        _ => {}
    }
    false
}

fn commit_prompt(app: &mut App, kind: PromptKind) {
    match kind {
        PromptKind::Search => {
            app.search = app.prompt_input.clone();
            app.search_next(false);
        }
        PromptKind::Filter => {
            let s = app.prompt_input.clone();
            app.set_filter(s);
        }
        PromptKind::Signal => {
            let Some(pid) = app.selected_pid() else {
                return;
            };
            let n: i32 = match app.prompt_input.trim().parse() {
                Ok(v) => v,
                Err(_) => {
                    app.flash("signal: enter a number (e.g. 9, 15)");
                    return;
                }
            };
            let Some(sig) = signal_from_number(n) else {
                app.flash(format!("signal {} not supported", n));
                return;
            };
            match signal_pid(&app.sys, pid, sig) {
                Some(true) => app.flash(format!("sent signal {} to pid {}", n, pid)),
                Some(false) => app.flash(format!("signal {} rejected by pid {}", n, pid)),
                None => app.flash(format!("signal {} not available on this OS", n)),
            }
        }
        PromptKind::Renice => {
            let parsed: Result<i32, _> = app.prompt_input.trim().parse();
            match parsed {
                Ok(_) => {
                    #[cfg(windows)]
                    app.flash("renice: N/A on Windows (use Task Manager priority)");
                    #[cfg(not(windows))]
                    app.flash("renice: N/A (not implemented in ztop — try the `renice` CLI)");
                }
                Err(_) => app.flash("renice: enter a number (e.g. -5, 10)"),
            }
        }
    }
}

fn handle_confirm_kill(app: &mut App, k: KeyEvent) -> bool {
    match k.code {
        KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => {
            if let Some(pid) = app.selected_pid() {
                let ok = kill_pid(&app.sys, pid);
                if ok {
                    app.flash(format!("killed pid {}", pid));
                } else {
                    app.flash(format!("kill pid {} failed (permission?)", pid));
                }
            }
            app.mode = Mode::Normal;
        }
        _ => app.mode = Mode::Normal,
    }
    false
}

fn handle_mouse(app: &mut App, m: MouseEvent) {
    match m.kind {
        MouseEventKind::ScrollDown => app.move_selection(3),
        MouseEventKind::ScrollUp => app.move_selection(-3),
        MouseEventKind::ScrollLeft => app.h_scroll_by(-4),
        MouseEventKind::ScrollRight => app.h_scroll_by(4),
        MouseEventKind::Down(_) => {
            if let Some(rect) = app.proc_rect
                && m.row >= rect.y + 2
                && m.row < rect.y + rect.height.saturating_sub(1)
            {
                let row_offset = (m.row - rect.y - 2) as usize;
                let new_sel = app.scroll + row_offset;
                let n = app.visible_processes().len();
                if new_sel < n {
                    app.selected = new_sel;
                    app.clamp_selection();
                }
            }
        }
        _ => {}
    }
}
