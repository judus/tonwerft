//! Storage and lookup for patches, independently of rack widget state.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use super::{
    super::{document, model::Diagram},
    factory_patches, patch_file,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Source {
    Factory {
        key: String,
    },
    // The file stem is an immutable storage key. The title lives in the patch file.
    User {
        #[serde(rename = "name")]
        key: String,
    },
    File {
        path: PathBuf,
    },
    Snapshot {
        name: String,
    },
}

impl Source {
    pub(super) fn snapshot(name: &str) -> Result<Self> {
        validate_snapshot_name(name)?;
        Ok(Self::Snapshot {
            name: name.to_owned(),
        })
    }

    pub(super) const fn can_save(&self) -> bool {
        matches!(self, Self::User { .. } | Self::File { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PatchEntry {
    pub(super) source: Source,
    pub(super) name: String,
}

pub(super) struct Library {
    user_root: Option<PathBuf>,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            user_root: app_data().map(|root| root.join("tonwerft").join("patches")),
        }
    }
}

impl Library {
    #[cfg(test)]
    pub(super) fn at(user_root: &Path) -> Self {
        Self {
            user_root: Some(user_root.to_owned()),
        }
    }

    pub(super) fn entries(&self, definition: &Diagram) -> Result<Vec<PatchEntry>> {
        let mut entries = Vec::new();
        for patch in factory_patches::CATALOGUE {
            let file = patch
                .read()
                .with_context(|| format!("Invalid factory patch {}", patch.name))?;
            if file.matches(definition) {
                entries.push(PatchEntry {
                    source: Source::Factory {
                        key: patch.key.into(),
                    },
                    name: patch.name.into(),
                });
            }
        }
        entries.extend(self.user_entries(definition)?);
        Ok(entries)
    }

    fn user_entries(&self, definition: &Diagram) -> Result<Vec<PatchEntry>> {
        if self.user_root.is_none() {
            return Ok(Vec::new());
        }
        let folder = self.user_folder(definition)?;
        let files = match fs::read_dir(&folder) {
            Ok(files) => files,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("Could not read patch library {}", folder.display()));
            }
        };
        let mut entries = Vec::new();
        for file in files {
            let file = file?;
            let path = file.path();
            if file.file_type()?.is_file()
                && path
                    .extension()
                    .is_some_and(|extension| extension == patch_file::EXTENSION)
            {
                let key = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .context("A patch filename is not valid UTF-8")?;
                let file = patch_file::read_user(&path)?;
                let name = user_title(&file, key, &path)?.to_owned();
                entries.push(PatchEntry {
                    source: Source::User { key: key.into() },
                    name,
                });
            }
        }
        entries.sort_by_key(|entry| (entry.name.to_lowercase(), entry.name.clone()));
        Ok(entries)
    }

    pub(super) fn load(
        &self,
        source: Source,
        definition: &Diagram,
    ) -> Result<(Diagram, PatchEntry)> {
        let (diagram, name) = match &source {
            Source::Snapshot { name } => {
                validate_snapshot_name(name)?;
                // The effective parameters for a snapshot are embedded in the rack slot.
                (definition.clone(), name.clone())
            }
            Source::Factory { key } => {
                let patch = factory_patches::CATALOGUE
                    .iter()
                    .find(|patch| patch.key == key)
                    .with_context(|| format!("Factory patch {key} is unavailable"))?;
                let diagram = patch
                    .read()
                    .and_then(|file| file.apply_to(definition))
                    .with_context(|| format!("Could not load factory patch {}", patch.name))?;
                (diagram, patch.name.into())
            }
            Source::User { key } => {
                let path = self.user_path(definition, key)?;
                let file = patch_file::read_user(&path)?;
                let diagram = file
                    .apply_to(definition)
                    .with_context(|| format!("Could not apply patch {}", path.display()))?;
                (diagram, user_title(&file, key, &path)?.to_owned())
            }
            Source::File { path } => (
                patch_file::load(path, definition)?,
                path.file_stem()
                    .context("Patch path has no filename")?
                    .to_string_lossy()
                    .into_owned(),
            ),
        };
        Ok((diagram, PatchEntry { source, name }))
    }

