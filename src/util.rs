use std::time::Duration;

pub fn fmt_speed(bps: u64) -> String {
    if bps >= 1_000_000_000 {
        format!("{:>7.2} GB/s", bps as f64 / 1_000_000_000.0)
    } else if bps >= 1_000_000 {
        format!("{:>7.2} MB/s", bps as f64 / 1_000_000.0)
    } else if bps >= 1_000 {
        format!("{:>7.2} KB/s", bps as f64 / 1_000.0)
    } else {
        format!("{:>7}  B/s", bps)
    }
}

pub fn fmt_bytes(b: u64) -> String {
    if b >= 1_099_511_627_776 {
        format!("{:>7.2} TB", b as f64 / 1_099_511_627_776.0)
    } else if b >= 1_073_741_824 {
        format!("{:>7.2} GB", b as f64 / 1_073_741_824.0)
    } else if b >= 1_048_576 {
        format!("{:>7.2} MB", b as f64 / 1_048_576.0)
    } else if b >= 1_024 {
        format!("{:>7.2} KB", b as f64 / 1_024.0)
    } else {
        format!("{:>7}  B", b)
    }
}

// Compact "used / total <unit>" rendering — both numbers share the unit
// of `total`. Used for tight panels (e.g. the GPU vram line) where the
// padded fmt_bytes form (23 chars) doesn't fit.
pub fn fmt_bytes_pair(used: u64, total: u64) -> String {
    let (unit, divisor) = if total >= 1_099_511_627_776 {
        ("TB", 1_099_511_627_776.0_f64)
    } else if total >= 1_073_741_824 {
        ("GB", 1_073_741_824.0)
    } else if total >= 1_048_576 {
        ("MB", 1_048_576.0)
    } else if total >= 1_024 {
        ("KB", 1_024.0)
    } else {
        return format!("{} / {} B", used, total);
    };
    format!(
        "{:.1} / {:.1} {}",
        used as f64 / divisor,
        total as f64 / divisor,
        unit
    )
}

pub fn fmt_duration(d: Duration) -> String {
    let s = d.as_secs();
    let d_part = s / 86_400;
    let h = (s % 86_400) / 3600;
    let m = (s % 3600) / 60;
    let sec = s % 60;
    if d_part > 0 {
        format!("{}d {:02}:{:02}:{:02}", d_part, h, m, sec)
    } else {
        format!("{:02}:{:02}:{:02}", h, m, sec)
    }
}

pub fn fmt_secs(secs: u64) -> String {
    fmt_duration(Duration::from_secs(secs))
}

pub fn fmt_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3600;
    let minutes = (secs % 3600) / 60;
    let seconds = secs % 60;

    let mut out = String::with_capacity(32);
    let mut started = false;
    if days > 0 {
        write_part(&mut out, days, "day", "days", started);
        started = true;
    }
    if hours > 0 || started {
        write_part(&mut out, hours, "hour", "hours", started);
        started = true;
    }
    if minutes > 0 || started {
        write_part(&mut out, minutes, "minute", "minutes", started);
        started = true;
    }
    write_part(&mut out, seconds, "second", "seconds", started);
    out
}

fn write_part(out: &mut String, n: u64, one: &str, many: &str, prefix_space: bool) {
    use std::fmt::Write;
    if prefix_space {
        out.push(' ');
    }
    let _ = write!(out, "{} {}", n, if n == 1 { one } else { many });
}

// Filled / unfilled blocks, no sub-cell precision. Caller wraps in brackets.
pub fn bar(ratio: f64, width: u16) -> (String, String) {
    let ratio = ratio.clamp(0.0, 1.0);
    let filled = (ratio * width as f64).round() as u16;
    let empty = width.saturating_sub(filled);
    let mut a = String::with_capacity(filled as usize * 3);
    let mut b = String::with_capacity(empty as usize * 3);
    for _ in 0..filled {
        a.push('█');
    }
    for _ in 0..empty {
        b.push('░');
    }
    (a, b)
}
