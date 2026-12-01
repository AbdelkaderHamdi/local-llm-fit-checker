use std::collections::HashSet;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use sysinfo::System;
use tauri::AppHandle;

pub mod catalog;
pub mod estimator;
pub mod hardware;

use crate::catalog::{
    convert::to_estimator_model,
    loader::load_catalog,
    normalize::{normalize_catalog, NormalizedModel},
};
use crate::estimator::{
    classifier::estimate,
    types::{Estimate, ExecutionClass, Hardware},
};
use crate::hardware::bandwidth::{
    query_nvidia_gpus, NvidiaGpu, DEFAULT_RAM_BANDWIDTH_GBPS,
};

#[cfg(windows)]
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};

#[cfg_attr(not(windows), allow(dead_code))]
const GIB: u64 = 1024 * 1024 * 1024;
const VENDOR_NVIDIA: u32 = 0x10de;

/// Context sizes the UI may ask for (tokens).
const MIN_CONTEXT: u32 = 256;
const MAX_CONTEXT: u32 = 1_048_576;

// ---------------------------------------------------------------------------
// Catalog (loaded and normalized once, then reused by every command)
// ---------------------------------------------------------------------------

struct CatalogCache {
    version: String,
    raw_count: usize,
    models: Vec<NormalizedModel>,
}

static CATALOG: OnceLock<CatalogCache> = OnceLock::new();

fn cached_catalog(app: &AppHandle) -> Result<&'static CatalogCache, String> {
    if let Some(cache) = CATALOG.get() {
        return Ok(cache);
    }

    let catalog = load_catalog(app)?;
    let models = normalize_catalog(&catalog);

    Ok(CATALOG.get_or_init(|| CatalogCache {
        version: catalog.catalog_version,
        raw_count: catalog.models.len(),
        models,
    }))
}

#[tauri::command]
async fn get_catalog_info(app: AppHandle) -> Result<String, String> {
    let cache = cached_catalog(&app)?;

    Ok(format!(
        "Catalog version: {}, models: {}",
        cache.version, cache.raw_count
    ))
}

// ---------------------------------------------------------------------------
// Recommendations
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RecommendedModel {
    model: NormalizedModel,
    estimate: Estimate,
}

/// Models that run well on `hardware`, largest first (then fastest first).
fn compute_recommendations(
    hardware: &Hardware,
    models: &[NormalizedModel],
    selected_context: u32,
) -> Vec<RecommendedModel> {
    let mut recommendations: Vec<RecommendedModel> = models
        .iter()
        .filter_map(|model| {
            let estimator_model = match to_estimator_model(model, selected_context) {
                Ok(estimator_model) => estimator_model,
                Err(error) => {
                    if cfg!(debug_assertions) {
                        eprintln!("Conversion failed for {}: {error}", model.model_name);
                    }
                    return None;
                }
            };

            let result = estimate(hardware, &estimator_model);

            (result.class == ExecutionClass::RunWell).then(|| RecommendedModel {
                model: model.clone(),
                estimate: result,
            })
        })
        .collect();

    recommendations.sort_by(|a, b| {
        b.model
            .file_size_bytes
            .cmp(&a.model.file_size_bytes)
            .then(
                b.estimate
                    .tokens_per_second
                    .total_cmp(&a.estimate.tokens_per_second),
            )
    });

    recommendations
}

#[tauri::command]
async fn get_model_recommendations(
    app: AppHandle,
    hardware_info: HardwareInfo,
    selected_context: u32,
) -> Result<Vec<RecommendedModel>, String> {
    if !(MIN_CONTEXT..=MAX_CONTEXT).contains(&selected_context) {
        return Err(format!(
            "Context must be between {MIN_CONTEXT} and {MAX_CONTEXT} tokens"
        ));
    }

    let hardware = to_estimator_hardware(&hardware_info);
    let cache = cached_catalog(&app)?;
    let recommendations =
        compute_recommendations(&hardware, &cache.models, selected_context);

    if cfg!(debug_assertions) {
        eprintln!(
            "[estimator] RAM {:.1} GB @ {:.0} GB/s | VRAM {:.1} GB @ {:.0} GB/s | {} of {} models run well",
            hardware.ram_bytes as f64 / 1e9,
            hardware.ram_bandwidth_gbps,
            hardware.vram_bytes as f64 / 1e9,
            hardware.gpu_bandwidth_gbps,
            recommendations.len(),
            cache.models.len(),
        );
    }

    Ok(recommendations)
}

