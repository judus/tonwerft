use std::{fs, io::Write, path::Path};

use anyhow::{Context, Result};
use serde::{Serialize, de::DeserializeOwned};

pub(super) fn directory(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

pub(super) fn read<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let input = fs::read(path).with_context(|| format!("Could not read {}", path.display()))?;
    serde_json::from_slice(&input)
        .with_context(|| format!("Could not read JSON in {}", path.display()))
}

pub(super) fn write(path: &Path, data: &impl Serialize) -> Result<()> {
    let mut staged = tempfile::NamedTempFile::new_in(directory(path))
        .with_context(|| format!("Could not stage {}", path.display()))?;
    serde_json::to_writer_pretty(staged.as_file_mut(), data)
        .with_context(|| format!("Could not write {}", path.display()))?;
    staged.write_all(b"\n")?;
    staged
        .as_file()
        .sync_all()
        .with_context(|| format!("Could not sync {}", path.display()))?;
    staged
        .persist(path)
        .with_context(|| format!("Could not replace {}", path.display()))?;
    Ok(())
}
