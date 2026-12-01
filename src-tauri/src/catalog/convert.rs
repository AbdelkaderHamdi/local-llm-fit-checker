use crate::estimator::types::Model;

use super::normalize::NormalizedModel;

pub fn to_estimator_model(
    model: &NormalizedModel,
    selected_context: u32,
) -> Result<Model, String> {
    let layers = model.layers
        .ok_or_else(|| format!("Missing layers: {}", model.model_name))?;

    let kv_heads = model.kv_heads
        .ok_or_else(|| format!("Missing KV heads: {}", model.model_name))?;

    let head_dim = model.head_dim
        .ok_or_else(|| format!("Missing head dimension: {}", model.model_name))?;

    let max_context = model.context_length
        .ok_or_else(|| format!("Missing context length: {}", model.model_name))?;

    let kv_bytes = model.kv_bytes_per_element
        .ok_or_else(|| format!("Missing KV precision: {}", model.model_name))?;

    if selected_context == 0 || layers == 0 || kv_heads == 0 || head_dim == 0 {
        return Err(format!("Invalid model metadata: {}", model.model_name));
    }

    if max_context == 0 {
        return Err(format!("Invalid maximum context: {}", model.model_name));
    }

    let context_length = selected_context.min(max_context);

    Ok(Model {
        file_size_bytes: model.file_size_bytes,
        layers,
        kv_heads,
        head_dim,
        context_length,
        kv_bytes_per_element: kv_bytes,
        active_parameters: model.parameters.filter(|&p| p > 0),
        bytes_per_parameter: model
            .parameters
            .filter(|&p| p > 0)
            .map(|p| model.file_size_bytes as f64 / p as f64)
            .unwrap_or(0.0),
        active_bytes_per_token: moe_active_bytes(model),
    })
}

/// Bytes read per token for a Mixture-of-Experts model: the shared tensors
/// plus only the routed share of the expert tensors. `None` for dense models
/// or when the catalog lacks the data (the estimator then assumes dense).
fn moe_active_bytes(model: &NormalizedModel) -> Option<f64> {
    let count = model.expert_count.filter(|&c| c > 1)?;
    let used = model.expert_used_count.filter(|&u| u > 0 && u < count)?;
    let total = model.tensor_bytes.filter(|&t| t > 0)?;
    let experts = model.expert_tensor_bytes.filter(|&e| e > 0 && e <= total)?;

    let shared = (total - experts) as f64;
    Some(shared + experts as f64 * used as f64 / count as f64)
}
    
#[cfg(test)]
mod tests {
    use super::*;

    fn model(
        experts: Option<u32>,
        used: Option<u32>,
        tensors: Option<u64>,
        expert_bytes: Option<u64>,
    ) -> NormalizedModel {
        NormalizedModel {
            repo_id: "org/repo".into(),
            model_name: "Test".into(),
            quantization: "Q4_K_M".into(),
            file_names: vec!["m.gguf".into()],
            download_url: String::new(),
            file_size_bytes: 10_000,
            parameters: None,
            head_dim: Some(128),
            kv_bytes_per_element: Some(2),
            layers: Some(32),
            attention_heads: Some(32),
            kv_heads: Some(8),
            context_length: Some(8192),
            embedding_length: Some(4096),
            expert_count: experts,
            expert_used_count: used,
            tensor_bytes: tensors,
            expert_tensor_bytes: expert_bytes,
        }
    }

    #[test]
    fn moe_reads_shared_plus_routed_experts() {
        // 1000 shared + 9000 expert bytes, 2 of 8 experts used -> 1000 + 2250
        let m = model(Some(8), Some(2), Some(10_000), Some(9_000));
        assert_eq!(moe_active_bytes(&m), Some(3_250.0));
    }

    #[test]
    fn dense_or_incomplete_models_have_no_moe_bytes() {
        assert_eq!(moe_active_bytes(&model(Some(0), Some(0), Some(10_000), Some(0))), None);
        assert_eq!(moe_active_bytes(&model(Some(8), Some(8), Some(10_000), Some(9_000))), None);
        assert_eq!(moe_active_bytes(&model(Some(8), Some(2), None, Some(9_000))), None);
        assert_eq!(moe_active_bytes(&model(Some(8), Some(2), Some(10_000), Some(20_000))), None);
    }

    #[test]
    fn conversion_clamps_context_to_model_maximum() {
        let m = model(None, None, None, None);
        let converted = to_estimator_model(&m, 100_000).unwrap();
        assert_eq!(converted.context_length, 8192);
    }
}
