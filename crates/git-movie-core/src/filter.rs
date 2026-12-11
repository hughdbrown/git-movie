//! Which paths may be analysed or sent to an LLM, and redaction of text.

use std::borrow::Cow;
use std::sync::LazyLock;

use anyhow::{Context, Result};
use globset::{Glob, GlobSet, GlobSetBuilder};
use regex::Regex;

/// File names that commonly hold secrets. Nothing from these is ever sent.
const SECRET_PATTERNS: &[&str] = &[
    ".env",
    ".env.*",
    "*.pem",
    "*.key",
    "*.p12",
    "*.pfx",
    "*.jks",
    "*.keystore",
    "id_rsa*",
    "id_dsa*",
    "id_ed25519*",
    "*credentials*",
    "*secret*",
    ".npmrc",
    ".pypirc",
    ".netrc",
    "*.tfvars",
    "*.kdbx",
    ".htpasswd",
];

/// Vendored or generated paths: present in history, but not the project's
/// own work, so they are left out of churn and of prompts.
const VENDORED_PATTERNS: &[&str] = &[
    "vendor/**",
    "node_modules/**",
    "third_party/**",
    "third-party/**",
    "dist/**",
    "build/**",
    "target/**",
    "*.min.js",
    "*.min.css",
    "*.lock",
    "package-lock.json",
    "pnpm-lock.yaml",
    "go.sum",
    "*.map",
    "*.snap",
];

static REDACTIONS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    [
        (r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}", "<email>"),
        (r"://[^/\s:@]+:[^/\s@]+@", "://<credentials>@"),
        (
            r"\b(ghp_|gho_|ghs_|github_pat_|sk-|xox[baprs]-|AKIA|AIza)[A-Za-z0-9_\-]{8,}",
            "<token>",
        ),
        (
            r#"(?i)\b(api[_-]?key|token|secret|password|passwd)(\s*[:=]\s*)["']?[^\s"',;]{6,}["']?"#,
            "$1$2<redacted>",
        ),
    ]
    .into_iter()
    .map(|(pattern, with)| (Regex::new(pattern).expect("static regex"), with))
    .collect()
});

/// Path and text filtering shared by every stage.
#[derive(Debug)]
pub struct Filter {
    exclude: GlobSet,
    secret: GlobSet,
    vendored: GlobSet,
    redact: bool,
    key: String,
}

fn glob_set(patterns: &[impl AsRef<str>]) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        let pattern = pattern.as_ref();
        // Match at any depth, as a .gitignore entry would.
        for form in [pattern.to_string(), format!("**/{pattern}")] {
            builder.add(Glob::new(&form).with_context(|| format!("bad glob {pattern:?}"))?);
        }
    }
    builder.build().context("building glob set")
}

impl Filter {
    pub fn new(excludes: &[String], redact: bool) -> Result<Self> {
        Ok(Self {
            exclude: glob_set(excludes)?,
            secret: glob_set(SECRET_PATTERNS)?,
            vendored: glob_set(VENDORED_PATTERNS)?,
            redact,
            key: format!("{excludes:?}|{redact}"),
        })
    }

    /// May content or the name of this path leave the machine?
    pub fn sendable(&self, path: &str) -> bool {
        !self.secret.is_match(path) && !self.exclude.is_match(path)
    }

    /// Does this path count as the project's own work?
    pub fn analyzable(&self, path: &str) -> bool {
        self.sendable(path) && !self.vendored.is_match(path)
    }

    /// Mask emails, credentials and token-shaped strings when `--redact`.
    pub fn redact<'a>(&self, text: &'a str) -> Cow<'a, str> {
        if !self.redact {
            return Cow::Borrowed(text);
        }
        let mut out = Cow::Borrowed(text);
        for (regex, with) in REDACTIONS.iter() {
            if let Cow::Owned(changed) = regex.replace_all(&out, *with) {
                out = Cow::Owned(changed);
            }
        }
        out
    }

    /// Identifies the filter in cache keys.
    pub fn key(&self) -> &str {
        &self.key
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_and_vendored() {
        let f = Filter::new(&["docs/private/**".to_string()], false).unwrap();
        assert!(!f.sendable(".env"));
        assert!(!f.sendable("config/.env.production"));
        assert!(!f.sendable("keys/server.pem"));
        assert!(!f.sendable("docs/private/plan.md"));
        assert!(f.sendable("src/main.rs"));
        assert!(!f.analyzable("vendor/lib/x.go"));
        assert!(!f.analyzable("Cargo.lock"));
        assert!(f.analyzable("src/lib.rs"));
    }

    #[test]
    fn redaction() {
        let on = Filter::new(&[], true).unwrap();
        let text = "mail bob@example.com url https://u:p@host/x key ghp_abcdefgh12345 api_key = \"abcdef123\"";
        let out = on.redact(text);
        assert!(!out.contains("bob@example.com"));
        assert!(!out.contains("u:p@"));
        assert!(!out.contains("ghp_abcdefgh12345"));
        assert!(!out.contains("abcdef123"));
        let off = Filter::new(&[], false).unwrap();
        assert_eq!(off.redact(text), text);
    }
}