    pub(super) fn create(&self, diagram: &Diagram, name: &str) -> Result<PatchEntry> {
        self.check_title(diagram, name, None)?;
        let key = uuid::Uuid::new_v4().to_string();
        let path = self.user_path(diagram, &key)?;
        let folder = self.user_folder(diagram)?;
        fs::create_dir_all(&folder)
            .with_context(|| format!("Could not create patch library {}", folder.display()))?;
        patch_file::save_new(diagram, &path, name)?;
        Ok(PatchEntry {
            source: Source::User { key },
            name: name.into(),
        })
    }

    pub(super) fn rename(&self, source: &Source, diagram: &Diagram, name: &str) -> Result<()> {
        let Source::User { key } = source else {
            anyhow::bail!("Save a user copy before renaming this patch");
        };
        self.check_title(diagram, name, Some(source))?;
        let path = self.user_path(diagram, key)?;
        let mut file = patch_file::read_user(&path)?;
        file.apply_to(diagram)?;
        file.title = Some(name.into());
        document::write(&path, &file)
    }

    pub(super) fn update(&self, source: &Source, diagram: &Diagram) -> Result<String> {
        match source {
            Source::Factory { .. } | Source::Snapshot { .. } => {
                anyhow::bail!("Use Save Patch As to create an editable user patch")
            }
            Source::User { key } => {
                let path = self.user_path(diagram, key)?;
                let file = patch_file::read_user(&path)?;
                file.apply_to(diagram)?;
                let name = user_title(&file, key, &path)?.to_owned();
                patch_file::save_user(diagram, &path, file.title)?;
                Ok(name)
            }
            Source::File { path } => {
                let (_, entry) = self.load(source.clone(), diagram)?;
                patch_file::save(diagram, path)?;
                Ok(entry.name)
            }
        }
    }

    fn check_title(&self, diagram: &Diagram, name: &str, except: Option<&Source>) -> Result<()> {
        validate_name(name)?;
        let normalized = name.to_lowercase();
        ensure!(
            !self
                .user_entries(diagram)?
                .iter()
                .any(|entry| Some(&entry.source) != except
                    && entry.name.to_lowercase() == normalized),
            "A user patch named {name} already exists"
        );
        Ok(())
    }

    fn user_folder(&self, definition: &Diagram) -> Result<PathBuf> {
        Ok(self
            .user_root
            .as_ref()
            .context("The user data directory is unavailable")?
            .join(definition.patch_owner().to_string()))
    }

    fn user_path(&self, definition: &Diagram, name: &str) -> Result<PathBuf> {
        validate_name(name)?;
        Ok(self
            .user_folder(definition)?
            .join(format!("{name}.{}", patch_file::EXTENSION)))
    }
}

fn user_title<'a>(file: &'a patch_file::PatchFile, key: &'a str, path: &Path) -> Result<&'a str> {
    let name = file.title.as_deref().unwrap_or(key);
    validate_name(name).with_context(|| format!("Invalid patch title in {}", path.display()))?;
    Ok(name)
}

fn validate_snapshot_name(name: &str) -> Result<()> {
    ensure!(
        !name.trim().is_empty() && !name.chars().any(char::is_control),
        "An embedded patch needs a name on one line"
    );
    Ok(())
}

fn validate_name(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty()
            && name.len() <= 120
            && name.trim() == name
            && !name.starts_with('.')
            && !name.ends_with('.')
            && !name
                .chars()
                .any(|c| c.is_control() || "/\\:*?\"<>|".contains(c)),
        "Choose a patch name using 1–120 bytes of text without path separators or reserved characters"
    );
    Ok(())
}

fn app_data() -> Option<PathBuf> {
    let absolute_env = |key| {
        env::var_os(key)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    if cfg!(target_os = "windows") {
        absolute_env("APPDATA")
    } else if cfg!(target_os = "macos") {
        absolute_env("HOME").map(|home| home.join("Library").join("Application Support"))
    } else {
        absolute_env("XDG_DATA_HOME")
            .or_else(|| absolute_env("HOME").map(|home| home.join(".local").join("share")))
    }
}
