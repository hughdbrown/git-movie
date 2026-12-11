//! Source text for the code visuals: syntax highlighting, unified-diff
//! parsing, and finding a named definition in a file.

use std::sync::LazyLock;

use syntect::easy::HighlightLines;
use syntect::highlighting::ThemeSet;
use syntect::parsing::SyntaxSet;

use crate::canvas::Rgba;

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);
static THEMES: LazyLock<ThemeSet> = LazyLock::new(ThemeSet::load_defaults);

/// A run of text in one colour.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub color: Rgba,
    pub text: String,
}

/// One line of code as coloured runs.
pub type Line = Vec<Span>;

/// The names of the bundled syntax themes.
pub fn theme_names() -> Vec<String> {
    THEMES.themes.keys().cloned().collect()
}

fn clean(line: &str) -> String {
    line.trim_end_matches(['\n', '\r']).replace('\t', "    ")
}

/// Highlight `text` as the language `path`'s extension suggests. Unknown
/// languages and themes fall back to plain text in `plain`.
pub fn highlight(text: &str, path: &str, theme: &str, plain: Rgba) -> Vec<Line> {
    let extension = path.rsplit('.').next().unwrap_or("");
    // Close relatives for languages the bundled set lacks.
    let extension = match extension {
        "ts" | "tsx" | "jsx" | "mjs" | "cjs" => "js",
        "kt" | "kts" => "java",
        "zig" | "dart" | "swift" => "rs",
        other => other,
    };
    let (Some(syntax), Some(theme)) = (
        SYNTAXES.find_syntax_by_extension(extension),
        THEMES.themes.get(theme),
    ) else {
        return text
            .lines()
            .map(|line| {
                vec![Span {
                    color: plain,
                    text: clean(line),
                }]
            })
            .collect();
    };
    let mut highlighter = HighlightLines::new(syntax, theme);
    let mut out = Vec::new();
    for line in syntect::util::LinesWithEndings::from(text) {
        let spans = match highlighter.highlight_line(line, &SYNTAXES) {
            Ok(ranges) => ranges
                .into_iter()
                .map(|(style, piece)| Span {
                    color: Rgba::rgb(style.foreground.r, style.foreground.g, style.foreground.b),
                    text: clean(piece),
                })
                .filter(|span| !span.text.is_empty())
                .collect(),
            Err(_) => vec![Span {
                color: plain,
                text: clean(line),
            }],
        };
        out.push(spans);
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffKind {
    Context,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffKind,
    /// Line number in the old file, for context and removed lines.
    pub old: Option<usize>,
    /// Line number in the new file, for context and added lines.
    pub new: Option<usize>,
    pub text: String,
}

/// The hunks of a unified diff of one file.
pub fn parse_diff(diff: &str) -> Vec<Vec<DiffLine>> {
    let mut hunks: Vec<Vec<DiffLine>> = Vec::new();
    let (mut old, mut new) = (0usize, 0usize);
    for line in diff.lines() {
        if let Some(header) = line.strip_prefix("@@ -") {
            // "12,7 +12,9 @@ context"
            let mut parts = header.split(' ');
            let start = |part: Option<&str>| -> usize {
                part.and_then(|p| p.trim_start_matches('+').split(',').next()?.parse().ok())
                    .unwrap_or(1)
            };
            old = start(parts.next());
            new = start(parts.next());
            hunks.push(Vec::new());
            continue;
        }
        let Some(hunk) = hunks.last_mut() else {
            continue;
        };
        let (kind, text) = match line.as_bytes().first() {
            Some(b'+') => (DiffKind::Added, &line[1..]),
            Some(b'-') => (DiffKind::Removed, &line[1..]),
            Some(b' ') => (DiffKind::Context, &line[1..]),
            None => (DiffKind::Context, ""),
            // "\ No newline at end of file" and anything unexpected.
            _ => continue,
        };
        hunk.push(DiffLine {
            kind,
            old: (kind != DiffKind::Added).then_some(old),
            new: (kind != DiffKind::Removed).then_some(new),
            text: clean(text),
        });
        if kind != DiffKind::Added {
            old += 1;
        }
        if kind != DiffKind::Removed {
            new += 1;
        }
    }
    hunks
}

const DEFINITION_WORDS: &[&str] = &[
    "fn",
    "def",
    "func",
    "function",
    "class",
    "struct",
    "enum",
    "trait",
    "impl",
    "interface",
    "type",
    "const",
    "static",
    "module",
    "macro_rules!",
    "sub",
    "proc",
];

fn has_word(line: &str, word: &str) -> bool {
    line.match_indices(word).any(|(at, _)| {
        let before = line[..at].chars().next_back();
        let after = line[at + word.len()..].chars().next();
        let is_ident = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        !is_ident(before) && !is_ident(after)
    })
}

/// The 1-based inclusive line range of the definition of `symbol` in
/// `text`: from the line that defines it to the end of its body, found by
/// matching braces, or by indentation when the body has none.
pub fn locate_symbol(text: &str, symbol: &str) -> Option<(usize, usize)> {
    let lines: Vec<&str> = text.lines().collect();
    let is_definition = |line: &str| {
        has_word(line, symbol)
            && DEFINITION_WORDS
                .iter()
                .any(|word| line.split_whitespace().any(|w| w == *word))
    };
    let start = lines
        .iter()
        .position(|line| is_definition(line))
        .or_else(|| lines.iter().position(|line| has_word(line, symbol)))?;
    let indent = |line: &str| line.len() - line.trim_start().len();

    // A body in braces: it opens on the definition line or soon after.
    let opens_within = lines[start..]
        .iter()
        .take(4)
        .position(|line| line.contains('{'));
    if let Some(offset) = opens_within {
        let mut depth = 0i32;
        for (i, line) in lines.iter().enumerate().skip(start) {
            for ch in line.chars() {
                match ch {
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    _ => {}
                }
            }
            if i >= start + offset && depth <= 0 {
                return Some((start + 1, i + 1));
            }
        }
        return Some((start + 1, lines.len()));
    }
    // A body by indentation: everything deeper than the definition line.
    let base = indent(lines[start]);
    let mut end = start;
    for (i, line) in lines.iter().enumerate().skip(start + 1) {
        if line.trim().is_empty() {
            continue;
        }
        if indent(line) <= base {
            break;
        }
        end = i;
    }
    Some((start + 1, end + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Rgba = Rgba::rgb(255, 255, 255);

    #[test]
    fn highlights_rust_and_keeps_every_line() {
        let text = "fn main() {\n\tlet x = 1; // one\n}\n";
        let lines = highlight(text, "src/main.rs", "base16-ocean.dark", WHITE);
        assert_eq!(lines.len(), 3);
        let joined: Vec<String> = lines
            .iter()
            .map(|l| l.iter().map(|s| s.text.as_str()).collect())
            .collect();
        assert_eq!(joined, vec!["fn main() {", "    let x = 1; // one", "}"]);
        // Keywords and comments get different colours.
        let colors: std::collections::HashSet<[u8; 3]> = lines
            .iter()
            .flatten()
            .map(|s| {
                [
                    (s.color.r * 255.0) as u8,
                    (s.color.g * 255.0) as u8,
                    (s.color.b * 255.0) as u8,
                ]
            })
            .collect();
        assert!(colors.len() >= 3, "{colors:?}");
    }

    #[test]
    fn bundled_themes_include_the_defaults() {
        let names = theme_names();
        // The dark default and the one `theme: light` switches to.
        assert!(
            names.contains(&"base16-ocean.dark".to_string()),
            "{names:?}"
        );
        assert!(names.contains(&"InspiredGitHub".to_string()), "{names:?}");
        assert_eq!(names.len(), 7, "the README lists these: {names:?}");
    }

    #[test]
    fn unknown_language_or_theme_is_plain() {
        let lines = highlight("a\nb\n", "notes.unknownext", "base16-ocean.dark", WHITE);
        assert_eq!(
            lines,
            vec![
                vec![Span {
                    color: WHITE,
                    text: "a".into()
                }],
                vec![Span {
                    color: WHITE,
                    text: "b".into()
                }]
            ]
        );
        assert_eq!(
            highlight("x\n", "a.rs", "no-such-theme", WHITE)[0][0].color,
            WHITE
        );
    }

    #[test]
    fn parses_a_unified_diff() {
        let diff = "diff --git a/f b/f\nindex 1..2 100644\n--- a/f\n+++ b/f\n@@ -3,4 +3,5 @@ fn x() {\n keep\n-old one\n-old two\n+new one\n+new two\n+new three\n keep too\n\\ No newline at end of file\n@@ -20 +21,2 @@\n-z\n+y\n+w\n";
        let hunks = parse_diff(diff);
        assert_eq!(hunks.len(), 2);
        let first = &hunks[0];
        assert_eq!(first.len(), 7);
        assert_eq!(
            (first[0].kind, first[0].old, first[0].new),
            (DiffKind::Context, Some(3), Some(3))
        );
        assert_eq!(
            (first[1].kind, first[1].old, first[1].new),
            (DiffKind::Removed, Some(4), None)
        );
        assert_eq!(
            (first[3].kind, first[3].old, first[3].new),
            (DiffKind::Added, None, Some(4))
        );
        assert_eq!(
            (first[6].kind, first[6].old, first[6].new),
            (DiffKind::Context, Some(6), Some(7))
        );
        assert_eq!((hunks[1][0].old, hunks[1][2].new), (Some(20), Some(22)));
        assert!(parse_diff("").is_empty());
    }

    #[test]
    fn locates_braced_and_indented_definitions() {
        let rust = "use x;\n\n/// Doc.\npub fn find(a: &[u8]) -> Option<usize>\n{\n    for b in a {\n        if *b == 0 { return None; }\n    }\n    None\n}\n\nfn other() {}\n";
        assert_eq!(locate_symbol(rust, "find"), Some((4, 10)));
        assert_eq!(locate_symbol(rust, "other"), Some((12, 12)));
        let python = "import os\n\ndef find(index, word):\n    for i, e in enumerate(index):\n\n        if e == word:\n            return i\n    return None\n\ndef other():\n    pass\n";
        assert_eq!(locate_symbol(python, "find"), Some((3, 8)));
        // Not a substring match: `finder` is not `find`.
        assert_eq!(locate_symbol("fn finder() {}\n", "find"), None);
        assert_eq!(locate_symbol(rust, "missing"), None);
    }
}
