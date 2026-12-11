//! What every stage is handed: where to cache, which model, how to write.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;

use crate::config::Config;
use crate::llm::Llm;
use crate::workdir::{Workdir, Written};

pub struct Ctx<'a> {
    pub workdir: &'a Workdir,
    /// The config directory (prompt overrides live under it).
    pub home: &'a Path,
    pub config: &'a Config,
    pub llm: &'a dyn Llm,
    /// Print the plan and estimates, call no model, write nothing.
    pub dry_run: bool,
    /// Overwrite hand-edited outputs.
    pub force: bool,
    /// Timestamp for front matter, RFC 3339.
    pub generated_at: String,
}

impl Ctx<'_> {
    /// Write a whole output file, diverting to `.new` when the existing
    /// file was edited by hand and `--force` was not given.
    pub fn write(
        &self,
        path: &Path,
        content: &str,
        segments: BTreeMap<String, String>,
    ) -> Result<Written> {
        let protect = self.workdir.hand_edited(path);
        self.workdir
            .write_output(path, content, segments, protect, self.force)
    }
}

/// The current time for front matter; `SOURCE_DATE_EPOCH` pins it, so a
/// rerun can be byte-identical.
pub fn now_rfc3339() -> String {
    let pinned = std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .and_then(|secs| chrono::DateTime::from_timestamp(secs, 0));
    pinned
        .unwrap_or_else(chrono::Utc::now)
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}
