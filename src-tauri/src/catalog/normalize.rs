use std::collections::{BTreeMap, HashSet};
use serde::Serialize;
use super::types::{Catalog, CatalogModel};

/// GGUF files do not record the runtime KV-cache precision. llama.cpp uses
/// F16 by default, so assume 2 bytes per element when the catalog omits it.
pub const DEFAULT_KV_BYTES_PER_ELEMENT: u32 = 2;

#[derive(Debug, Clone, Serialize)]
pub struct NormalizedModel {
    pub repo_id: String,
    pub model_name: String,
    pub quantization: String,
    pub file_names: Vec<String>,
    pub download_url: String,
    pub file_size_bytes: u64,

    pub parameters: Option<u64>,
    pub head_dim: Option<u32>,
    pub kv_bytes_per_element: Option<u32>,
    pub layers: Option<u32>,
    pub attention_heads: Option<u32>,
    pub kv_heads: Option<u32>,
    pub context_length: Option<u32>,
    pub embedding_length: Option<u32>,

    pub expert_count: Option<u32>,
    pub expert_used_count: Option<u32>,
    pub tensor_bytes: Option<u64>,
    pub expert_tensor_bytes: Option<u64>,
}

fn is_auxiliary_file(file_name: &str) -> bool {
    file_name
        .split(['/', '\\'])
        .any(|part| part.eq_ignore_ascii_case("MTP"))
}

/// Parses `<prefix>-00001-of-00003.gguf` into (prefix, index, total).
fn shard_info(file_name: &str) -> Option<(String, usize, usize)> {
    let stem = file_name.strip_suffix(".gguf")?;
    let (head, total) = stem.rsplit_once("-of-")?;
    let (prefix, index) = head.rsplit_once('-')?;

    Some((
        prefix.to_string(),
        index.parse().ok()?,
        total.parse().ok()?,
    ))
}

/// Turns one group of catalog rows (one model file or all its shards) into a
/// single model. Returns an error for a broken group so the caller can skip
/// it without losing the rest of the catalog.
fn normalize_group(mut files: Vec<&CatalogModel>) -> Result<NormalizedModel, String> {
    // Shards first, in order, so `download_url` points at shard 1.
    files.sort_by_key(|f| {
        shard_info(&f.file_name).map(|s| s.1).unwrap_or(0)
    });

    let first = files[0];

    let shard_details: Vec<_> = files
        .iter()
        .filter_map(|file| shard_info(&file.file_name))
        .collect();

    // The bundled catalog lists a sharded model as ONE entry (shard 1) whose
    // size is already the total. Only validate shard sets that list several rows.
    let aggregated = files.len() == 1 && first.shard_count.unwrap_or(1) > 1;

    if !aggregated {
        if let Some((_, _, expected)) = shard_details.first() {
            let indices: HashSet<usize> =
                shard_details.iter().map(|(_, index, _)| *index).collect();

            if shard_details.len() != files.len()
                || shard_details.len() != *expected
                || indices.len() != *expected
                || shard_details.iter().any(|(_, _, total)| total != expected)
                || !(1..=*expected).all(|index| indices.contains(&index))
            {
                return Err(format!(
                    "Incomplete or inconsistent GGUF shards: {}",
                    first.file_name
                ));
            }
        } else if files.len() != 1 {
            return Err(format!(
                "Unexpected duplicate GGUF files: {}",
                first.file_name
            ));
        }
    }

    let total_size = files.iter().try_fold(0u64, |sum, file| {
        sum.checked_add(file.file_size_bytes)
            .ok_or_else(|| "GGUF file size overflow".to_string())
    })?;

    let model_name = files
        .iter()
        .find_map(|file| file.model_name.clone())
        .unwrap_or_else(|| {
            first
                .repo_id
                .rsplit('/')
                .next()
                .unwrap_or(&first.repo_id)
                .to_string()
        });

    Ok(NormalizedModel {
        repo_id: first.repo_id.clone(),
        model_name,
        quantization: first.quantization.clone(),
        file_names: files.iter().map(|file| file.file_name.clone()).collect(),
        download_url: first.download_url.clone(),
        file_size_bytes: total_size,
        head_dim: files
            .iter()
            .find_map(|f| f.head_dim.or(f.head_dim_k).or(f.head_dim_v)),
        // Catalog v2 does not ship a KV-cache element size; fall back to F16.
        kv_bytes_per_element: files
            .iter()
            .find_map(|f| f.kv_bytes_per_element)
            .or(Some(DEFAULT_KV_BYTES_PER_ELEMENT)),
        parameters: files.iter().find_map(|f| f.parameters),
        layers: files.iter().find_map(|f| f.layers),
        attention_heads: files.iter().find_map(|f| f.attention_heads),
        kv_heads: files.iter().find_map(|f| f.kv_heads),
        context_length: files.iter().find_map(|f| f.context_length),
        embedding_length: files.iter().find_map(|f| f.embedding_length),
        expert_count: files.iter().find_map(|f| f.expert_count),
        expert_used_count: files.iter().find_map(|f| f.expert_used_count),
        tensor_bytes: files.iter().find_map(|f| f.tensor_bytes),
        expert_tensor_bytes: files.iter().find_map(|f| f.expert_tensor_bytes),
    })
}

