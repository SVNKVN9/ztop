use std::collections::HashMap;

use sysinfo::{Pid, Process, Signal, System, Users};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    System,
    User,
    Startup,
    Other,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Category::System => "system",
            Category::User => "user",
            Category::Startup => "startup",
            Category::Other => "other",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProcRow {
    pub pid: u32,
    pub parent: Option<u32>,
    pub name: String,
    pub user: String,
    pub cpu: f32,
    pub mem: u64,
    pub run_secs: u64,
    pub category: Category,
}

// Process names treated as system-owned on Windows. Linux/macOS will mostly
// fall through to user_id-based detection further down.
const SYSTEM_NAMES: &[&str] = &[
    "System",
    "Registry",
    "Idle",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "services.exe",
    "lsass.exe",
    "winlogon.exe",
    "svchost.exe",
    "dwm.exe",
    "fontdrvhost.exe",
    "spoolsv.exe",
    "MemCompression",
    "SearchIndexer.exe",
    "SecurityHealthService.exe",
];

const STARTUP_WINDOW_SECS: u64 = 60;

pub fn collect_processes(sys: &System, users: &Users) -> Vec<ProcRow> {
    let boot = System::boot_time();
    let mut rows = Vec::with_capacity(sys.processes().len());

    for (pid, p) in sys.processes() {
        let name = p.name().to_string();
        let user = resolve_user(p, users);
        let started = p.start_time();
        let cat = categorize(&name, &user, started, boot);

        rows.push(ProcRow {
            pid: pid_to_u32(*pid),
            parent: p.parent().map(pid_to_u32),
            name,
            user,
            cpu: p.cpu_usage(),
            mem: p.memory(),
            run_secs: p.run_time(),
            category: cat,
        });
    }

    rows
}

fn pid_to_u32(p: Pid) -> u32 {
    p.as_u32()
}

fn resolve_user(p: &Process, users: &Users) -> String {
    match p.user_id() {
        Some(uid) => users
            .get_user_by_id(uid)
            .map(|u| u.name().to_string())
            .unwrap_or_else(|| uid.to_string()),
        None => "-".to_string(),
    }
}

fn categorize(name: &str, user: &str, start_time: u64, boot: u64) -> Category {
    if SYSTEM_NAMES.iter().any(|s| s.eq_ignore_ascii_case(name)) {
        return Category::System;
    }
    // Windows SYSTEM / LocalService / NetworkService accounts.
    let u = user.to_ascii_lowercase();
    if matches!(
        u.as_str(),
        "system" | "localservice" | "networkservice" | "root"
    ) {
        return Category::System;
    }
    if start_time > 0 && boot > 0 && start_time.saturating_sub(boot) < STARTUP_WINDOW_SECS {
        return Category::Startup;
    }
    if user == "-" {
        return Category::Other;
    }
    Category::User
}

// Re-orders `rows` into a depth-first walk over the parent/child tree.
// Returns (depth, index_into_rows) for each visible row in tree order.
pub fn build_tree(rows: &[ProcRow]) -> Vec<(u16, usize)> {
    let mut children: HashMap<u32, Vec<usize>> = HashMap::new();
    let pid_set: std::collections::HashSet<u32> = rows.iter().map(|r| r.pid).collect();
    let mut roots: Vec<usize> = Vec::new();

    for (i, r) in rows.iter().enumerate() {
        match r.parent {
            Some(p) if pid_set.contains(&p) => children.entry(p).or_default().push(i),
            _ => roots.push(i),
        }
    }

    // Stable visual order: sort siblings by pid.
    for v in children.values_mut() {
        v.sort_by_key(|&i| rows[i].pid);
    }
    roots.sort_by_key(|&i| rows[i].pid);

    let mut out = Vec::with_capacity(rows.len());
    let mut stack: Vec<(u16, usize)> = roots.into_iter().rev().map(|i| (0u16, i)).collect();

    while let Some((depth, idx)) = stack.pop() {
        out.push((depth, idx));
        if let Some(kids) = children.get(&rows[idx].pid) {
            for &k in kids.iter().rev() {
                stack.push((depth + 1, k));
            }
        }
    }
    out
}

pub fn kill_pid(sys: &System, pid: u32) -> bool {
    let target = Pid::from_u32(pid);
    if let Some(p) = sys.process(target) {
        return p.kill();
    }
    false
}

pub fn signal_pid(sys: &System, pid: u32, sig: Signal) -> Option<bool> {
    let target = Pid::from_u32(pid);
    sys.process(target).and_then(|p| p.kill_with(sig))
}

pub fn signal_from_number(n: i32) -> Option<Signal> {
    Some(match n {
        1 => Signal::Hangup,
        2 => Signal::Interrupt,
        3 => Signal::Quit,
        6 => Signal::Abort,
        9 => Signal::Kill,
        14 => Signal::Alarm,
        15 => Signal::Term,
        17 => Signal::Stop,
        19 => Signal::Continue,
        _ => return None,
    })
}
