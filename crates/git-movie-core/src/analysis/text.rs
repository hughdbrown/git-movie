//! Commit-message vocabulary: tokens, TF-IDF, conventional-commit types and
//! issue references.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;

const STOPWORDS: &[&str] = &[
    "a", "an", "and", "are", "as", "at", "be", "been", "but", "by", "can", "do", "does", "for",
    "from", "has", "have", "if", "in", "into", "is", "it", "its", "more", "no", "not", "now", "of",
    "on", "or", "so", "some", "than", "that", "the", "their", "them", "then", "there", "these",
    "this", "to", "up", "use", "used", "using", "was", "we", "were", "when", "which", "while",
    "will", "with", "would", "merge", "branch", "pull", "request", "commit", "co", "authored",
    "signed", "off", "com", "http", "https", "www",
];

static STOP: LazyLock<HashSet<&'static str>> =
    LazyLock::new(|| STOPWORDS.iter().copied().collect());

static CONVENTIONAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(feat|fix|docs|style|refactor|perf|test|tests|build|ci|chore|revert)(\([^)]*\))?!?:\s",
    )
    .expect("static regex")
});

static ISSUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|[\s(\[])(#\d+|GH-\d+|[A-Z][A-Z0-9]{1,9}-\d+)\b").expect("static regex")
});

/// Words that carry no information about what a commit did.
const LOW_INFO: &[&str] = &[
    "wip",
    "update",
    "updates",
    "updated",
    "fix",
    "fixes",
    "fixed",
    "changes",
    "change",
    "stuff",
    "misc",
    "tmp",
    "temp",
    "test",
    "minor",
    "cleanup",
    "work",
    "progress",
    "more",
    "tweak",
    "tweaks",
    "typo",
    "oops",
    "save",
    "checkpoint",
    "asdf",
];

/// Lowercase word tokens: Unicode letters and digits, at least two
/// characters, not purely numeric, not hex-looking, not a stopword.
pub fn tokenize(text: &str) -> Vec<String> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|word| word.chars().count() >= 2)
        .map(str::to_lowercase)
        .filter(|word| {
            !STOP.contains(word.as_str())
                && !word.chars().all(|c| c.is_ascii_digit())
                && !(word.len() >= 7 && word.chars().all(|c| c.is_ascii_hexdigit()))
        })
        .collect()
}

/// The conventional-commit type of a subject line, if it has one.
pub fn conventional_type(subject: &str) -> Option<&str> {
    let caps = CONVENTIONAL.captures(subject)?;
    Some(match caps.get(1)?.as_str() {
        "tests" => "test",
        other => other,
    })
}

/// Issue and PR references (`#12`, `GH-12`, `PROJ-12`) in a message.
pub fn issue_refs(message: &str) -> Vec<String> {
    ISSUE
        .captures_iter(message)
        .map(|caps| caps[1].to_string())
        .collect()
}

/// Whether a subject says too little to explain its commit, so the diff
/// must speak instead: fewer than two informative tokens.
pub fn is_low_info(subject: &str) -> bool {
    let subject = CONVENTIONAL.replace(subject, "");
    tokenize(&subject)
        .iter()
        .filter(|token| !LOW_INFO.contains(&token.as_str()))
        .count()
        < 2
}

/// The `top` terms of each document by TF-IDF, where IDF is
/// `ln((1 + N) / (1 + df)) + 1`. With one document this is plain frequency.
pub fn tfidf_top(docs: &[Vec<String>], top: usize) -> Vec<Vec<String>> {
    let mut document_frequency: HashMap<&str, usize> = HashMap::new();
    for doc in docs {
        for term in doc.iter().map(String::as_str).collect::<HashSet<_>>() {
            *document_frequency.entry(term).or_default() += 1;
        }
    }
    let n = docs.len() as f64;
    docs.iter()
        .map(|doc| {
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for term in doc {
                *counts.entry(term).or_default() += 1;
            }
            let mut scored: Vec<(&str, f64)> = counts
                .into_iter()
                .map(|(term, count)| {
                    let idf = ((1.0 + n) / (1.0 + document_frequency[term] as f64)).ln() + 1.0;
                    (term, count as f64 * idf)
                })
                .collect();
            // Ties break alphabetically (the BTreeMap order), so output is stable.
            scored.sort_by(|a, b| b.1.total_cmp(&a.1));
            scored
                .into_iter()
                .take(top)
                .map(|(term, _)| term.to_string())
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_unicode_and_drops_noise() {
        assert_eq!(
            tokenize("Fix the parser: añadir análisis 12 a1b2c3d4 x"),
            vec!["fix", "parser", "añadir", "análisis"]
        );
        assert_eq!(tokenize("修复 解析器 bug"), vec!["修复", "解析器", "bug"]);
    }

    #[test]
    fn conventional_types() {
        assert_eq!(conventional_type("feat(parser): add x"), Some("feat"));
        assert_eq!(conventional_type("fix!: break it"), Some("fix"));
        assert_eq!(conventional_type("tests: more"), Some("test"));
        assert_eq!(conventional_type("Add feature: thing"), None);
    }

    #[test]
    fn issue_references() {
        assert_eq!(
            issue_refs("Fix crash (#12), see GH-7 and PROJ-431. Not a#1 or v1-2."),
            vec!["#12", "GH-7", "PROJ-431"]
        );
    }

    #[test]
    fn low_information_subjects() {
        assert!(is_low_info("wip"));
        assert!(is_low_info("fix"));
        assert!(is_low_info("update stuff"));
        assert!(is_low_info("chore: cleanup"));
        assert!(!is_low_info("Add binary search to the index lookup"));
        assert!(!is_low_info("fix: parser crash on empty input"));
    }

    #[test]
    fn tfidf_prefers_distinctive_terms() {
        let doc = |s: &str| tokenize(s);
        let docs = vec![
            doc("parser parser tokens fix fix"),
            doc("server routes server fix fix"),
        ];
        let top = tfidf_top(&docs, 1);
        assert_eq!(top, vec![vec!["parser"], vec!["server"]]);
    }
}
