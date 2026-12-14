//! Screenshots pasted into a terminal tab: stored once per content in Ezzio's
//! data folder, so the path typed into the prompt stays valid.

use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::CoreError;

const IMAGE_TYPES: &[&str] = &["png", "jpg", "gif", "webp"];

/// Saves `bytes` as `<root>/attachments/<session or "unsorted">/<16 hex>.<ext>`
/// (the first 16 hex digits of its SHA-256) and returns the path.
pub fn save_image(root: &Path, session: Option<&str>, bytes: &[u8], ext: &str) -> Result<PathBuf, CoreError> {
    if !IMAGE_TYPES.contains(&ext) {
        return Err(CoreError::Invalid(format!("Not an image type Ezzio keeps: {ext}")));
    }
    let folder = session.unwrap_or("unsorted");
    if folder.is_empty() || !folder.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(CoreError::Invalid("Not a session id.".into()));
    }
    let hash = Sha256::digest(bytes);
    let name: String = hash.iter().take(8).map(|b| format!("{b:02x}")).collect();
    let dir = root.join("attachments").join(folder);
    fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{name}.{ext}"));
    if !path.exists() {
        let tmp = dir.join(format!("{name}.{ext}.tmp"));
        fs::write(&tmp, bytes)?;
        fs::rename(&tmp, &path)?;
    }
    Ok(path)
}
