//! `script.md`: one narration segment per scene, in storyboard order.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::LazyLock;

use anyhow::{Result, bail};
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::refs;
use crate::{frontmatter, hash_str};

pub const EDIT_NOTE: &str = "<!--
git-movie script. Input of `git-movie film`, with storyboard.yaml.

Safe to edit:
  - `tts` and `voice` in the front matter above: who speaks the film.
    `tts` is say or kokoro; `voice` is one of that provider's voices.
    Empty means the setting in config.json. Change them and run
    `git-movie film` again to re-record with another voice.
  - the narration text of any segment
  - `[[cue: v2]]` markers: the visual with that id appears when the voice
    reaches the marker. The id must be a visual of the segment's scene.
  - refs like [sha] or [path:10-40@sha]: kept as evidence, never spoken
  - the Lexicon: `- term: how to say it`
Keep:
  - one `## scene-id: Title` heading per storyboard scene
The comment line under each heading is regenerated; only its voice is
read. Regenerate one segment with
`git-movie script storyboard.yaml --scene ID`; the others are left alone.
-->";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Front {
    pub storyboard_hash: String,
    pub tone: String,
    pub wpm: u32,
    pub generated_at: String,
    pub tool_version: String,
    pub model: String,
    /// The text-to-speech provider `film` uses; empty means config.json's.
    #[serde(default)]
    pub tts: String,
    /// The voice of every segment that names none; empty means the
    /// provider's default.
    #[serde(default)]
    pub voice: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    /// Equal to the scene id.
    pub id: String,
    pub title: String,
    /// The speaker; empty means the default voice.
    pub voice: String,
    /// Narration with cue markers and refs, as written.
    pub text: String,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Script {
    pub front: Front,
    /// Term → how to say it.
    pub lexicon: Vec<(String, String)>,
    pub segments: Vec<Segment>,
}

static SEGMENT_HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^## ([A-Za-z0-9_-]+):\s*(.*)$").expect("static regex"));
static VOICE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"voice:\s*([^|>]*?)\s*(?:\||-->)").expect("static regex"));

/// Words that will be spoken: the text without refs and cue markers.
pub fn word_count(text: &str) -> usize {
    refs::strip_markup(text).split_whitespace().count()
}

/// Spoken seconds at `wpm` words per minute.
pub fn estimate_s(text: &str, wpm: u32) -> f64 {
    word_count(text) as f64 * 60.0 / f64::from(wpm.max(1))
}

impl Segment {
    /// What edit-safety compares: the voice and the narration.
    pub fn hash(&self) -> String {
        hash_str(&format!("{}\n{}", self.voice, self.text.trim()))
    }
}

