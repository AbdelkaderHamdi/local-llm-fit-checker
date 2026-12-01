
use std::fs;

use tauri::{
    path::BaseDirectory,
    AppHandle,
    Manager,
};

use super::types::Catalog;

pub fn load_catalog(app: &AppHandle) -> Result<Catalog, String> {
    let catalog_path = app
        .path()
        .resolve("resources/catalog.json", BaseDirectory::Resource)
        .map_err(|e| format!("Failed to resolve catalog path: {e}"))?;

    let content = fs::read_to_string(&catalog_path)
        .map_err(|e| format!("Failed to read catalog: {e}"))?;

    let catalog: Catalog = serde_json::from_str(&content)
        .map_err(|e| format!("Failed to parse catalog JSON: {e}"))?;

    Ok(catalog)
}
