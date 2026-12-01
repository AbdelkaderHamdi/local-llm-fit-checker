use crate::estimator::types::{Adjustment, Model};

pub fn estimate_memory(
    model: &Model,
    gpu: bool,
    adjustment: Adjustment,
) -> u64 {
    let kv_cache =
        2.0
        * model.layers as f64
        * model.kv_heads as f64
        * model.head_dim as f64
        * model.context_length as f64
        * model.kv_bytes_per_element as f64;

    let overhead = if gpu {
        1024.0 * 1024.0 * 1024.0
    } else {
        768.0 * 1024.0 * 1024.0
    };

    let base = model.file_size_bytes as f64
        + kv_cache
        + overhead;

    (base * adjustment.memory_multiplier).ceil() as u64
}

pub fn fits_with_headroom(
    required: u64,
    available: u64,
) -> bool {
    required as f64 <= available as f64 * 0.80
}