//! `storyarc.md`: front matter, fixed `##` sections, `### ID: Title`
//! items with `- key: value` lines. Rendered by the stage, edited by a
//! person, parsed by the storyboard stage.

use std::fmt::Write;
use std::sync::LazyLock;

use anyhow::{Result, bail};
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::analysis::Bucket;
use crate::frontmatter;
use crate::git::RangeSpec;
use crate::refs::{self, Ref};

/// The sections every storyarc must have, in order.
pub const SECTIONS: [&str; 9] = [
    "Purpose",
    "Phases",
    "Features",
    "Turning Points",
    "Bursts and Trends",
    "Algorithms",
    "Narrative Arc",
    "Confidence and Caveats",
    "Metrics",
];

/// Sections whose items must carry an id.
const ID_SECTIONS: [&str; 6] = [
    "Phases",
    "Features",
    "Turning Points",
    "Bursts and Trends",
    "Algorithms",
    "Narrative Arc",
];

pub const EDIT_NOTE: &str = "<!--
git-movie storyarc. This file is the input of `git-movie storyboard`.

Safe to edit:
  - any text: the purpose, names, themes, summaries, reasons
  - add, remove or reorder `### ID: Title` items within a section
  - the `(date)` or `(start → end)` in an item heading
  - `- key: value` lines; a key may repeat (several `- changed:` lines)
Keep:
  - the front matter, and the `## Section` headings and their order
  - ids unique within the file (P1, F1, T1, B1, R1, A1, ACT1)
  - refs in the forms [sha] and [path:10-40@sha]; they are checked
    against the repository, and a ref that no longer exists is reported
`## Metrics` is generated from git. Editing it changes nothing.
-->";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Front {
    pub repo: String,
    #[serde(default)]
    pub range: RangeSpec,
    pub first_sha: String,
    pub to_sha: String,
    pub bucket: Bucket,
    #[serde(default)]
    pub exclude: Vec<String>,
    #[serde(default)]
    pub redact: bool,
    #[serde(default)]
    pub sampled: bool,
    pub generated_at: String,
    pub tool_version: String,
    pub input_hash: String,
    pub model: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// Empty for headings without an `ID:` prefix.
    pub id: String,
    pub title: String,
    /// The trailing `(…)` of the heading: a date or a date range.
    pub paren: Option<String>,
    pub line: usize,
    /// `- key: value` lines in order; a bare `- text` line has an empty key.
    pub fields: Vec<(String, String)>,
}

