use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Catalog {
    pub schema_version: String,
    pub catalog_version: String,
    pub generated_at: String,
    pub model_count: usize,
    pub models: Vec<CatalogModel>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CatalogModel {
    pub id: String,
    pub repo_id: String,
    pub model_name: Option<String>,
    pub file_name: String,
    pub download_url: String,
    pub file_size_bytes: u64,
    pub quantization: String,

    pub architecture: Option<String>,
    pub head_dim: Option<u32>,
    pub head_dim_k: Option<u32>,
    pub head_dim_v: Option<u32>,
    pub kv_bytes_per_element: Option<u32>,
    pub parameters: Option<u64>,
    pub layers: Option<u32>,
    pub attention_heads: Option<u32>,
    pub kv_heads: Option<u32>,
    pub context_length: Option<u32>,
    pub embedding_length: Option<u32>,
    pub file_type: Option<u32>,

    /// Number of GGUF shards the catalog entry represents (1 when absent).
    #[serde(default)]
    pub shard_count: Option<u32>,

    // Mixture-of-Experts data. All optional so older catalogs still load.
    #[serde(default)]
    pub expert_count: Option<u32>,
    #[serde(default)]
    pub expert_used_count: Option<u32>,
    #[serde(default)]
    pub tensor_bytes: Option<u64>,
    #[serde(default)]
    pub expert_tensor_bytes: Option<u64>,

    pub downloads: Option<u64>,
    pub license: Option<String>,
    pub last_modified: Option<String>,
}