impl Script {
    pub fn parse(text: &str, what: &str) -> Result<Script> {
        let split = frontmatter::split(text, what)?;
        let front: Front = serde_yaml_ng::from_str(split.yaml).map_err(|e| {
            let line = e.location().map_or(1, |l| l.line() + 1);
            anyhow::anyhow!("{what}:{line}: front matter: {e}")
        })?;
        let mut lexicon = Vec::new();
        let mut segments: Vec<Segment> = Vec::new();
        let mut problems = Vec::new();
        let mut in_lexicon = false;
        let mut in_comment = false;
        for (offset, line) in split.body.lines().enumerate() {
            let number = split.body_line + offset;
            if line.starts_with("## ") {
                in_lexicon = line.trim() == "## Lexicon";
                if in_lexicon {
                    continue;
                }
                match SEGMENT_HEADING.captures(line) {
                    Some(caps) => {
                        if let Some(first) = segments.iter().find(|s| s.id == caps[1]) {
                            problems.push(format!(
                                "{what}:{number}: segment {} is already defined on line {}",
                                &caps[1], first.line
                            ));
                        }
                        segments.push(Segment {
                            id: caps[1].to_string(),
                            title: caps[2].trim().to_string(),
                            voice: String::new(),
                            text: String::new(),
                            line: number,
                        });
                    }
                    None => problems.push(format!(
                        "{what}:{number}: expected `## scene-id: Title` or `## Lexicon`, found `{line}`"
                    )),
                }
                continue;
            }
            // Comments: the edit note and the per-segment voice line.
            if in_comment || line.trim_start().starts_with("<!--") {
                in_comment = !line.contains("-->");
                if let (Some(segment), Some(caps)) = (segments.last_mut(), VOICE.captures(line)) {
                    // "narrator" is how the default voice is written.
                    segment.voice = Some(caps[1].trim())
                        .filter(|v| *v != "narrator")
                        .unwrap_or("")
                        .to_string();
                }
                continue;
            }
            if in_lexicon {
                if let Some(entry) = line.strip_prefix("- ") {
                    match entry.split_once(':') {
                        Some((term, say)) if !term.trim().is_empty() && !say.trim().is_empty() => {
                            lexicon.push((term.trim().to_string(), say.trim().to_string()));
                        }
                        _ => problems.push(format!(
                            "{what}:{number}: lexicon entries look like `- term: how to say it`"
                        )),
                    }
                }
            } else if let Some(segment) = segments.last_mut() {
                segment.text.push_str(line);
                segment.text.push('\n');
            }
        }
        for segment in &mut segments {
            segment.text = segment.text.trim().to_string();
            if segment.text.is_empty() {
                problems.push(format!(
                    "{what}:{}: segment {} has no narration",
                    segment.line, segment.id
                ));
            }
        }
        if !problems.is_empty() {
            bail!("{}", problems.join("\n"));
        }
        Ok(Script {
            front,
            lexicon,
            segments,
        })
    }

    pub fn segment(&self, id: &str) -> Option<&Segment> {
        self.segments.iter().find(|s| s.id == id)
    }

    /// Render the file. `targets` gives each scene's planned seconds, for
    /// the informational comment under each heading.
    pub fn render(&self, targets: &BTreeMap<String, f64>) -> Result<String> {
        let mut out = crate::storyarc::format::front_matter(&self.front)?;
        out.push_str(EDIT_NOTE);
        out.push_str("\n\n## Lexicon\n");
        for (term, say) in &self.lexicon {
            let _ = writeln!(out, "- {term}: {say}");
        }
        for segment in &self.segments {
            let estimate = estimate_s(&segment.text, self.front.wpm);
            let voice = if segment.voice.is_empty() {
                "narrator"
            } else {
                &segment.voice
            };
            let target = targets
                .get(&segment.id)
                .map(|t| format!(" | target: {t:.0}s"))
                .unwrap_or_default();
            let _ = write!(
                out,
                "\n## {}: {}\n<!-- voice: {voice}{target} | estimate: {estimate:.0}s ({} words) -->\n{}\n",
                segment.id,
                segment.title,
                word_count(&segment.text),
                segment.text.trim()
            );
        }
        Ok(out)
    }

    /// Per-segment hashes for the edit-safety record.
    pub fn segment_hashes(&self) -> BTreeMap<String, String> {
        self.segments
            .iter()
            .map(|s| (s.id.clone(), s.hash()))
            .collect()
    }
}

