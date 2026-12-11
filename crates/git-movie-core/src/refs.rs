//! Provenance refs: `[a1b2c3d]` and `[path:40-88@a1b2c3d]`.
//!
//! Every claim in the narrative files points at evidence with one of
//! these. Each stage extracts the refs from what it reads or generates and
//! checks them against the repository.

use std::fmt;
use std::sync::LazyLock;

use anyhow::Result;
use regex::Regex;

use crate::git::Repo;

static REF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\[(?:([^\[\]\s@:]+)(?::(\d+)-(\d+))?@)?([0-9a-f]{7,40})\]").expect("static regex")
});

static CUE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\[cue:\s*([A-Za-z0-9_.#-]+)\s*\]\]").expect("static regex"));

/// One piece of evidence.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Ref {
    pub sha: String,
    pub path: Option<String>,
    /// 1-based inclusive line range.
    pub lines: Option<(usize, usize)>,
}

impl fmt::Display for Ref {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.path, self.lines) {
            (Some(path), Some((a, b))) => write!(f, "[{path}:{a}-{b}@{}]", self.sha),
            (Some(path), None) => write!(f, "[{path}@{}]", self.sha),
            (None, _) => write!(f, "[{}]", self.sha),
        }
    }
}

/// A ref and the 1-based line of the text it was found on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Located {
    pub reference: Ref,
    pub line: usize,
}

/// Every ref in `text`, in order.
pub fn extract(text: &str) -> Vec<Located> {
    REF.captures_iter(text)
        .map(|caps| {
            let whole = caps.get(0).expect("group 0");
            Located {
                reference: Ref {
                    sha: caps[4].to_string(),
                    path: caps.get(1).map(|m| m.as_str().to_string()),
                    lines: match (caps.get(2), caps.get(3)) {
                        (Some(a), Some(b)) => Some((
                            a.as_str().parse().unwrap_or(0),
                            b.as_str().parse().unwrap_or(0),
                        )),
                        _ => None,
                    },
                },
                line: crate::line_of(text, whole.start()),
            }
        })
        .collect()
}

/// Parse a string that is exactly one ref, with or without brackets.
pub fn parse_one(text: &str) -> Option<Ref> {
    let text = text.trim();
    let bracketed = if text.starts_with('[') {
        text.to_string()
    } else {
        format!("[{text}]")
    };
    let found = extract(&bracketed);
    match found.as_slice() {
        [one] if REF.find(&bracketed)?.len() == bracketed.len() => Some(one.reference.clone()),
        _ => None,
    }
}

/// The cue ids in `text`, each with the byte range of its marker.
pub fn cues(text: &str) -> Vec<(String, std::ops::Range<usize>)> {
    CUE.captures_iter(text)
        .map(|caps| (caps[1].to_string(), caps.get(0).expect("group 0").range()))
        .collect()
}

/// `text` without refs and cue markers, whitespace tidied: what is spoken
/// and what subtitles show.
pub fn strip_markup(text: &str) -> String {
    let no_cues = CUE.replace_all(text, " ");
    let no_refs = REF.replace_all(&no_cues, "");
    let mut out = String::with_capacity(no_refs.len());
    for word in no_refs.split_whitespace() {
        // A ref before punctuation leaves "word ." behind.
        if !out.is_empty() && !matches!(word, "." | "," | ";" | ":" | "!" | "?") {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// Why a ref does not hold, or `None` when it does.
pub fn check(repo: &Repo, reference: &Ref) -> Result<Option<String>> {
    if !repo.commit_exists(&reference.sha) {
        return Ok(Some(format!(
            "{reference}: commit {} does not exist",
            reference.sha
        )));
    }
    let Some(path) = &reference.path else {
        return Ok(None);
    };
    let Some(count) = repo.line_count(&reference.sha, path)? else {
        return Ok(Some(format!(
            "{reference}: {path} does not exist (or is binary) at {}",
            reference.sha
        )));
    };
    if let Some((start, end)) = reference.lines
        && (start == 0 || end < start || end > count)
    {
        return Ok(Some(format!(
            "{reference}: lines {start}-{end} are outside {path}, which has {count} lines at {}",
            reference.sha
        )));
    }
    Ok(None)
}

/// Check every ref in `text`; one message per problem, with its line.
pub fn check_text(repo: &Repo, text: &str) -> Result<Vec<String>> {
    let mut problems = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for located in extract(text) {
        if !seen.insert(located.reference.clone()) {
            continue;
        }
        if let Some(problem) = check(repo, &located.reference)? {
            problems.push(format!("line {}: {problem}", located.line));
        }
    }
    Ok(problems)
}

/// Check the refs inside a JSON reply: every string is scanned, and every
/// string under an `evidence`, `ref` or `location` key must be exactly one
/// ref. Problems come back as text, ready to hand to the model.
pub fn check_value(repo: &Repo, value: &serde_json::Value) -> Vec<String> {
    fn walk(value: &serde_json::Value, key: &str, strict: &mut Vec<String>, all: &mut String) {
        match value {
            serde_json::Value::String(text) => {
                if matches!(key, "evidence" | "ref" | "location") {
                    strict.push(text.clone());
                }
                all.push_str(text);
                all.push('\n');
            }
            serde_json::Value::Array(items) => {
                items.iter().for_each(|item| walk(item, key, strict, all))
            }
            serde_json::Value::Object(map) => map.iter().for_each(|(k, v)| walk(v, k, strict, all)),
            _ => {}
        }
    }
    let (mut strict, mut all) = (Vec::new(), String::new());
    walk(value, "", &mut strict, &mut all);
    let mut problems: Vec<String> = strict
        .iter()
        .filter(|text| parse_one(text).is_none())
        .map(|text| {
            format!("{text:?} is not a ref: use [sha] or [path@sha] or [path:START-END@sha]")
        })
        .collect();
    let mut seen = std::collections::HashSet::new();
    for located in extract(&all) {
        if !seen.insert(located.reference.clone()) {
            continue;
        }
        match check(repo, &located.reference) {
            Ok(None) => {}
            Ok(Some(problem)) => problems.push(problem),
            Err(e) => problems.push(format!("{}: {e}", located.reference)),
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_both_forms() {
        let text = "Intro [a1b2c3d].\nCode [src/x.py:40-88@a1b2c3d] and [README.md@deadbeef].";
        let refs = extract(text);
        assert_eq!(refs.len(), 3);
        assert_eq!(refs[0].reference.to_string(), "[a1b2c3d]");
        assert_eq!(refs[0].line, 1);
        assert_eq!(refs[1].reference.lines, Some((40, 88)));
        assert_eq!(refs[1].line, 2);
        assert_eq!(refs[2].reference.path.as_deref(), Some("README.md"));
    }

    #[test]
    fn ignores_non_refs() {
        assert!(extract("[link](http://x) [[cue: v1]] [not hex] [abc]").is_empty());
    }

    #[test]
    fn parse_one_requires_exactly_one() {
        assert_eq!(parse_one("a1b2c3d").unwrap().sha, "a1b2c3d");
        assert!(parse_one("[src/a.rs:1-2@a1b2c3d]").unwrap().lines.is_some());
        assert!(parse_one("see [a1b2c3d]").is_none());
        assert!(parse_one("nope").is_none());
    }

    #[test]
    fn strips_markup_for_speech() {
        let text =
            "It began small [a1b2c3d]. [[cue: v2]] Then it grew [src/a.rs:1-9@a1b2c3d], fast.";
        assert_eq!(strip_markup(text), "It began small. Then it grew, fast.");
        assert_eq!(cues(text)[0].0, "v2");
    }
}
