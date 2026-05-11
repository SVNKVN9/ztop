use std::collections::HashMap;

use sysinfo::Networks;

#[derive(Debug, Clone)]
pub struct IfaceStats {
    pub name: String,
    pub rx_speed: u64,
    pub tx_speed: u64,
    pub total_rx: u64,
    pub total_tx: u64,
}

// Sysinfo returns one entry per OS-level alias on Windows (Npcap, NPF, ...).
// We keep one row per real MAC and prefer the friendly name.
pub fn collect_deduped(
    networks: &Networks,
    prev: &HashMap<String, IfaceStats>,
    delta_secs: f64,
) -> HashMap<String, IfaceStats> {
    let mut by_mac: HashMap<String, (String, u64, u64)> = HashMap::new();

    for (name, data) in networks.iter() {
        let mac = data.mac_address().to_string();

        if mac == "00:00:00:00:00:00" || mac == "ff:ff:ff:ff:ff:ff" {
            continue;
        }

        let is_virtual = name.contains("Npcap")
            || name.contains("NPF")
            || name.contains("Loopback Pseudo")
            || name.starts_with("isatap");

        let entry = by_mac
            .entry(mac.clone())
            .or_insert_with(|| (name.to_string(), 0, 0));

        if !is_virtual {
            entry.0 = name.to_string();
        }

        // max() avoids double-counting when two aliases share the MAC.
        entry.1 = entry.1.max(data.total_received());
        entry.2 = entry.2.max(data.total_transmitted());
    }

    let mut result = HashMap::new();
    for (mac, (name, total_rx, total_tx)) in by_mac {
        let (prev_rx, prev_tx) = prev
            .get(&mac)
            .map(|s| (s.total_rx, s.total_tx))
            .unwrap_or((total_rx, total_tx));

        let (rx_speed, tx_speed) = if delta_secs > 0.0 {
            (
                (total_rx.saturating_sub(prev_rx) as f64 / delta_secs) as u64,
                (total_tx.saturating_sub(prev_tx) as f64 / delta_secs) as u64,
            )
        } else {
            (0, 0)
        };

        result.insert(
            mac,
            IfaceStats {
                name,
                rx_speed,
                tx_speed,
                total_rx,
                total_tx,
            },
        );
    }
    result
}
