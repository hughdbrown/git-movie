//! git-movie core: read-only git access, deterministic history analysis,
//! LLM integration, and the three human-editable stage files
//! (`storyarc.md`, `storyboard.yaml`, `script.md`).

pub mod analysis;
pub mod config;
pub mod filter;
pub mod fixture;
pub mod frontmatter;
pub mod git;
pub mod llm;
pub mod progress;
pub mod prompts;
pub mod refs;
pub mod script;
pub mod stage;
pub mod storyarc;
pub mod storyboard;
pub mod workdir;

use sha2::{Digest, Sha256};

/// The version written into every generated file.
pub const TOOL_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Hex SHA-256 of the given parts, each followed by a NUL so that
/// `("ab","c")` and `("a","bc")` differ.
pub fn hash_parts<I, S>(parts: I) -> String
where
    I: IntoIterator<Item = S>,
    S: AsRef<[u8]>,
{
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part.as_ref());
        hasher.update([0u8]);
    }
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Hex SHA-256 of one string.
pub fn hash_str(text: &str) -> String {
    hash_parts([text])
}

/// The 1-based line number of byte offset `pos` in `text`.
pub fn line_of(text: &str, pos: usize) -> usize {
    text[..pos.min(text.len())].matches('\n').count() + 1
}

/// Parse a duration like `5m`, `90s`, `1m30s`, or a bare number of seconds.
pub fn parse_duration_s(text: &str) -> anyhow::Result<f64> {
    let text = text.trim();
    if let Ok(secs) = text.parse::<f64>() {
        return Ok(secs);
    }
    let mut total = 0.0;
    let mut number = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            number.push(ch);
            continue;
        }
        let value: f64 = number
            .parse()
            .map_err(|_| anyhow::anyhow!("bad duration {text:?}: expected e.g. 5m, 90s, 1m30s"))?;
        number.clear();
        total += match ch {
            'h' => value * 3600.0,
            'm' => value * 60.0,
            's' => value,
            _ => anyhow::bail!("bad duration {text:?}: unknown unit {ch:?}"),
        };
    }
    if !number.is_empty() {
        anyhow::bail!("bad duration {text:?}: number without a unit at the end");
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_parts_separates_parts() {
        assert_ne!(hash_parts(["ab", "c"]), hash_parts(["a", "bc"]));
        assert_eq!(hash_str("x").len(), 64);
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration_s("5m").unwrap(), 300.0);
        assert_eq!(parse_duration_s("1m30s").unwrap(), 90.0);
        assert_eq!(parse_duration_s("42").unwrap(), 42.0);
        assert!(parse_duration_s("5x").is_err());
        assert!(parse_duration_s("5m3").is_err());
    }

    #[test]
    fn line_numbers() {
        assert_eq!(line_of("a\nb\nc", 0), 1);
        assert_eq!(line_of("a\nb\nc", 2), 2);
        assert_eq!(line_of("a\nb\nc", 4), 3);
    }
}