/// Groups catalog rows into models. A broken group is skipped (and logged)
/// instead of failing the whole catalog.
pub fn normalize_catalog(catalog: &Catalog) -> Vec<NormalizedModel> {
    let mut groups: BTreeMap<String, Vec<&CatalogModel>> = BTreeMap::new();

    for model in &catalog.models {
        if is_auxiliary_file(&model.file_name) {
            continue;
        }

        let stem = shard_info(&model.file_name)
            .map(|info| info.0)
            .unwrap_or_else(|| model.file_name.clone());

        let key = format!("{}|{}|{}", model.repo_id, model.quantization, stem);

        groups.entry(key).or_default().push(model);
    }

    groups
        .into_values()
        .filter_map(|files| match normalize_group(files) {
            Ok(model) => Some(model),
            Err(error) => {
                eprintln!("Skipping catalog entry: {error}");
                None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog_model(
        file_name: &str,
        size: u64,
    ) -> CatalogModel {
        CatalogModel {
            id: "test".to_string(),
            repo_id: "org/repo".to_string(),
            model_name: Some("Test Model".to_string()),
            file_name: file_name.to_string(),
            download_url: "https://example.com/model.gguf".to_string(),
            file_size_bytes: size,
            quantization: "Q4_K_M".to_string(),
            architecture: Some("llama".to_string()),
            head_dim: None,
            head_dim_k: Some(128),
            head_dim_v: Some(128),
            kv_bytes_per_element: None,
            parameters: None,
            layers: Some(32),
            attention_heads: Some(32),
            kv_heads: Some(8),
            context_length: Some(8192),
            embedding_length: Some(4096),
            file_type: None,
            shard_count: None,
            expert_count: None,
            expert_used_count: None,
            tensor_bytes: None,
            expert_tensor_bytes: None,
            downloads: None,
            license: None,
            last_modified: None,
        }
    }

    fn catalog(models: Vec<CatalogModel>) -> Catalog {
        Catalog {
            schema_version: "2.0.0".to_string(),
            catalog_version: "test".to_string(),
            generated_at: "2026-01-01T00:00:00Z".to_string(),
            model_count: models.len(),
            models,
        }
    }

    #[test]
    fn maps_head_dim_k_and_defaults_kv_bytes() {
        let normalized = normalize_catalog(&catalog(vec![catalog_model(
            "model-Q4_K_M.gguf",
            4_000_000_000,
        )]));

        assert_eq!(normalized.len(), 1);
        assert_eq!(normalized[0].head_dim, Some(128));
        assert_eq!(
            normalized[0].kv_bytes_per_element,
            Some(DEFAULT_KV_BYTES_PER_ELEMENT)
        );
    }

    #[test]
    fn explicit_head_dim_and_kv_bytes_win() {
        let mut model = catalog_model("model-Q4_K_M.gguf", 4_000_000_000);
        model.head_dim = Some(64);
        model.kv_bytes_per_element = Some(1);

        let normalized = normalize_catalog(&catalog(vec![model]));

        assert_eq!(normalized[0].head_dim, Some(64));
        assert_eq!(normalized[0].kv_bytes_per_element, Some(1));
    }

    #[test]
    fn auxiliary_mtp_directories_are_skipped() {
        let normalized = normalize_catalog(&catalog(vec![
            catalog_model("model-Q4_K_M.gguf", 4_000_000_000),
            catalog_model("MTP/model-Q4_K_M.gguf", 1_000_000_000),
        ]));

        assert_eq!(normalized.len(), 1);
        assert_eq!(normalized[0].file_names.len(), 1);
    }

    #[test]
    fn shard_names_are_parsed() {
        assert_eq!(
            shard_info("dir/Model-Q8_0-00002-of-00003.gguf"),
            Some(("dir/Model-Q8_0".to_string(), 2, 3))
        );
        assert_eq!(shard_info("Model-Q8_0.gguf"), None);
    }

    #[test]
    fn complete_shard_set_is_summed_in_order() {
        let normalized = normalize_catalog(&catalog(vec![
            catalog_model("Model-Q8_0-00002-of-00002.gguf", 3_000_000_000),
            catalog_model("Model-Q8_0-00001-of-00002.gguf", 4_000_000_000),
        ]));

        assert_eq!(normalized.len(), 1);
        assert_eq!(normalized[0].file_size_bytes, 7_000_000_000);
        assert!(normalized[0].file_names[0].contains("00001"));
    }

    #[test]
    fn incomplete_shard_set_is_skipped_not_fatal() {
        let normalized = normalize_catalog(&catalog(vec![
            catalog_model("Broken-Q8_0-00001-of-00003.gguf", 1_000_000_000),
            catalog_model("Broken-Q8_0-00002-of-00003.gguf", 1_000_000_000),
            catalog_model("Good-Q4_K_M.gguf", 2_000_000_000),
        ]));

        assert_eq!(normalized.len(), 1);
        assert_eq!(normalized[0].file_size_bytes, 2_000_000_000);
    }

    #[test]
    fn single_aggregated_shard_entry_keeps_its_total_size() {
        let mut model =
            catalog_model("Model-Q8_0-00001-of-00002.gguf", 9_000_000_000);
        model.shard_count = Some(2);

        let normalized = normalize_catalog(&catalog(vec![model]));

        assert_eq!(normalized.len(), 1);
        assert_eq!(normalized[0].file_size_bytes, 9_000_000_000);
    }
}
