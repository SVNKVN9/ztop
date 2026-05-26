// GPU detection and live stats.
//
// Two pieces:
//   1. `detect()` enumerates adapters once at startup using wgpu. wgpu
//      walks Vulkan / DX12 / Metal under the hood and works on every
//      modern OS without a vendor-specific SDK. We get name, vendor,
//      device type (discrete / integrated / virtual), and the backend
//      that found it.
//   2. Background pollers fill in usage / VRAM / temperature per vendor:
//        - `start_nvidia_poller()` — NVML via nvml-wrapper. Gated by the
//          `nvidia` feature. Cross-platform.
//        - `start_amd_poller()` — reads `/sys/class/drm/card*/device/`
//          (gpu_busy_percent, mem_info_vram_*, hwmon temp). Linux only,
//          no extra dependencies, always compiled on Linux.
//
// Anything we can't measure stays as `None`. The UI renders those as
// `N/A` with a short reason.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

#[cfg(any(feature = "nvidia", target_os = "linux"))]
use std::{thread, time::Duration};

pub const NVIDIA_VENDOR_ID: u32 = 0x10DE;
pub const AMD_VENDOR_ID: u32 = 0x1002;
pub const INTEL_VENDOR_ID: u32 = 0x8086;

#[derive(Debug, Clone)]
pub struct GpuRow {
    pub name: String,
    pub backend: String,
    pub device_type: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub vram_total: Option<u64>,
    pub vram_used: Option<u64>,
    pub usage: Option<f32>,
    pub temperature_c: Option<u32>,
}

impl GpuRow {
    pub fn is_nvidia(&self) -> bool {
        self.vendor_id == NVIDIA_VENDOR_ID
    }
    pub fn is_amd(&self) -> bool {
        self.vendor_id == AMD_VENDOR_ID
    }
    pub fn is_intel(&self) -> bool {
        self.vendor_id == INTEL_VENDOR_ID
    }
}

pub type GpuShared = Arc<Mutex<Vec<GpuRow>>>;

pub fn init() -> GpuShared {
    let shared = Arc::new(Mutex::new(detect()));
    #[cfg(feature = "nvidia")]
    start_nvidia_poller(shared.clone());
    #[cfg(target_os = "linux")]
    start_amd_poller(shared.clone());
    shared
}

fn detect() -> Vec<GpuRow> {
    // Backends::PRIMARY = Vulkan | Metal | DX12 — the platform-native
    // one is picked per OS. We dedupe in case a card appears under
    // more than one backend.
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::PRIMARY,
        ..Default::default()
    });

    let mut seen: HashSet<(u32, u32, String)> = HashSet::new();
    let mut rows: Vec<GpuRow> = Vec::new();

    for adapter in instance.enumerate_adapters(wgpu::Backends::PRIMARY) {
        let info = adapter.get_info();
        // CPU = software renderer (llvmpipe, Microsoft Basic Render
        // Driver). Not interesting for a system monitor.
        if info.device_type == wgpu::DeviceType::Cpu {
            continue;
        }
        let key = (info.vendor, info.device, info.name.clone());
        if !seen.insert(key) {
            continue;
        }
        rows.push(GpuRow {
            vendor_id: info.vendor,
            device_id: info.device,
            name: info.name,
            backend: backend_label(info.backend).to_string(),
            device_type: device_type_label(info.device_type).to_string(),
            vram_total: None,
            vram_used: None,
            usage: None,
            temperature_c: None,
        });
    }
    rows
}

fn device_type_label(t: wgpu::DeviceType) -> &'static str {
    match t {
        wgpu::DeviceType::DiscreteGpu => "discrete",
        wgpu::DeviceType::IntegratedGpu => "integrated",
        wgpu::DeviceType::VirtualGpu => "virtual",
        wgpu::DeviceType::Cpu => "cpu",
        wgpu::DeviceType::Other => "other",
    }
}

fn backend_label(b: wgpu::Backend) -> &'static str {
    match b {
        wgpu::Backend::Vulkan => "Vulkan",
        wgpu::Backend::Metal => "Metal",
        wgpu::Backend::Dx12 => "DirectX 12",
        wgpu::Backend::Gl => "OpenGL",
        wgpu::Backend::BrowserWebGpu => "WebGPU",
        wgpu::Backend::Empty => "unknown",
    }
}

