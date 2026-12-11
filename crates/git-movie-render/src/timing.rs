//! When things happen in a scene: where each visual starts and ends, and
//! how narration splits into spoken pieces and subtitle lines. Pure
//! functions, so the film's timing is tested without rendering.

use std::collections::BTreeMap;

use git_movie_core::refs;
use git_movie_core::storyboard::model::TransitionStyle;
use git_movie_core::storyboard::{Params, Scene};

/// One visual's time on screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    /// Index into the scene's visuals.
    pub visual: usize,
    pub start: f64,
    pub end: f64,
    /// How it enters.
    pub entry: TransitionStyle,
}

/// A stretch of narration between cue markers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// The cue this piece starts at, if any.
    pub cue: Option<String>,
    /// What is spoken and shown: no refs, no markers.
    pub text: String,
}

/// Split narration at its cue markers. Text before the first marker is a
/// piece without a cue; empty pieces still carry their cue.
pub fn pieces(narration: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut at = 0;
    let mut cue = None;
    for (id, range) in refs::cues(narration) {
        let text = refs::strip_markup(&narration[at..range.start]);
        if !text.is_empty() || cue.is_some() {
            out.push(Piece {
                cue: cue.take(),
                text,
            });
        }
        cue = Some(id);
        at = range.end;
    }
    let text = refs::strip_markup(&narration[at..]);
    if !text.is_empty() || cue.is_some() {
        out.push(Piece { cue, text });
    }
    out
}

/// Replace whole-word occurrences of each lexicon term with how to say it.
pub fn apply_lexicon(text: &str, lexicon: &[(String, String)]) -> String {
    let is_word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let mut out = text.to_string();
    for (term, say) in lexicon {
        if term.is_empty() {
            continue;
        }
        let mut result = String::with_capacity(out.len());
        let mut at = 0;
        while let Some(found) = out[at..].find(term.as_str()) {
            let (start, end) = (at + found, at + found + term.len());
            let whole =
                !is_word(out[..start].chars().next_back()) && !is_word(out[end..].chars().next());
            result.push_str(&out[at..start]);
            result.push_str(if whole { say } else { term });
            at = end;
        }
        result.push_str(&out[at..]);
        out = result;
    }
    out
}

/// Break text into subtitle lines of at most `max_chars`, at sentence
/// ends where possible, otherwise between words.
pub fn subtitle_lines(text: &str, max_chars: usize) -> Vec<String> {
    let mut sentences: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
        if word.ends_with(['.', '?', '!']) {
            sentences.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        sentences.push(current);
    }
    let mut lines: Vec<String> = Vec::new();
    for sentence in sentences {
        if sentence.chars().count() <= max_chars {
            // Short neighbours share a line.
            match lines.last_mut() {
                Some(last) if last.chars().count() + 1 + sentence.chars().count() <= max_chars => {
                    last.push(' ');
                    last.push_str(&sentence);
                }
                _ => lines.push(sentence),
            }
            continue;
        }
        let mut line = String::new();
        for word in sentence.split_whitespace() {
            if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > max_chars {
                lines.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        if !line.is_empty() {
            lines.push(line);
        }
    }
    lines
}

/// A subtitle with its times in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Subtitle {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// Subtitles for a piece spoken from `start` for `duration` seconds, each
/// line timed in proportion to its length.
pub fn subtitles_for(text: &str, start: f64, duration: f64, max_chars: usize) -> Vec<Subtitle> {
    let lines = subtitle_lines(text, max_chars);
    let total: usize = lines.iter().map(|l| l.chars().count()).sum();
    let mut at = start;
    lines
        .into_iter()
        .map(|line| {
            let share = duration * line.chars().count() as f64 / total.max(1) as f64;
            let subtitle = Subtitle {
                start: at,
                end: at + share,
                text: line,
            };
            at += share;
            subtitle
        })
        .collect()
}

fn srt_time(seconds: f64) -> String {
    let millis = (seconds.max(0.0) * 1000.0).round() as u64;
    format!(
        "{:02}:{:02}:{:02},{:03}",
        millis / 3_600_000,
        millis / 60_000 % 60,
        millis / 1000 % 60,
        millis % 1000
    )
}

/// Render subtitles as an `.srt` file.
pub fn srt(subtitles: &[Subtitle]) -> String {
    let mut out = String::new();
    for (i, subtitle) in subtitles.iter().enumerate() {
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            i + 1,
            srt_time(subtitle.start),
            srt_time(subtitle.end),
            subtitle.text
        ));
    }
    out
}

