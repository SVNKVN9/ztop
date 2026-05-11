use sysinfo::{DiskKind, Disks};

#[derive(Debug, Clone)]
pub struct DiskRow {
    pub mount: String,
    pub fs: String,
    pub total: u64,
    pub used: u64,
    pub kind: DiskKind,
    pub removable: bool,
}

pub struct DiskState {
    inner: Disks,
}

impl DiskState {
    pub fn new() -> Self {
        let mut inner = Disks::new_with_refreshed_list();
        inner.refresh();
        Self { inner }
    }

    pub fn refresh(&mut self) {
        self.inner.refresh();
    }

    pub fn snapshot(&self) -> Vec<DiskRow> {
        let mut rows: Vec<DiskRow> = self
            .inner
            .iter()
            .map(|d| {
                let total = d.total_space();
                let avail = d.available_space();
                DiskRow {
                    mount: d.mount_point().to_string_lossy().to_string(),
                    fs: d.file_system().to_string_lossy().to_string(),
                    total,
                    used: total.saturating_sub(avail),
                    kind: d.kind(),
                    removable: d.is_removable(),
                }
            })
            .collect();
        // Largest first; pseudo / zero-size mounts drop to the bottom.
        rows.sort_by_key(|r| std::cmp::Reverse(r.total));
        rows
    }
}

pub fn kind_label(k: DiskKind) -> &'static str {
    match k {
        DiskKind::SSD => "SSD",
        DiskKind::HDD => "HDD",
        _ => "unknown",
    }
}
