use nvml_wrapper::{
    enum_wrappers::device::Clock,
    Nvml,
};

/// Used when the real RAM speed is unknown: roughly dual-channel DDR4-3200
/// (51.2 GB/s theoretical), rounded down to stay conservative. The UI flags
/// this value as an estimate.
pub const DEFAULT_RAM_BANDWIDTH_GBPS: f64 = 40.0;

/// Theoretical DDR RAM bandwidth in GB/s.
/// Example: DDR4-3200, dual-channel = 51.2 GB/s.
pub fn ram_bandwidth_gbps(
    data_rate_mt_s: u32,
    channels: u32,
) -> Option<f64> {
    if data_rate_mt_s == 0 || channels == 0 {
        return None;
    }

    Some(
        data_rate_mt_s as f64
            * channels as f64
            * 8.0
            / 1000.0,
    )
}

/// Theoretical GPU memory bandwidth in GB/s.
pub fn gpu_bandwidth_gbps(
    memory_clock_mhz: u32,
    bus_width_bits: u32,
) -> Option<f64> {
    if memory_clock_mhz == 0 || bus_width_bits == 0 {
        return None;
    }

    Some(
        memory_clock_mhz as f64
            * 2.0
            * bus_width_bits as f64
            / 8.0
            / 1000.0,
    )
}

/// One NVIDIA GPU as reported by NVML.
#[derive(Debug, Clone)]
pub struct NvidiaGpu {
    pub name: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub used_bytes: u64,
    pub bandwidth_gbps: Option<f64>,
}

/// Reads every NVIDIA GPU with a single NVML initialisation (init is slow, so
/// it must not be repeated per GPU or per request). A GPU that fails to answer
/// is skipped; the others are still returned. Empty without an NVIDIA driver.
pub fn query_nvidia_gpus() -> Vec<NvidiaGpu> {
    let Ok(nvml) = Nvml::init() else {
        return Vec::new();
    };

    let Ok(count) = nvml.device_count() else {
        return Vec::new();
    };

    (0..count)
        .filter_map(|index| {
            let device = nvml.device_by_index(index).ok()?;
            let name = device.name().ok()?;
            let memory = device.memory_info().ok()?;

            let bandwidth_gbps = device
                .max_clock_info(Clock::Memory)
                .ok()
                .zip(device.memory_bus_width().ok())
                .and_then(|(clock, bus)| gpu_bandwidth_gbps(clock, bus));

            Some(NvidiaGpu {
                name,
                total_bytes: memory.total,
                free_bytes: memory.free,
                used_bytes: memory.used,
                bandwidth_gbps,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ddr4_3200_dual_channel_is_51_2() {
        assert_eq!(ram_bandwidth_gbps(3200, 2), Some(51.2));
    }

    #[test]
    fn gpu_bandwidth_matches_known_card() {
        // RTX 2080 Ti: 7001 MHz memory clock, 352-bit bus -> ~616 GB/s
        let value = gpu_bandwidth_gbps(7001, 352).unwrap();
        assert!((value - 616.088).abs() < 0.01);
    }

    #[test]
    fn zero_inputs_give_none() {
        assert_eq!(ram_bandwidth_gbps(0, 2), None);
        assert_eq!(gpu_bandwidth_gbps(7001, 0), None);
    }
}