#[cfg(feature = "nvidia")]
fn start_nvidia_poller(shared: GpuShared) {
    use nvml_wrapper::Nvml;
    use nvml_wrapper::enum_wrappers::device::TemperatureSensor;

    thread::spawn(move || {
        let nvml = match Nvml::init() {
            Ok(n) => n,
            Err(_) => return, // No NVIDIA driver — leave fields as None
        };

        loop {
            let count: u32 = nvml.device_count().unwrap_or_default();

            let mut samples: Vec<NvidiaSample> = Vec::with_capacity(count as usize);
            for i in 0..count {
                let Ok(dev) = nvml.device_by_index(i) else {
                    continue;
                };
                let name = dev.name().unwrap_or_default();
                let mem = dev.memory_info().ok().map(|m| (m.total, m.used));
                let usage = dev.utilization_rates().ok().map(|u| u.gpu as f32);
                let temp = dev.temperature(TemperatureSensor::Gpu).ok();
                samples.push(NvidiaSample {
                    name,
                    mem,
                    usage,
                    temp,
                });
            }

            if let Ok(mut rows) = shared.lock() {
                merge_nvidia(&mut rows, samples);
            }

            thread::sleep(Duration::from_secs(2));
        }
    });
}

#[cfg(feature = "nvidia")]
struct NvidiaSample {
    name: String,
    mem: Option<(u64, u64)>,
    usage: Option<f32>,
    temp: Option<u32>,
}

#[cfg(feature = "nvidia")]
fn merge_nvidia(rows: &mut [GpuRow], samples: Vec<NvidiaSample>) {
    // Match each NVML device to one of the wgpu-detected slots. Name
    // match first (the friendly NVML name usually contains the wgpu
    // name as a substring), then fall back to the n-th NVIDIA slot.
    let mut nvidia_pos = 0usize;
    for sample in samples {
        let nlc = sample.name.to_ascii_lowercase();

        let by_name = rows.iter_mut().find(|r| {
            r.is_nvidia()
                && (r.name.to_ascii_lowercase().contains(&nlc)
                    || nlc.contains(&r.name.to_ascii_lowercase()))
        });

        let slot = match by_name {
            Some(s) => Some(s),
            None => {
                let s = rows.iter_mut().filter(|r| r.is_nvidia()).nth(nvidia_pos);
                nvidia_pos += 1;
                s
            }
        };

        let Some(slot) = slot else { continue };
        if let Some((total, used)) = sample.mem {
            slot.vram_total = Some(total);
            slot.vram_used = Some(used);
        }
        slot.usage = sample.usage;
        slot.temperature_c = sample.temp;
    }
}

// --- AMD on Linux: read amdgpu sysfs --------------------------------------
//
// `/sys/class/drm/card{N}/device/` is the PCI device root for each card.
// amdgpu exposes:
//   - gpu_busy_percent              integer 0-100 (kernel ≥ 4.18)
//   - mem_info_vram_total/used      bytes
//   - hwmon/hwmon*/temp{N}_input    millidegrees Celsius
//   - hwmon/hwmon*/temp{N}_label    "edge" / "junction" / "mem"
//
// We poll every 2 s like the NVML poller. iGPUs may not expose all
// files; whatever is missing stays as None and the UI shows N/A.

#[cfg(target_os = "linux")]
fn start_amd_poller(shared: GpuShared) {
    use std::path::Path;
    if !Path::new("/sys/class/drm").exists() {
        return;
    }
    thread::spawn(move || {
        loop {
            let samples = read_amd_sysfs();
            if !samples.is_empty()
                && let Ok(mut rows) = shared.lock()
            {
                merge_amd(&mut rows, samples);
            }
            thread::sleep(Duration::from_secs(2));
        }
    });
}

#[cfg(target_os = "linux")]
struct AmdSample {
    device_id: u32,
    vram: Option<(u64, u64)>,
    usage: Option<f32>,
    temp: Option<u32>,
}

