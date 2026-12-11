//! The workdir: caches, bare clones, and the edit-safety record.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{hash_str, progress};

/// Root of everything git-movie keeps between runs.
#[derive(Clone, Debug)]
pub struct Workdir {
    root: PathBuf,
}

/// What git-movie last wrote to one output file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OutputRecord {
    pub file: String,
    /// Per-segment hashes, for `script.md`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub segments: BTreeMap<String, String>,
}

/// Where a write ended up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Written {
    /// The requested path.
    InPlace(PathBuf),
    /// `<path>.new`, because the file was edited by hand and `--force` was
    /// not given.
    Beside(PathBuf),
}

impl Written {
    pub fn path(&self) -> &Path {
        match self {
            Written::InPlace(path) | Written::Beside(path) => path,
        }
    }
}

impl Workdir {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn clones_dir(&self) -> PathBuf {
        self.root.join("repos")
    }

    /// A file path inside `cache/<kind>/`, creating the directory.
    pub fn cache_path(&self, kind: &str, key: &str, ext: &str) -> Result<PathBuf> {
        let dir = self.root.join("cache").join(kind);
        std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        Ok(dir.join(format!("{key}.{ext}")))
    }

    /// A cached JSON value, or `None` on a miss or an unreadable entry.
    pub fn cache_get<T: DeserializeOwned>(&self, kind: &str, key: &str) -> Option<T> {
        let path = self
            .root
            .join("cache")
            .join(kind)
            .join(format!("{key}.json"));
        let text = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn cache_put<T: Serialize>(&self, kind: &str, key: &str, value: &T) -> Result<()> {
        let path = self.cache_path(kind, key, "json")?;
        let text = serde_json::to_string(value).context("serializing cache entry")?;
        std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))
    }

    fn state_path(&self) -> PathBuf {
        self.root.join("state").join("outputs.json")
    }

    fn load_state(&self) -> BTreeMap<String, OutputRecord> {
        std::fs::read_to_string(self.state_path())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn output_key(path: &Path) -> String {
        std::path::absolute(path)
            .unwrap_or_else(|_| path.to_path_buf())
            .display()
            .to_string()
    }

    /// What was last written to `path`, if git-movie wrote it.
    pub fn record(&self, path: &Path) -> Option<OutputRecord> {
        self.load_state().remove(&Self::output_key(path))
    }

    /// Whether `path` exists with content git-movie did not write.
    pub fn hand_edited(&self, path: &Path) -> bool {
        match std::fs::read_to_string(path) {
            Err(_) => false,
            Ok(text) => self
                .record(path)
                .is_none_or(|record| record.file != hash_str(&text)),
        }
    }

    /// Write an output file without silently destroying hand edits.
    ///
    /// When `protect` is true and `--force` was not given, the content goes
    /// to `<path>.new` and the record is left alone, so the edit is still
    /// detected next time.
    pub fn write_output(
        &self,
        path: &Path,
        content: &str,
        segments: BTreeMap<String, String>,
        protect: bool,
        force: bool,
    ) -> Result<Written> {
        if protect && !force {
            let mut beside = path.as_os_str().to_owned();
            beside.push(".new");
            let beside = PathBuf::from(beside);
            std::fs::write(&beside, content)
                .with_context(|| format!("writing {}", beside.display()))?;
            progress::warn(format!(
                "{} was edited by hand; wrote {} instead (use --force to overwrite)",
                path.display(),
                beside.display()
            ));
            return Ok(Written::Beside(beside));
        }
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        std::fs::write(path, content).with_context(|| format!("writing {}", path.display()))?;
        let mut state = self.load_state();
        state.insert(
            Self::output_key(path),
            OutputRecord {
                file: hash_str(content),
                segments,
            },
        );
        let state_path = self.state_path();
        if let Some(parent) = state_path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        std::fs::write(&state_path, serde_json::to_string_pretty(&state)?)
            .with_context(|| format!("writing {}", state_path.display()))?;
        Ok(Written::InPlace(path.to_path_buf()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_hand_edits() {
        let tmp = tempfile::tempdir().unwrap();
        let wd = Workdir::new(tmp.path().join("wd"));
        let out = tmp.path().join("out.md");

        // First write: nothing to protect.
        assert!(!wd.hand_edited(&out));
        let w = wd
            .write_output(&out, "one", BTreeMap::new(), false, false)
            .unwrap();
        assert_eq!(w, Written::InPlace(out.clone()));
        assert!(!wd.hand_edited(&out));

        // A hand edit is detected and diverted to .new.
        std::fs::write(&out, "edited").unwrap();
        assert!(wd.hand_edited(&out));
        let w = wd
            .write_output(&out, "two", BTreeMap::new(), true, false)
            .unwrap();
        assert!(matches!(w, Written::Beside(_)));
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "edited");
        assert_eq!(std::fs::read_to_string(w.path()).unwrap(), "two");
        assert!(wd.hand_edited(&out), "the edit is still detected next time");

        // --force overwrites.
        wd.write_output(&out, "three", BTreeMap::new(), true, true)
            .unwrap();
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "three");
        assert!(!wd.hand_edited(&out));
    }

    #[test]
    fn unknown_existing_file_counts_as_edited() {
        let tmp = tempfile::tempdir().unwrap();
        let wd = Workdir::new(tmp.path().join("wd"));
        let out = tmp.path().join("mine.md");
        std::fs::write(&out, "written by a person").unwrap();
        assert!(wd.hand_edited(&out));
    }

    #[test]
    fn cache_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let wd = Workdir::new(tmp.path());
        assert_eq!(wd.cache_get::<Vec<u32>>("llm", "k"), None);
        wd.cache_put("llm", "k", &vec![1u32, 2]).unwrap();
        assert_eq!(wd.cache_get::<Vec<u32>>("llm", "k"), Some(vec![1, 2]));
    }
}