/// How far a segment's spoken length is from its scene's plan, when that
/// is more than 30%: a message saying what to trim or add.
pub fn duration_advice(id: &str, text: &str, target_s: f64, wpm: u32) -> Option<String> {
    let estimate = estimate_s(text, wpm);
    if target_s <= 0.0 || ((estimate - target_s) / target_s).abs() <= 0.30 {
        return None;
    }
    let words = ((estimate - target_s).abs() * f64::from(wpm) / 60.0).round();
    Some(if estimate > target_s {
        format!(
            "segment {id}: narration is about {estimate:.0}s but the scene is planned for {target_s:.0}s; trim about {words:.0} words, or raise the scene's target_duration_s"
        )
    } else {
        format!(
            "segment {id}: narration is about {estimate:.0}s but the scene is planned for {target_s:.0}s; add about {words:.0} words, or lower the scene's target_duration_s"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script() -> Script {
        Script {
            front: Front {
                storyboard_hash: "h".into(),
                tone: "documentary".into(),
                wpm: 150,
                generated_at: "2024-01-01T00:00:00Z".into(),
                tool_version: "0.1.0".into(),
                model: "fake/model".into(),
                tts: "kokoro".into(),
                voice: "bm_george".into(),
            },
            lexicon: vec![("kubectl".into(), "cube control".into())],
            segments: vec![
                Segment {
                    id: "s01".into(),
                    title: "Opening".into(),
                    voice: String::new(),
                    text: "It began as a small library [a1b2c3d].\n\n[[cue: v2]] Then it grew."
                        .into(),
                    line: 0,
                },
                Segment {
                    id: "s02".into(),
                    title: "The pivot: a server".into(),
                    voice: "Daniel".into(),
                    text: "A server arrived.".into(),
                    line: 0,
                },
            ],
        }
    }

    #[test]
    fn round_trips() {
        let targets: BTreeMap<String, f64> = [("s01".to_string(), 20.0)].into();
        let text = script().render(&targets).unwrap();
        assert!(
            text.contains("<!-- voice: narrator | target: 20s | estimate: 4s (9 words) -->"),
            "{text}"
        );
        let parsed = Script::parse(&text, "script.md").unwrap();
        assert_eq!(parsed.front, script().front);
        // A script written before the voice was recorded still reads; it
        // falls back to config.json.
        let older = text
            .replace("tts: kokoro\n", "")
            .replace("voice: bm_george\n", "");
        assert_ne!(older, text);
        let older = Script::parse(&older, "script.md").unwrap();
        assert_eq!(
            (older.front.tts.as_str(), older.front.voice.as_str()),
            ("", "")
        );
        assert_eq!(parsed.lexicon, script().lexicon);
        assert_eq!(parsed.segments.len(), 2);
        assert_eq!(parsed.segments[0].text, script().segments[0].text);
        assert_eq!(parsed.segments[0].voice, "");
        assert_eq!(parsed.segments[1].voice, "Daniel");
        assert_eq!(parsed.segments[1].title, "The pivot: a server");
        // Rendering what was parsed gives the same file: hashes are stable.
        assert_eq!(parsed.render(&targets).unwrap(), text);
    }

    #[test]
    fn counts_only_spoken_words() {
        assert_eq!(
            word_count("One two [a1b2c3d]. [[cue: v2]] Three [src/a.rs:1-2@a1b2c3d]."),
            3
        );
        assert!((estimate_s("one two three", 180) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn reports_problems_with_lines() {
        let targets = BTreeMap::new();
        let text = script()
            .render(&targets)
            .unwrap()
            .replace("## s02: The pivot", "## s01: The pivot");
        let err = Script::parse(&text, "script.md").unwrap_err().to_string();
        assert!(
            err.contains("segment s01 is already defined on line"),
            "{err}"
        );
        let line = text
            .lines()
            .position(|l| l.starts_with("## s01: The pivot"))
            .unwrap()
            + 1;
        assert!(err.contains(&format!("script.md:{line}:")), "{err}");

        let empty = script()
            .render(&targets)
            .unwrap()
            .replace("A server arrived.", "");
        let err = Script::parse(&empty, "script.md").unwrap_err().to_string();
        assert!(err.contains("segment s02 has no narration"), "{err}");
    }

    #[test]
    fn advice_when_far_from_target() {
        let long = "word ".repeat(100);
        let advice = duration_advice("s01", &long, 20.0, 150).unwrap();
        assert!(advice.contains("trim about 50 words"), "{advice}");
        let short = "word ".repeat(20);
        assert!(
            duration_advice("s01", &short, 20.0, 150)
                .unwrap()
                .contains("add about 30 words")
        );
        assert_eq!(duration_advice("s01", &"word ".repeat(50), 20.0, 150), None);
    }
}
