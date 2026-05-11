// GPU detection and live stats.
//
// Two pieces:
//   1. `detect()` enumerates adapters once at startup using wgpu. wgpu
//      walks Vulkan / DX12 / Metal under the hood and works on every
//      modern OS without a vendor-specific SDK. We get name, vendor,
//      device type (discrete / integrated / virtual), and the backend
//      that found it.
//   2. `start_nvidia_poller()` is compiled in only when the `nvidia`
//      feature is on (default). It uses NVML via nvml-wrapper to fill
//      in usage, VRAM, and temperature for NVIDIA cards. NVML is the
//      driver's own library — no subprocess, no PATH dependency.
//
// Anything we can't measure stays as `None`. The UI renders those as
// `N/A` with a short reason.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

#[cfg(feature = "nvidia")]
use std::{thread, time::Duration};

#[derive(Debug, Clone)]
pub struct GpuRow {
    pub name: String,
    pub backend: String,
    pub device_type: String,
    pub is_nvidia: bool,
    pub vram_total: Option<u64>,
    pub vram_used: Option<u64>,
    pub usage: Option<f32>,
    pub temperature_c: Option<u32>,
}

pub type GpuShared = Arc<Mutex<Vec<GpuRow>>>;

pub fn init() -> GpuShared {
    let shared = Arc::new(Mutex::new(detect()));
    #[cfg(feature = "nvidia")]
    start_nvidia_poller(shared.clone());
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
            is_nvidia: info.vendor == NVIDIA_VENDOR_ID,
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

const NVIDIA_VENDOR_ID: u32 = 0x10DE;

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
            r.is_nvidia
                && (r.name.to_ascii_lowercase().contains(&nlc)
                    || nlc.contains(&r.name.to_ascii_lowercase()))
        });

        let slot = match by_name {
            Some(s) => Some(s),
            None => {
                let s = rows.iter_mut().filter(|r| r.is_nvidia).nth(nvidia_pos);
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