// ---------------------------------------------------------------------------
// Hardware scan
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CpuInfo {
    name: String,
    physical_cores: usize,
    logical_threads: usize,
}

fn default_ram_bandwidth() -> f64 {
    DEFAULT_RAM_BANDWIDTH_GBPS
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MemoryInfo {
    total_bytes: u64,
    available_bytes: u64,
    used_bytes: u64,
    /// RAM bandwidth in GB/s. Not measured: a conservative default is used.
    #[serde(default = "default_ram_bandwidth")]
    bandwidth_gbps: f64,
    #[serde(default = "default_true")]
    bandwidth_estimated: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GpuInfo {
    name: String,
    vendor_id: u32,
    device_id: u32,
    dedicated_vram_bytes: u64,
    shared_memory_bytes: u64,
    gpu_type: String,
    is_software: bool,
    free_vram_bytes: Option<u64>,
    used_vram_bytes: Option<u64>,
    /// Memory bandwidth in GB/s (NVIDIA only, read through NVML).
    #[serde(default)]
    bandwidth_gbps: Option<f64>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HardwareInfo {
    cpu: CpuInfo,
    memory: MemoryInfo,
    gpus: Vec<GpuInfo>,
}

/// Best-effort classification from the adapter name, vendor and VRAM.
/// A heuristic, not a definitive hardware property.
#[cfg_attr(not(windows), allow(dead_code))]
fn classify_gpu(name: &str, vendor_id: u32, dedicated_vram_bytes: u64) -> &'static str {
    let lower = name.to_ascii_lowercase();

    const INTEGRATED: &[&str] = &[
        "iris",
        "uhd graphics",
        "hd graphics",
        "radeon graphics",
        "radeon(tm) graphics",
        "arc graphics",
        "arc(tm) graphics",
    ];
    const DEDICATED: &[&str] = &[
        "geforce", "quadro", "rtx", "gtx", "titan", "tesla", "radeon rx",
        "radeon pro", "instinct", "arc a", "arc b",
    ];

    if INTEGRATED.iter().any(|marker| lower.contains(marker)) {
        "integrated"
    } else if DEDICATED.iter().any(|marker| lower.contains(marker))
        || vendor_id == VENDOR_NVIDIA
        || dedicated_vram_bytes >= 2 * GIB
    {
        "dedicated"
    } else {
        "unknown"
    }
}

/// Fills VRAM and bandwidth from NVML. Matches by name first, then pairs any
/// leftover NVIDIA adapters in order (names can differ slightly between DXGI
/// and NVML).
fn apply_nvml(gpus: &mut [GpuInfo], nvidia: &[NvidiaGpu]) {
    let mut matched: HashSet<usize> = HashSet::new();

    for device in nvidia {
        let by_name = gpus.iter().enumerate().position(|(i, gpu)| {
            !matched.contains(&i) && gpu.name.eq_ignore_ascii_case(&device.name)
        });

        let by_vendor = || {
            gpus.iter().enumerate().position(|(i, gpu)| {
                !matched.contains(&i) && gpu.vendor_id == VENDOR_NVIDIA
            })
        };

        let Some(index) = by_name.or_else(by_vendor) else {
            continue;
        };

        matched.insert(index);

        let gpu = &mut gpus[index];
        gpu.dedicated_vram_bytes = device.total_bytes;
        gpu.free_vram_bytes = Some(device.free_bytes);
        gpu.used_vram_bytes = Some(device.used_bytes);
        gpu.bandwidth_gbps = device.bandwidth_gbps;
        gpu.gpu_type = "dedicated".to_string();
    }
}

#[cfg(windows)]
fn enumerate_gpus() -> Result<Vec<GpuInfo>, String> {
    let factory: IDXGIFactory1 = unsafe {
        CreateDXGIFactory1().map_err(|e| format!("DXGI factory creation failed: {e}"))?
    };

    let mut gpus = Vec::new();

    // Safety limit: no realistic PC has 64 physical GPU adapters.
    for index in 0..64 {
        let adapter = match unsafe { factory.EnumAdapters1(index) } {
            Ok(adapter) => adapter,
            Err(_) => break,
        };

        let desc = match unsafe { adapter.GetDesc1() } {
            Ok(desc) => desc,
            Err(_) => continue,
        };

        // DXGI_ADAPTER_FLAG_SOFTWARE = 0x2 (e.g. Microsoft Basic Render Driver)
        if (desc.Flags & 0x2) != 0 {
            continue;
        }

        let name = String::from_utf16_lossy(&desc.Description)
            .trim_end_matches('\0')
            .to_string();

        let dedicated_vram_bytes = desc.DedicatedVideoMemory as u64;
        let gpu_type = classify_gpu(&name, desc.VendorId, dedicated_vram_bytes);

        gpus.push(GpuInfo {
            name,
            vendor_id: desc.VendorId,
            device_id: desc.DeviceId,
            dedicated_vram_bytes,
            shared_memory_bytes: desc.SharedSystemMemory as u64,
            free_vram_bytes: None,
            used_vram_bytes: None,
            bandwidth_gbps: None,
            gpu_type: gpu_type.to_string(),
            is_software: false,
        });
    }

    Ok(gpus)
}

#[cfg(not(windows))]
fn enumerate_gpus() -> Result<Vec<GpuInfo>, String> {
    Ok(Vec::new())
}

#[tauri::command]
async fn scan_hardware() -> Result<HardwareInfo, String> {
    // Only CPU and memory are needed, so skip the process and disk scans.
    let mut system = System::new()
        .map_err(|e| format!("System initialization failed: {e}"))?;

    system.refresh_cpu_all();
    system.refresh_memory();

    let cpu_name = system
        .cpus()
        .first()
        .map(|cpu| cpu.brand().trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Unknown CPU".to_string());

    let total = system.total_memory();
    let available = system.available_memory();

    let mut gpus = enumerate_gpus()?;
    apply_nvml(&mut gpus, &query_nvidia_gpus());

    Ok(HardwareInfo {
        cpu: CpuInfo {
            name: cpu_name,
            physical_cores: System::physical_core_count().unwrap_or(0),
            logical_threads: system.cpus().len(),
        },
        memory: MemoryInfo {
            total_bytes: total,
            available_bytes: available,
            used_bytes: total.saturating_sub(available),
            bandwidth_gbps: DEFAULT_RAM_BANDWIDTH_GBPS,
            bandwidth_estimated: true,
        },
        gpus,
    })
}

fn to_estimator_hardware(info: &HardwareInfo) -> Hardware {
    let free_vram = |gpu: &GpuInfo| gpu.free_vram_bytes.unwrap_or(gpu.dedicated_vram_bytes);

    // Use the dedicated GPU with the most usable VRAM.
    let best_gpu = info
        .gpus
        .iter()
        .filter(|gpu| gpu.gpu_type == "dedicated" && !gpu.is_software)
        .max_by_key(|gpu| free_vram(gpu));

    let (vram_bytes, gpu_bandwidth_gbps) = match best_gpu {
        Some(gpu) => (free_vram(gpu), gpu.bandwidth_gbps.unwrap_or(0.0)),
        None => (0, 0.0),
    };

    let ram_bandwidth_gbps = if info.memory.bandwidth_gbps.is_finite()
        && info.memory.bandwidth_gbps > 0.0
    {
        info.memory.bandwidth_gbps
    } else {
        0.0
    };

    Hardware {
        ram_bytes: info.memory.available_bytes,
        vram_bytes,
        ram_bandwidth_gbps,
        gpu_bandwidth_gbps,
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_model_recommendations,
            scan_hardware,
            get_catalog_info
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gpu(name: &str, vendor_id: u32, vram_gib: u64, bandwidth: Option<f64>) -> GpuInfo {
        GpuInfo {
            name: name.to_string(),
            vendor_id,
            device_id: 0,
            dedicated_vram_bytes: vram_gib * GIB,
            shared_memory_bytes: 0,
            gpu_type: classify_gpu(name, vendor_id, vram_gib * GIB).to_string(),
            is_software: false,
            free_vram_bytes: None,
            used_vram_bytes: None,
            bandwidth_gbps: bandwidth,
        }
    }

    fn info(gpus: Vec<GpuInfo>) -> HardwareInfo {
        HardwareInfo {
            cpu: CpuInfo {
                name: "Test CPU".into(),
                physical_cores: 8,
                logical_threads: 16,
            },
            memory: MemoryInfo {
                total_bytes: 32 * GIB,
                available_bytes: 24 * GIB,
                used_bytes: 8 * GIB,
                bandwidth_gbps: 40.0,
                bandwidth_estimated: true,
            },
            gpus,
        }
    }

    #[test]
    fn gpu_classification() {
        assert_eq!(classify_gpu("Intel(R) UHD Graphics 630", 0x8086, GIB / 8), "integrated");
        assert_eq!(classify_gpu("AMD Radeon(TM) Graphics", 0x1002, GIB), "integrated");
        assert_eq!(classify_gpu("NVIDIA GeForce RTX 4070", 0x10de, 12 * GIB), "dedicated");
        assert_eq!(classify_gpu("NVIDIA RTX A2000", 0x10de, 6 * GIB), "dedicated");
        assert_eq!(classify_gpu("Intel(R) Arc(TM) B580 Graphics", 0x8086, 12 * GIB), "dedicated");
        assert_eq!(classify_gpu("Mystery Adapter", 0x1234, GIB / 2), "unknown");
    }

    #[test]
    fn picks_the_dedicated_gpu_with_most_vram() {
        let hardware = to_estimator_hardware(&info(vec![
            gpu("NVIDIA GeForce GTX 1650", 0x10de, 4, Some(128.0)),
            gpu("NVIDIA GeForce RTX 3090", 0x10de, 24, Some(936.0)),
            gpu("Intel(R) UHD Graphics", 0x8086, 0, None),
        ]));

        assert_eq!(hardware.vram_bytes, 24 * GIB);
        assert_eq!(hardware.gpu_bandwidth_gbps, 936.0);
        assert_eq!(hardware.ram_bytes, 24 * GIB);
        assert_eq!(hardware.ram_bandwidth_gbps, 40.0);
    }

    #[test]
    fn no_dedicated_gpu_means_no_vram() {
        let hardware = to_estimator_hardware(&info(vec![gpu(
            "Intel(R) Iris(R) Xe Graphics",
            0x8086,
            0,
            None,
        )]));

        assert_eq!(hardware.vram_bytes, 0);
        assert_eq!(hardware.gpu_bandwidth_gbps, 0.0);
    }

    #[test]
    fn nvml_pairs_by_name_then_by_vendor() {
        let mut gpus = vec![
            gpu("NVIDIA GeForce RTX 4060 Laptop GPU", 0x10de, 8, None),
            gpu("Intel(R) UHD Graphics", 0x8086, 0, None),
        ];

        let nvidia = [NvidiaGpu {
            name: "NVIDIA GeForce RTX 4060 Laptop".into(), // slightly different name
            total_bytes: 8 * GIB,
            free_bytes: 6 * GIB,
            used_bytes: 2 * GIB,
            bandwidth_gbps: Some(256.0),
        }];

        apply_nvml(&mut gpus, &nvidia);

        assert_eq!(gpus[0].free_vram_bytes, Some(6 * GIB));
        assert_eq!(gpus[0].bandwidth_gbps, Some(256.0));
        assert_eq!(gpus[1].free_vram_bytes, None);
    }

    #[test]
    fn real_catalog_loads_and_recommends_on_a_big_gpu() {
        let json = std::fs::read_to_string(
            concat!(env!("CARGO_MANIFEST_DIR"), "/resources/catalog.json"),
        )
        .unwrap();
        let catalog: crate::catalog::types::Catalog = serde_json::from_str(&json).unwrap();
        let models = normalize_catalog(&catalog);

        assert_eq!(models.len(), catalog.models.len(), "no entry should be dropped");

        let big = Hardware {
            ram_bytes: 64 * GIB,
            vram_bytes: 24 * GIB,
            ram_bandwidth_gbps: 50.0,
            gpu_bandwidth_gbps: 936.0,
        };

        let recommendations = compute_recommendations(&big, &models, 4096);
        assert!(!recommendations.is_empty());
        assert!(recommendations
            .windows(2)
            .all(|pair| pair[0].model.file_size_bytes >= pair[1].model.file_size_bytes));

        let none = Hardware {
            ram_bytes: GIB,
            vram_bytes: 0,
            ram_bandwidth_gbps: 40.0,
            gpu_bandwidth_gbps: 0.0,
        };
        assert!(compute_recommendations(&none, &models, 4096).is_empty());
    }
}
