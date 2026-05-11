// Returns the real boot time (Unix seconds).
//
// On Windows, sysinfo's `System::uptime()` is `GetTickCount64() / 1000`,
// which counts the hibernated kernel session under Fast Startup. So a
// machine that was physically powered on three hours ago, but cold-booted
// three days ago, reports an uptime of three days.
//
// We work around this by querying WMI's `Win32_OperatingSystem.LastBootUpTime`
// via PowerShell once at startup. That value is reset on cold boot and is
// what users expect.
//
// On non-Windows targets we just defer to `sysinfo::System::boot_time()`.

use std::time::{SystemTime, UNIX_EPOCH};

use sysinfo::System;

pub fn detect_boot_unix() -> u64 {
    #[cfg(windows)]
    if let Some(t) = query_windows_last_boot() {
        return t;
    }
    System::boot_time()
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(windows)]
fn query_windows_last_boot() -> Option<u64> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    // CREATE_NO_WINDOW prevents a console flash while we're inside the
    // alternate-screen TUI.
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "[int64](((Get-CimInstance Win32_OperatingSystem).LastBootUpTime).ToUniversalTime() - [datetime]'1970-01-01').TotalSeconds",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = std::str::from_utf8(&out.stdout).ok()?.trim();
    s.parse().ok()
}
