use crate::estimator::{
    memory::{estimate_memory, fits_with_headroom},
    speed::estimate_speed,
    types::*,
};

const MIN_GPU_TOKENS_PER_SECOND: f64 = 15.0;
const MIN_CPU_TOKENS_PER_SECOND: f64 = 8.0;

/// Result of running a model fully on one device.
struct Candidate {
    device: ExecutionDevice,
    memory: u64,
    speed: f64,
    class: ExecutionClass,
}

fn evaluate_device(
    hardware: &Hardware,
    model: &Model,
    device: ExecutionDevice,
    adjustment: Adjustment,
) -> Option<Candidate> {
    let (capacity, minimum_speed) = match device {
        ExecutionDevice::Gpu => (hardware.vram_bytes, MIN_GPU_TOKENS_PER_SECOND),
        ExecutionDevice::Cpu => (hardware.ram_bytes, MIN_CPU_TOKENS_PER_SECOND),
    };

    let memory = estimate_memory(model, device == ExecutionDevice::Gpu, adjustment);

    if capacity == 0 || memory > capacity {
        return None;
    }

    let speed = estimate_speed(hardware, model, &device, adjustment);

    let class = if fits_with_headroom(memory, capacity) && speed >= minimum_speed {
        ExecutionClass::RunWell
    } else {
        ExecutionClass::Tight
    };

    Some(Candidate { device, memory, speed, class })
}

/// Classifies a model on the best device that can hold it. Both devices are
/// evaluated: a RunWell result beats a Tight one, then the faster device
/// wins (GPU on ties). This lets the CPU win when the GPU is bandwidth-starved
/// or its bandwidth is unknown.
pub fn estimate(
    hardware: &Hardware,
    model: &Model,
) -> Estimate {
    let adjustment = DEFAULT_ADJUSTMENT;

    let best = [ExecutionDevice::Gpu, ExecutionDevice::Cpu]
        .into_iter()
        .filter_map(|device| evaluate_device(hardware, model, device, adjustment))
        .reduce(|best, next| {
            let next_is_better = match (next.class, best.class) {
                (ExecutionClass::RunWell, ExecutionClass::Tight) => true,
                (ExecutionClass::Tight, ExecutionClass::RunWell) => false,
                _ => next.speed > best.speed,
            };

            if next_is_better { next } else { best }
        });

    match best {
        Some(candidate) => Estimate {
            memory_bytes: candidate.memory,
            tokens_per_second: candidate.speed,
            class: candidate.class,
            device: Some(candidate.device),
        },
        None => Estimate {
            memory_bytes: estimate_memory(model, true, adjustment),
            tokens_per_second: 0.0,
            class: ExecutionClass::WontRun,
            device: None,
        },
    }
}
