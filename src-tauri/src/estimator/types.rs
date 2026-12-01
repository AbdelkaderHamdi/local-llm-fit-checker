use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hardware {
    pub ram_bytes: u64,
    pub vram_bytes: u64,
    pub ram_bandwidth_gbps: f64,
    pub gpu_bandwidth_gbps: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Model {
    pub file_size_bytes: u64,
    pub layers: u32,
    pub kv_heads: u32,
    pub head_dim: u32,
    pub context_length: u32,
    pub kv_bytes_per_element: u32,

    pub active_parameters: Option<u64>,
    pub bytes_per_parameter: f64,

    /// Bytes streamed from memory for each generated token, when known
    /// (Mixture-of-Experts models read only the experts they route to).
    /// Takes priority over `active_parameters` and the file size.
    pub active_bytes_per_token: Option<f64>,
}

#[derive(Debug, Clone, Copy)]
pub struct Adjustment {
    pub speed_multiplier: f64,
    pub memory_multiplier: f64,
}

pub const DEFAULT_ADJUSTMENT: Adjustment = Adjustment {
    speed_multiplier: 1.0,
    memory_multiplier: 1.0,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ExecutionClass {
    RunWell,
    Tight,
    WontRun,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ExecutionDevice {
    Gpu,
    Cpu,
}

#[derive(Debug, Clone, Serialize)]
pub struct Estimate {
    pub memory_bytes: u64,
    pub tokens_per_second: f64,
    pub class: ExecutionClass,
    pub device: Option<ExecutionDevice>,
}