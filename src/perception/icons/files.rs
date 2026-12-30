use std::{env, path::PathBuf};

/// Where scripts/download-models.sh puts the models. Set RUSTDIVE_MODELS to use another folder.
pub fn models_folder() -> PathBuf {
    env::var_os("RUSTDIVE_MODELS").map_or_else(
        || PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/models/omniparser")),
        PathBuf::from,
    )
}
