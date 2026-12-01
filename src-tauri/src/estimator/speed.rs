use crate::estimator::types::{
    Adjustment,
    Hardware,
    Model,
    ExecutionDevice,
};

const EFFICIENCY: f64 = 0.60;

pub fn estimate_speed(
    hardware: &Hardware,
    model: &Model,
    device: &ExecutionDevice,
    adjustment: Adjustment,
) -> f64 {
    let bandwidth = match device {
        ExecutionDevice::Gpu => hardware.gpu_bandwidth_gbps,
        ExecutionDevice::Cpu => hardware.ram_bandwidth_gbps,
    };

    let bytes_per_token = match (model.active_bytes_per_token, model.active_parameters) {
        (Some(bytes), _) => bytes,
        (None, Some(active)) => active as f64 * model.bytes_per_parameter,
        (None, None) => model.file_size_bytes as f64,
    };

    if bandwidth <= 0.0 || bytes_per_token <= 0.0 {
        return 0.0;
    }

    let bandwidth_bytes = bandwidth * 1_000_000_000.0;

    (bandwidth_bytes / bytes_per_token)
        * EFFICIENCY
        * adjustment.speed_multiplier
}