#[cfg(target_os = "linux")]
fn read_amd_sysfs() -> Vec<AmdSample> {
    let mut out = Vec::new();
    let Ok(drm) = std::fs::read_dir("/sys/class/drm") else {
        return out;
    };
    for entry in drm.flatten() {
        let fname = entry.file_name();
        let name = fname.to_string_lossy();
        // We only want primary card nodes ("card0", "card1", ...).
        // Skip "card0-DP-1" (connector subdirs) and "renderD128".
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let suffix = &name[4..];
        if suffix.is_empty() || !suffix.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }

        let dev_path = entry.path().join("device");
        if read_hex_id(&dev_path.join("vendor")) != Some(AMD_VENDOR_ID) {
            continue;
        }
        let device_id = read_hex_id(&dev_path.join("device")).unwrap_or(0);

        let usage = read_trimmed(&dev_path.join("gpu_busy_percent"))
            .and_then(|s| s.parse::<u32>().ok())
            .map(|v| v as f32);

        let vram_total =
            read_trimmed(&dev_path.join("mem_info_vram_total")).and_then(|s| s.parse::<u64>().ok());
        let vram_used =
            read_trimmed(&dev_path.join("mem_info_vram_used")).and_then(|s| s.parse::<u64>().ok());
        let vram = match (vram_total, vram_used) {
            (Some(t), Some(u)) => Some((t, u)),
            _ => None,
        };

        let temp = read_amd_temp(&dev_path);

        out.push(AmdSample {
            device_id,
            vram,
            usage,
            temp,
        });
    }
    out
}

#[cfg(target_os = "linux")]
fn read_trimmed(path: &std::path::Path) -> Option<String> {
    std::fs::read_to_string(path).ok().map(|s| s.trim().into())
}

#[cfg(target_os = "linux")]
fn read_hex_id(path: &std::path::Path) -> Option<u32> {
    let s = read_trimmed(path)?;
    let s = s.trim_start_matches("0x");
    u32::from_str_radix(s, 16).ok()
}

#[cfg(target_os = "linux")]
fn read_amd_temp(dev_path: &std::path::Path) -> Option<u32> {
    // Walk all hwmon* directories — amdgpu picks an arbitrary index.
    // Prefer the sensor labeled "edge" (chip surface) over "junction"
    // (hottest hotspot) or "mem" (VRAM); fall back to whichever temp1
    // exists.
    let entries = std::fs::read_dir(dev_path.join("hwmon")).ok()?;
    let mut fallback: Option<u32> = None;
    for entry in entries.flatten() {
        let hwmon = entry.path();
        for n in 1..=8 {
            let value = read_trimmed(&hwmon.join(format!("temp{}_input", n)))
                .and_then(|s| s.parse::<i64>().ok())
                .map(|m_c| (m_c / 1000).max(0) as u32);
            let Some(c) = value else { continue };
            let label = read_trimmed(&hwmon.join(format!("temp{}_label", n)))
                .map(|s| s.to_ascii_lowercase());
            if label.as_deref() == Some("edge") {
                return Some(c);
            }
            if fallback.is_none() {
                fallback = Some(c);
            }
        }
    }
    fallback
}

#[cfg(target_os = "linux")]
fn merge_amd(rows: &mut [GpuRow], samples: Vec<AmdSample>) {
    // PCI device ID is unambiguous — wgpu reports the same 16-bit ID.
    // If the wgpu side missed the card (e.g. Vulkan unavailable), fall
    // back to nth-AMD-slot like the NVIDIA path.
    let mut amd_pos = 0usize;
    for sample in samples {
        let by_id = rows
            .iter_mut()
            .find(|r| r.is_amd() && r.device_id == sample.device_id);
        let slot = match by_id {
            Some(s) => Some(s),
            None => {
                let s = rows.iter_mut().filter(|r| r.is_amd()).nth(amd_pos);
                amd_pos += 1;
                s
            }
        };
        let Some(slot) = slot else { continue };
        if let Some((total, used)) = sample.vram {
            slot.vram_total = Some(total);
            slot.vram_used = Some(used);
        }
        if let Some(u) = sample.usage {
            slot.usage = Some(u);
        }
        if let Some(t) = sample.temp {
            slot.temperature_c = Some(t);
        }
    }
}