/// Place a scene's visuals in time.
///
/// A visual starts at its `sync_to` cue when the script has that cue,
/// else at its explicit `start`. Visuals with neither share the gap
/// between their anchored neighbours evenly; the first visual starts at
/// 0. Each ends when the next begins, and the last ends with the scene.
/// A `transition` takes no time: it sets how the next visual enters.
pub fn schedule(scene: &Scene, cue_times: &BTreeMap<String, f64>, duration: f64) -> Vec<Slot> {
    let mut entries: Vec<(usize, Option<f64>, TransitionStyle)> = Vec::new();
    let mut entry = TransitionStyle::Fade;
    for (index, visual) in scene.visuals.iter().enumerate() {
        if let Ok(Params::Transition(transition)) = visual.typed() {
            entry = transition.style;
            continue;
        }
        let cue = visual
            .sync_to
            .as_deref()
            .and_then(|s| s.strip_prefix("cue:"))
            .and_then(|id| cue_times.get(id).copied());
        let anchor = cue.or(visual.start).map(|t| t.clamp(0.0, duration));
        entries.push((index, anchor, entry));
        entry = TransitionStyle::Fade;
    }
    if let Some(first) = entries.first_mut()
        && first.1.is_none()
    {
        first.1 = Some(0.0);
    }
    // Fill each run of unanchored visuals evenly between its neighbours.
    let mut starts: Vec<f64> = Vec::with_capacity(entries.len());
    let mut i = 0;
    while i < entries.len() {
        match entries[i].1 {
            Some(time) => {
                starts.push(time);
                i += 1;
            }
            None => {
                let run_end = (i..entries.len())
                    .find(|&j| entries[j].1.is_some())
                    .unwrap_or(entries.len());
                let before = starts.last().copied().unwrap_or(0.0);
                let after = entries
                    .get(run_end)
                    .and_then(|e| e.1)
                    .unwrap_or(duration)
                    .max(before);
                let count = (run_end - i) as f64;
                let parts = count + 1.0;
                for k in 0..run_end - i {
                    starts.push(before + (after - before) * (k as f64 + 1.0) / parts);
                }
                i = run_end;
            }
        }
    }
    let mut slots: Vec<Slot> = entries
        .iter()
        .zip(&starts)
        .map(|((visual, _, entry), start)| Slot {
            visual: *visual,
            start: *start,
            end: duration,
            entry: *entry,
        })
        .collect();
    slots.sort_by(|a, b| a.start.total_cmp(&b.start));
    for i in 0..slots.len().saturating_sub(1) {
        slots[i].end = slots[i + 1].start;
    }
    slots
}

#[cfg(test)]
mod tests {
    use super::*;
    use git_movie_core::storyboard::Visual;
    use serde_json::json;

    fn visual(id: &str, kind: &str, params: serde_json::Value) -> Visual {
        Visual {
            id: id.into(),
            kind: kind.into(),
            params,
            sync_to: None,
            start: None,
            duration: None,
        }
    }

    fn scene(visuals: Vec<Visual>) -> Scene {
        Scene {
            id: "s01".into(),
            title: "t".into(),
            act: "ACT1".into(),
            phase: String::new(),
            importance: 3,
            target_duration_s: 12.0,
            narrative_purpose: "p".into(),
            narration_hint: "h".into(),
            evidence: vec![],
            visuals,
        }
    }

    fn card(id: &str) -> Visual {
        visual(id, "title_card", json!({"title": "x"}))
    }