impl Item {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn all(&self, key: &str) -> Vec<&str> {
        self.fields
            .iter()
            .filter(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub line: usize,
    /// The section's text, without its heading.
    pub body: String,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StoryArc {
    pub front: Front,
    pub sections: Vec<Section>,
}

static ITEM_HEADING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([A-Z]+[0-9]+):\s*(.*?)(?:\s*\(([^()]*)\))?\s*$").expect("static regex")
});
static FIELD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^- ([a-z_]+):\s*(.*)$").expect("static regex"));

impl StoryArc {
    /// Parse and validate. Every problem is reported, each with its line.
    pub fn parse(text: &str, what: &str) -> Result<StoryArc> {
        let split = frontmatter::split(text, what)?;
        let front: Front = serde_yaml_ng::from_str(split.yaml).map_err(|e| {
            let line = e.location().map_or(1, |l| l.line() + 1);
            anyhow::anyhow!("{what}:{line}: front matter: {e}")
        })?;

        let mut problems: Vec<String> = Vec::new();
        let mut sections: Vec<Section> = Vec::new();
        let mut in_comment = false;
        for (offset, line) in split.body.lines().enumerate() {
            let number = split.body_line + offset;
            if in_comment || line.trim_start().starts_with("<!--") {
                in_comment = !line.contains("-->");
                continue;
            }
            if let Some(name) = line.strip_prefix("## ") {
                sections.push(Section {
                    name: name.trim().to_string(),
                    line: number,
                    body: String::new(),
                    items: Vec::new(),
                });
                continue;
            }
            let Some(section) = sections.last_mut() else {
                continue;
            };
            section.body.push_str(line);
            section.body.push('\n');
            if let Some(heading) = line.strip_prefix("### ") {
                let item = match ITEM_HEADING.captures(heading) {
                    Some(caps) => Item {
                        id: caps[1].to_string(),
                        title: caps[2].to_string(),
                        paren: caps.get(3).map(|m| m.as_str().trim().to_string()),
                        line: number,
                        fields: Vec::new(),
                    },
                    None => {
                        if ID_SECTIONS.contains(&section.name.as_str()) {
                            problems.push(format!(
                                "{what}:{number}: item heading needs an id, like `### P1: Name`; found `{line}`"
                            ));
                        }
                        Item {
                            id: String::new(),
                            title: heading.trim().to_string(),
                            paren: None,
                            line: number,
                            fields: Vec::new(),
                        }
                    }
                };
                section.items.push(item);
            } else if let Some(item) = section.items.last_mut() {
                if let Some(caps) = FIELD.captures(line) {
                    item.fields
                        .push((caps[1].to_string(), caps[2].trim().to_string()));
                } else if let Some(bare) = line.strip_prefix("- ") {
                    item.fields.push((String::new(), bare.trim().to_string()));
                } else if line.starts_with("  ") && !line.trim().is_empty() {
                    // An indented line continues the value above it.
                    if let Some((_, value)) = item.fields.last_mut() {
                        value.push(' ');
                        value.push_str(line.trim());
                    }
                }
            }
        }

        let mut expected = SECTIONS.iter();
        for section in &sections {
            if !SECTIONS.contains(&section.name.as_str()) {
                problems.push(format!(
                    "{what}:{}: unknown section `## {}`; the sections are: {}",
                    section.line,
                    section.name,
                    SECTIONS.join(", ")
                ));
            } else if !expected.any(|name| *name == section.name) {
                problems.push(format!(
                    "{what}:{}: section `## {}` is out of order or repeated; the order is: {}",
                    section.line,
                    section.name,
                    SECTIONS.join(", ")
                ));
            }
        }
        for name in SECTIONS {
            if !sections.iter().any(|s| s.name == name) {
                problems.push(format!("{what}: missing section `## {name}`"));
            }
        }
        let mut seen: Vec<(&str, usize)> = Vec::new();
        for item in sections
            .iter()
            .flat_map(|s| &s.items)
            .filter(|i| !i.id.is_empty())
        {
            match seen.iter().find(|(id, _)| *id == item.id) {
                Some((_, first)) => problems.push(format!(
                    "{what}:{}: id {} is already used on line {first}",
                    item.line, item.id
                )),
                None => seen.push((&item.id, item.line)),
            }
        }
        if !problems.is_empty() {
            bail!("{}", problems.join("\n"));
        }
        Ok(StoryArc { front, sections })
    }

    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.name == name)
    }

    pub fn items(&self, section: &str) -> &[Item] {
        self.section(section).map_or(&[], |s| s.items.as_slice())
    }

    /// The interpretive sections as markdown, without `## Metrics`: what
    /// the storyboard and script prompts are given.
    pub fn narrative(&self) -> String {
        let mut out = String::new();
        for section in self.sections.iter().filter(|s| s.name != "Metrics") {
            let _ = write!(out, "## {}\n{}\n", section.name, section.body.trim_end());
            out.push('\n');
        }
        out
    }

    /// The `## Metrics` section's text.
    pub fn metrics(&self) -> &str {
        self.section("Metrics").map_or("", |s| s.body.as_str())
    }

    /// Each algorithm item with its parsed `location` ref.
    pub fn algorithms(&self) -> Vec<(&Item, Ref)> {
        self.items("Algorithms")
            .iter()
            .filter_map(|item| Some((item, refs::parse_one(item.get("location")?)?)))
            .collect()
    }
}

