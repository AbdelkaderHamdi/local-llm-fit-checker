
use super::{
    classifier::estimate,
    memory::estimate_memory,
    speed::estimate_speed,
    types::{
        Adjustment, ExecutionClass, ExecutionDevice,
        Hardware, Model, DEFAULT_ADJUSTMENT,
    },
};

fn hardware() -> Hardware {
    Hardware {
        ram_bytes: 16 * 1024 * 1024 * 1024,
        vram_bytes: 8 * 1024 * 1024 * 1024,
        ram_bandwidth_gbps: 40.0,
        gpu_bandwidth_gbps: 300.0,
    }
}

fn model() -> Model {
    Model {
        file_size_bytes: 2 * 1024 * 1024 * 1024,
        layers: 32,
        kv_heads: 8,
        head_dim: 128,
        context_length: 4096,
        kv_bytes_per_element: 2,
        active_parameters: None,
        bytes_per_parameter: 0.5,
        active_bytes_per_token: None,
    }
}

#[test]
fn memory_increases_with_context() {
    let mut small = model();
    let mut large = model();

    small.context_length = 2048;
    large.context_length = 8192;

    assert!(
        estimate_memory(&large, true, DEFAULT_ADJUSTMENT)
            > estimate_memory(&small, true, DEFAULT_ADJUSTMENT)
    );
}

#[test]
fn higher_bandwidth_means_higher_speed() {
    let mut hw = hardware();
    let m = model();

    let initial = estimate_speed(
        &hw,
        &m,
        &ExecutionDevice::Gpu,
        DEFAULT_ADJUSTMENT,
    );

    hw.gpu_bandwidth_gbps *= 2.0;

    let increased = estimate_speed(
        &hw,
        &m,
        &ExecutionDevice::Gpu,
        DEFAULT_ADJUSTMENT,
    );

    assert!((increased - initial * 2.0).abs() < 0.001);
}

#[test]
fn active_parameters_are_used_for_moe() {
    let hw = hardware();
    let mut m = model();

    let dense_speed = estimate_speed(
        &hw,
        &m,
        &ExecutionDevice::Gpu,
        DEFAULT_ADJUSTMENT,
    );

    m.active_parameters = Some(500_000_000);

    let moe_speed = estimate_speed(
        &hw,
        &m,
        &ExecutionDevice::Gpu,
        DEFAULT_ADJUSTMENT,
    );

    assert!(moe_speed > dense_speed);
}

#[test]
fn adjustment_changes_memory_and_speed() {
    let hw = hardware();
    let m = model();

    let adjustment = Adjustment {
        memory_multiplier: 1.2,
        speed_multiplier: 0.8,
    };

    let normal_memory =
        estimate_memory(&m, true, DEFAULT_ADJUSTMENT);

    let adjusted_memory =
        estimate_memory(&m, true, adjustment);

    assert!(adjusted_memory > normal_memory);

    let normal_speed = estimate_speed(
        &hw, &m, &ExecutionDevice::Gpu, DEFAULT_ADJUSTMENT,
    );

    let adjusted_speed = estimate_speed(
        &hw, &m, &ExecutionDevice::Gpu, adjustment,
    );

    assert!((adjusted_speed - normal_speed * 0.8).abs() < 0.001);
}

#[test]
fn classifier_returns_a_valid_result() {
    let result = estimate(&hardware(), &model());

    assert!(matches!(
        result.class,
        ExecutionClass::RunWell
            | ExecutionClass::Tight
            | ExecutionClass::WontRun
    ));
}

#[test]
fn fast_gpu_with_room_is_run_well_on_gpu() {
    let result = estimate(&hardware(), &model());

    assert_eq!(result.class, ExecutionClass::RunWell);
    assert_eq!(result.device, Some(ExecutionDevice::Gpu));
}

#[test]
fn model_larger_than_all_memory_wont_run() {
    let mut m = model();
    m.file_size_bytes = 64 * 1024 * 1024 * 1024;

    let result = estimate(&hardware(), &m);

    assert_eq!(result.class, ExecutionClass::WontRun);
    assert_eq!(result.device, None);
}

#[test]
fn cpu_is_used_when_model_does_not_fit_vram() {
    let mut m = model();
    m.file_size_bytes = 6 * 1024 * 1024 * 1024; // > 80% of 8 GiB VRAM with overhead

    let mut hw = hardware();
    hw.vram_bytes = 4 * 1024 * 1024 * 1024;

    let result = estimate(&hw, &m);

    assert_eq!(result.device, Some(ExecutionDevice::Cpu));
}

#[test]
fn cpu_wins_when_gpu_bandwidth_is_unknown() {
    let mut hw = hardware();
    hw.gpu_bandwidth_gbps = 0.0;
    hw.ram_bandwidth_gbps = 200.0;

    let result = estimate(&hw, &model());

    assert_eq!(result.device, Some(ExecutionDevice::Cpu));
    assert_eq!(result.class, ExecutionClass::RunWell);
}

#[test]
fn zero_bandwidth_everywhere_is_tight_not_run_well() {
    let mut hw = hardware();
    hw.gpu_bandwidth_gbps = 0.0;
    hw.ram_bandwidth_gbps = 0.0;

    let result = estimate(&hw, &model());

    assert_eq!(result.class, ExecutionClass::Tight);
}

#[test]
fn active_bytes_per_token_beats_file_size_for_speed() {
    let hw = hardware();
    let dense = estimate_speed(&hw, &model(), &ExecutionDevice::Gpu, DEFAULT_ADJUSTMENT);

    let mut moe = model();
    moe.active_bytes_per_token = Some(model().file_size_bytes as f64 / 8.0);

    let fast = estimate_speed(&hw, &moe, &ExecutionDevice::Gpu, DEFAULT_ADJUSTMENT);

    assert!((fast - dense * 8.0).abs() < 0.001);
}