    #[test]
    fn splits_narration_at_cues() {
        let found = pieces("It began small [a1b2c3d]. [[cue: v2]] Then it grew. [[cue: v3]]");
        assert_eq!(
            found,
            vec![
                Piece {
                    cue: None,
                    text: "It began small.".into()
                },
                Piece {
                    cue: Some("v2".into()),
                    text: "Then it grew.".into()
                },
                Piece {
                    cue: Some("v3".into()),
                    text: String::new()
                },
            ]
        );
        assert_eq!(
            pieces("No cues here."),
            vec![Piece {
                cue: None,
                text: "No cues here.".into()
            }]
        );
        assert_eq!(
            pieces("[[cue: v1]] Straight in.")[0].cue.as_deref(),
            Some("v1")
        );
    }

    #[test]
    fn lexicon_replaces_whole_words_only() {
        let lexicon = vec![
            ("kubectl".to_string(), "cube control".to_string()),
            ("C++".to_string(), "C plus plus".to_string()),
        ];
        assert_eq!(
            apply_lexicon("Run kubectl, not mykubectl or kubectl2. C++ too.", &lexicon),
            "Run cube control, not mykubectl or kubectl2. C plus plus too."
        );
    }

    #[test]
    fn subtitle_lines_respect_sentences_and_length() {
        let text = "Short one. Another short one. This sentence is rather longer than the others and must be split between words somewhere.";
        let lines = subtitle_lines(text, 40);
        assert_eq!(lines[0], "Short one. Another short one.");
        assert!(lines.iter().all(|l| l.chars().count() <= 40), "{lines:?}");
        assert_eq!(lines.join(" "), text);
    }

    #[test]
    fn subtitles_fill_their_piece_in_proportion() {
        let subs = subtitles_for("Aaaa bbbb. Cccc dddd eeee ffff.", 10.0, 6.0, 12);
        assert_eq!(subs.len(), 3);
        assert_eq!(subs[0].start, 10.0);
        assert!((subs.last().unwrap().end - 16.0).abs() < 1e-9);
        assert!(
            subs.windows(2)
                .all(|w| (w[0].end - w[1].start).abs() < 1e-9)
        );
        let text = srt(&subs);
        assert!(text.starts_with("1\n00:00:10,000 --> "), "{text}");
        assert_eq!(srt_time(3723.5), "01:02:03,500");
    }

    #[test]
    fn unanchored_visuals_share_the_scene() {
        let slots = schedule(
            &scene(vec![card("v1"), card("v2"), card("v3")]),
            &BTreeMap::new(),
            12.0,
        );
        let times: Vec<(f64, f64)> = slots.iter().map(|s| (s.start, s.end)).collect();
        assert_eq!(times, vec![(0.0, 4.0), (4.0, 8.0), (8.0, 12.0)]);
    }

    #[test]
    fn cues_and_explicit_starts_anchor_visuals() {
        let mut v2 = card("v2");
        v2.sync_to = Some("cue:v2".into());
        let mut v4 = card("v4");
        v4.start = Some(10.0);
        let cues: BTreeMap<String, f64> = [("v2".to_string(), 3.0)].into();
        let slots = schedule(
            &scene(vec![card("v1"), v2.clone(), card("v3"), v4]),
            &cues,
            12.0,
        );
        let starts: Vec<f64> = slots.iter().map(|s| s.start).collect();
        // v3 sits halfway between its anchored neighbours.
        assert_eq!(starts, vec![0.0, 3.0, 6.5, 10.0]);
        assert_eq!(slots.last().unwrap().end, 12.0);

        // A cue the script does not contain falls back to sharing.
        let slots = schedule(&scene(vec![card("v1"), v2]), &BTreeMap::new(), 12.0);
        assert_eq!(slots[1].start, 6.0);
    }

    #[test]
    fn transitions_take_no_time_and_set_the_next_entry() {
        let wipe = visual("x", "transition", json!({"style": "wipe"}));
        let slots = schedule(
            &scene(vec![card("v1"), wipe, card("v2")]),
            &BTreeMap::new(),
            10.0,
        );
        assert_eq!(slots.len(), 2);
        assert_eq!(
            (slots[0].visual, slots[0].entry),
            (0, TransitionStyle::Fade)
        );
        assert_eq!(
            (slots[1].visual, slots[1].entry),
            (2, TransitionStyle::Wipe)
        );
        assert_eq!(slots[1].start, 5.0);
    }
}
