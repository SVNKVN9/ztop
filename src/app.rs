use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use ratatui::layout::Rect;
use sysinfo::{
    CpuRefreshKind, MemoryRefreshKind, ProcessRefreshKind, RefreshKind, System, UpdateKind, Users,
};

use crate::system::{
    boot::{detect_boot_unix, now_unix},
    disk::{DiskRow, DiskState},
    gpu::{GpuShared, init as gpu_init},
    network::{IfaceStats, collect_deduped},
    process::{Category, ProcRow, build_tree, collect_processes},
};

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum SortKey {
    Cpu,
    Mem,
    Pid,
    Time,
    Name,
}

impl SortKey {
    pub fn label(self) -> &'static str {
        match self {
            SortKey::Cpu => "cpu",
            SortKey::Mem => "memory",
            SortKey::Pid => "pid",
            SortKey::Time => "time",
            SortKey::Name => "name",
        }
    }

    pub fn next(self) -> Self {
        match self {
            SortKey::Cpu => SortKey::Mem,
            SortKey::Mem => SortKey::Pid,
            SortKey::Pid => SortKey::Time,
            SortKey::Time => SortKey::Name,
            SortKey::Name => SortKey::Cpu,
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Search,
    Filter,
    ConfirmKill,
    SignalPrompt,
    RenicePrompt,
}

pub struct App {
    pub sys: System,
    pub users: Users,
    pub networks: sysinfo::Networks,
    pub ifaces: HashMap<String, IfaceStats>,

    pub disks: DiskState,
    pub disk_rows: Vec<DiskRow>,
    pub gpu: GpuShared,

    pub boot_unix: u64,
    pub tick: u64,
    pub elapsed: Duration,

    pub processes: Vec<ProcRow>,
    /// Cached visible row plan: `(depth, index into `processes`)`. Rebuilt
    /// whenever the underlying data, sort key, filter, or view toggles change.
    visible: Vec<(u16, usize)>,

    pub mode: Mode,
    pub search: String,
    pub filter: String,
    pub prompt_input: String,

    pub sort_by: SortKey,
    pub sort_desc: bool,
    pub tree_view: bool,
    pub category: Option<Category>,

    pub selected: usize,
    pub scroll: usize,
    pub h_scroll: u16,
    pub visible_rows: usize,
    /// Cached process-table rect from the last draw — used to translate
    /// mouse coordinates back into a row index.
    pub proc_rect: Option<Rect>,

    pub message: Option<(String, Instant)>,
}

impl App {
    pub fn new() -> Self {
        // We pre-stage the kinds of data we care about so sysinfo doesn't
        // pay for things we never read.
        let mut sys = System::new_with_specifics(
            RefreshKind::new()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything())
                .with_processes(process_refresh_kind()),
        );
        sys.refresh_all();
        // CPU usage needs a second sample with some delta to be meaningful.
        std::thread::sleep(Duration::from_millis(200));
        sys.refresh_cpu();
        sys.refresh_processes_specifics(process_refresh_kind());

        let users = Users::new_with_refreshed_list();
        let mut networks = sysinfo::Networks::new_with_refreshed_list();
        networks.refresh();
        let ifaces = collect_deduped(&networks, &HashMap::new(), 0.0);
        let processes = collect_processes(&sys, &users);

        let disks = DiskState::new();
        let disk_rows = disks.snapshot();
        let gpu = gpu_init();
        let boot_unix = detect_boot_unix();

        let mut app = Self {
            sys,
            users,
            networks,
            ifaces,
            disks,
            disk_rows,
            gpu,
            boot_unix,
            tick: 0,
            elapsed: Duration::ZERO,
            processes,
            visible: Vec::new(),
            mode: Mode::Normal,
            search: String::new(),
            filter: String::new(),
            prompt_input: String::new(),
            sort_by: SortKey::Cpu,
            sort_desc: true,
            tree_view: false,
            category: None,
            selected: 0,
            scroll: 0,
            h_scroll: 0,
            visible_rows: 0,
            proc_rect: None,
            message: None,
        };
        app.rebuild_visible();
        app
    }

    pub fn tick(&mut self, delta: Duration) {
        self.elapsed += delta;
        self.tick += 1;

        self.sys.refresh_cpu();
        self.sys.refresh_memory();
        self.sys.refresh_processes_specifics(process_refresh_kind());

        self.networks.refresh();
        let prev = std::mem::take(&mut self.ifaces);
        self.ifaces = collect_deduped(&self.networks, &prev, delta.as_secs_f64());

        // Disks change shape rarely; refresh every 5 ticks.
        if self.tick.is_multiple_of(5) {
            self.disks.refresh();
            self.disk_rows = self.disks.snapshot();
        }

        self.processes = collect_processes(&self.sys, &self.users);
        self.rebuild_visible();
        self.expire_message();
    }

    pub fn uptime_secs(&self) -> u64 {
        now_unix().saturating_sub(self.boot_unix)
    }

    pub fn flash<S: Into<String>>(&mut self, msg: S) {
        self.message = Some((msg.into(), Instant::now()));
    }

    fn expire_message(&mut self) {
        if let Some((_, t)) = &self.message
            && t.elapsed() > Duration::from_secs(4)
        {
            self.message = None;
        }
    }

    pub fn cycle_sort(&mut self) {
        self.sort_by = self.sort_by.next();
        self.rebuild_visible();
    }

    pub fn toggle_sort_dir(&mut self) {
        self.sort_desc = !self.sort_desc;
        self.rebuild_visible();
    }

    pub fn toggle_tree(&mut self) {
        self.tree_view = !self.tree_view;
        self.rebuild_visible();
    }

    pub fn cycle_category(&mut self) {
        self.category = match self.category {
            None => Some(Category::System),
            Some(Category::System) => Some(Category::User),
            Some(Category::User) => Some(Category::Startup),
            Some(Category::Startup) => Some(Category::Other),
            Some(Category::Other) => None,
        };
        self.rebuild_visible();
    }

    pub fn set_filter(&mut self, s: String) {
        self.filter = s;
        self.rebuild_visible();
    }

    pub fn category_label(&self) -> &'static str {
        match self.category {
            None => "all",
            Some(c) => c.label(),
        }
    }

    pub fn visible_processes(&self) -> &[(u16, usize)] {
        &self.visible
    }

    fn rebuild_visible(&mut self) {
        self.visible = self.compute_visible();
        self.clamp_selection();
    }

    fn compute_visible(&self) -> Vec<(u16, usize)> {
        let cat = self.category;
        let needle = if self.filter.is_empty() {
            None
        } else {
            Some(self.filter.to_ascii_lowercase())
        };

        let mut indices: Vec<usize> = (0..self.processes.len())
            .filter(|&i| {
                let r = &self.processes[i];
                if let Some(c) = cat
                    && r.category != c
                {
                    return false;
                }
                if let Some(n) = needle.as_deref() {
                    let name_match = r.name.to_ascii_lowercase().contains(n);
                    let user_match = r.user.to_ascii_lowercase().contains(n);
                    let pid_match = r.pid.to_string() == *n;
                    if !(name_match || user_match || pid_match) {
                        return false;
                    }
                }
                true
            })
            .collect();

        if self.tree_view {
            let subset: Vec<ProcRow> = indices.iter().map(|&i| self.processes[i].clone()).collect();
            let walk = build_tree(&subset);
            return walk.into_iter().map(|(d, j)| (d, indices[j])).collect();
        }

        match self.sort_by {
            SortKey::Cpu => indices.sort_by(|&a, &b| {
                self.processes[b]
                    .cpu
                    .partial_cmp(&self.processes[a].cpu)
                    .unwrap_or(std::cmp::Ordering::Equal)
            }),
            SortKey::Mem => {
                indices.sort_by(|&a, &b| self.processes[b].mem.cmp(&self.processes[a].mem))
            }
            SortKey::Pid => indices.sort_by_key(|&i| self.processes[i].pid),
            SortKey::Time => indices
                .sort_by(|&a, &b| self.processes[b].run_secs.cmp(&self.processes[a].run_secs)),
            SortKey::Name => indices.sort_by(|&a, &b| {
                self.processes[a]
                    .name
                    .to_ascii_lowercase()
                    .cmp(&self.processes[b].name.to_ascii_lowercase())
            }),
        }

        if !self.sort_desc {
            indices.reverse();
        }

        indices.into_iter().map(|i| (0u16, i)).collect()
    }

    pub fn clamp_selection(&mut self) {
        let n = self.visible.len();
        if n == 0 {
            self.selected = 0;
            self.scroll = 0;
            return;
        }
        if self.selected >= n {
            self.selected = n - 1;
        }
        if self.visible_rows > 0 {
            if self.selected < self.scroll {
                self.scroll = self.selected;
            } else if self.selected >= self.scroll + self.visible_rows {
                self.scroll = self.selected + 1 - self.visible_rows;
            }
        }
    }

    pub fn move_selection(&mut self, delta: i64) {
        let n = self.visible.len() as i64;
        if n == 0 {
            return;
        }
        let cur = self.selected as i64;
        let next = (cur + delta).clamp(0, n - 1);
        self.selected = next as usize;
        self.clamp_selection();
    }

    pub fn page(&mut self, dir: i64) {
        let step = self.visible_rows.max(1) as i64;
        self.move_selection(dir * step);
    }

    pub fn jump_top(&mut self) {
        self.selected = 0;
        self.clamp_selection();
    }

    pub fn jump_bottom(&mut self) {
        let n = self.visible.len();
        if n > 0 {
            self.selected = n - 1;
        }
        self.clamp_selection();
    }

    pub fn h_scroll_by(&mut self, delta: i32) {
        let v = self.h_scroll as i32 + delta;
        self.h_scroll = v.clamp(0, 60) as u16;
    }

    pub fn selected_pid(&self) -> Option<u32> {
        self.visible
            .get(self.selected)
            .map(|&(_, i)| self.processes[i].pid)
    }

    pub fn search_next(&mut self, backwards: bool) {
        if self.search.is_empty() {
            return;
        }
        let needle = self.search.to_ascii_lowercase();
        let n = self.visible.len();
        if n == 0 {
            return;
        }
        for step in 1..=n {
            let i = if backwards {
                (self.selected + n - step) % n
            } else {
                (self.selected + step) % n
            };
            let row = &self.processes[self.visible[i].1];
            if row.name.to_ascii_lowercase().contains(&needle)
                || row.pid.to_string().contains(&needle)
            {
                self.selected = i;
                self.clamp_selection();
                return;
            }
        }
        self.flash(format!("no match: {}", self.search));
    }
}

// Skip work we never use (cmdline, env, etc.) — keeps the per-tick refresh
// cheap on Windows where opening process handles is the main cost.
fn process_refresh_kind() -> ProcessRefreshKind {
    ProcessRefreshKind::new()
        .with_cpu()
        .with_memory()
        .with_user(UpdateKind::OnlyIfNotSet)
}