/// Serialize front matter between `---` fences.
pub fn front_matter<T: Serialize>(front: &T) -> Result<String> {
    Ok(format!("---\n{}---\n", serde_yaml_ng::to_string(front)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn sample() -> String {
        let mut text = String::from(
            "---\nrepo: /tmp/r\nfirst_sha: aaaaaaa\nto_sha: bbbbbbb\nbucket: week\ngenerated_at: 2024-01-01T00:00:00Z\ntool_version: 0.1.0\ninput_hash: abc\nmodel: fake/model\n---\n",
        );
        text.push_str(EDIT_NOTE);
        text.push_str("\n\n## Purpose\n\nA word index [aaaaaaa].\n\n## Phases\n\n### P1: Index (2024-01-01 → 2024-04-01)\n- theme: build the index\n- modules: src/index, src/cli\n- evidence: [aaaaaaa]\n\n## Features\n\n### F1: Search\n- introduced: 2024-01-01 [aaaaaaa]\n- changed: 2024-04-22 [bbbbbbb] binary search\n- changed: later\n  on two lines\n\n## Turning Points\n\n### T1: To the server (2024-05-06)\n- before: a library\n- after: a server\n\n## Bursts and Trends\n\n## Algorithms\n\n### A1: Binary search\n- location: [src/index/search.rs:4-15@bbbbbbb]\n- reason: core lookup\n\n## Narrative Arc\n\n### ACT1: Beginnings\n- phases: P1\n\n## Confidence and Caveats\n\n### Facts\n- 65 commits\n\n## Metrics\n\n| a | b |\n");
        text
    }

    #[test]
    fn parses_sections_items_and_fields() {
        let arc = StoryArc::parse(&sample(), "storyarc.md").unwrap();
        assert_eq!(arc.front.bucket, Bucket::Week);
        assert_eq!(arc.sections.len(), 9);
        let phase = &arc.items("Phases")[0];
        assert_eq!((phase.id.as_str(), phase.title.as_str()), ("P1", "Index"));
        assert_eq!(phase.paren.as_deref(), Some("2024-01-01 → 2024-04-01"));
        assert_eq!(phase.get("modules"), Some("src/index, src/cli"));
        let feature = &arc.items("Features")[0];
        assert_eq!(
            feature.all("changed"),
            vec!["2024-04-22 [bbbbbbb] binary search", "later on two lines"]
        );
        let facts = &arc.items("Confidence and Caveats")[0];
        assert_eq!(
            facts.fields,
            vec![(String::new(), "65 commits".to_string())]
        );
        let algorithms = arc.algorithms();
        assert_eq!(algorithms[0].1.lines, Some((4, 15)));
        assert!(arc.narrative().contains("## Purpose") && !arc.narrative().contains("## Metrics"));
        assert!(!arc.narrative().contains("Safe to edit"));
    }

    #[test]
    fn reports_every_problem_with_its_line() {
        let broken = sample()
            .replace("## Features\n", "## Feetures\n")
            .replace("### T1: To the server", "### To the server")
            .replace("### A1: Binary search", "### P1: Binary search");
        let err = StoryArc::parse(&broken, "storyarc.md")
            .unwrap_err()
            .to_string();
        assert!(err.contains("unknown section `## Feetures`"), "{err}");
        assert!(err.contains("missing section `## Features`"), "{err}");
        assert!(err.contains("item heading needs an id"), "{err}");
        assert!(err.contains("id P1 is already used on line"), "{err}");
        let line = sample().lines().position(|l| l == "## Features").unwrap() + 1;
        assert!(
            err.contains(&format!("storyarc.md:{line}: unknown section")),
            "{err}"
        );
    }

    #[test]
    fn front_matter_errors_name_the_line() {
        let broken = sample().replace("bucket: week", "bucket: fortnight");
        let err = StoryArc::parse(&broken, "storyarc.md")
            .unwrap_err()
            .to_string();
        assert!(err.starts_with("storyarc.md:5: front matter"), "{err}");
    }
}
