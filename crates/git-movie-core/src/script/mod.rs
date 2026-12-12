//! Stage 3: `script`. One LLM call per scene writes the narration; the
//! program checks cues and refs, estimates spoken length, and keeps hand
//! edits to the segments it was not asked to regenerate.

pub mod format;

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::filter::Filter;
use crate::git::Repo;
use crate::llm::{Request, Runner};
use crate::prompts::Template;
use crate::stage::Ctx;
use crate::storyarc::StoryArc;
use crate::storyboard::{self, Params, Scene, Storyboard, numbered};
use crate::workdir::Written;
use crate::{TOOL_VERSION, hash_str, progress, refs};

pub use format::{Front, Script, Segment, duration_advice, estimate_s, word_count};

const SCHEMA: &str = include_str!("../../schemas/script-scene.schema.json");
/// Most lines of any one piece of code quoted to the model.
const CODE_LINES: usize = 80;

pub const TONES: [&str; 3] = ["documentary", "technical", "casual"];

pub struct Options {
    pub tone: String,
    /// Regenerate only this scene's segment.
    pub scene: Option<String>,
    /// `storyarc.md`, for context; optional.
    pub storyarc: Option<std::path::PathBuf>,
}

fn tone_description(tone: &str) -> &'static str {
    match tone {
        "technical" => {
            "technical: precise and direct, for engineers; name techniques and data structures plainly, no hype"
        }
        "casual" => {
            "casual: relaxed and friendly, like explaining to a colleague over coffee; still accurate"
        }
        _ => {
            "documentary: clear, engaging and measured, like a well-made documentary; curious, never breathless"
        }
    }
}

/// The code a scene shows, numbered, so the narration can describe it.
fn scene_code(repo: &Repo, scene: &Scene, filter: &Filter) -> Result<String> {
    let mut out = String::new();
    let show =
        |out: &mut String, commit: &str, path: &str, lines: Option<(usize, usize)>| -> Result<()> {
            if !filter.sendable(path) {
                return Ok(());
            }
            let Some(text) = repo.show_file(commit, path)? else {
                let _ = writeln!(
                    out,
                    "{path} at {commit}: (the file does not exist at this commit)\n"
                );
                return Ok(());
            };
            let (first, last) = lines.unwrap_or((1, text.lines().count().max(1)));
            let last = last.min(first + CODE_LINES - 1);
            let _ = writeln!(
                out,
                "{path} at {commit}, lines {first}-{last}:\n```\n{}```\n",
                numbered(&filter.redact(&text), first, last)
            );
            Ok(())
        };
    for visual in &scene.visuals {
        match visual.typed() {
            Ok(Params::CodeView(view)) => show(&mut out, &view.commit, &view.path, view.lines)?,
            Ok(Params::AlgorithmExplainer(explainer)) => show(
                &mut out,
                &explainer.commit,
                &explainer.path,
                Some(explainer.lines),
            )?,
            Ok(Params::CodeMorph(morph)) => {
                for step in &morph.steps {
                    show(&mut out, &step.commit, &morph.path, step.lines)?;
                }
            }
            Ok(Params::DiffView(diff)) if filter.sendable(&diff.path) => {
                let from = diff.from.clone().unwrap_or_else(|| format!("{}^", diff.to));
                if repo.commit_exists(&from) {
                    let text = repo.diff(&from, &diff.to, &diff.path)?;
                    let shown: String = text
                        .lines()
                        .take(CODE_LINES)
                        .map(|l| format!("{l}\n"))
                        .collect();
                    let _ = writeln!(
                        out,
                        "Diff of {} from {from} to {}:\n```diff\n{}```\n",
                        diff.path,
                        diff.to,
                        filter.redact(&shown)
                    );
                } else {
                    show(&mut out, &diff.to, &diff.path, None)?;
                }
            }
            Ok(Params::QuoteCommit(quote)) => {
                let message = repo.git(&[
                    "log",
                    "-1",
                    "--format=%an, %ad:%n%B",
                    "--date=short",
                    &quote.commit,
                ])?;
                let _ = writeln!(
                    out,
                    "Commit {} message:\n{}\n",
                    quote.commit,
                    filter.redact(message.trim())
                );
            }
            _ => {}
        }
    }
    if out.is_empty() {
        out.push_str("(this scene shows no code)\n");
    }
    Ok(out)
}

/// The cue ids a narration must contain: targets of the scene's `sync_to`.
fn required_cues(scene: &Scene) -> Vec<String> {
    let mut cues: Vec<String> = Vec::new();
    for visual in &scene.visuals {
        if let Some(target) = visual
            .sync_to
            .as_deref()
            .and_then(|s| s.strip_prefix("cue:"))
            && !cues.iter().any(|c| c == target)
        {
            cues.push(target.to_string());
        }
    }
    cues
}

/// Problems with a narration for `scene`: unknown or missing cues, refs
/// that do not hold, and a length far from the plan.
pub fn check_narration(repo: &Repo, scene: &Scene, narration: &str, wpm: u32) -> Vec<String> {
    let mut problems = Vec::new();
    let ids: Vec<&str> = scene.visuals.iter().map(|v| v.id.as_str()).collect();
    let present: Vec<String> = refs::cues(narration)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    for cue in &present {
        if !ids.contains(&cue.as_str()) {
            problems.push(format!(
                "cue [[cue: {cue}]] names no visual of scene {}; its visuals are: {}",
                scene.id,
                ids.join(", ")
            ));
        }
    }
    for cue in required_cues(scene) {
        if !present.contains(&cue) {
            problems.push(format!("the narration must contain the marker [[cue: {cue}]] where that visual should appear"));
        }
    }
    // A cue with nothing spoken after it would show its visual only in
    // the closing pause.
    if let Some((id, range)) = refs::cues(narration).last()
        && refs::strip_markup(&narration[range.end..]).is_empty()
    {
        problems.push(format!(
            "[[cue: {id}]] is at the very end; put it before the sentence that the visual accompanies"
        ));
    }
    if narration.contains("[[") && refs::cues(narration).len() != narration.matches("[[").count() {
        problems.push("a cue marker is malformed; write it exactly as [[cue: ID]]".to_string());
    }
    match refs::check_text(repo, narration) {
        Ok(found) => problems.extend(found),
        Err(e) => problems.push(e.to_string()),
    }
    let words = word_count(narration) as f64;
    let planned = scene.target_duration_s * f64::from(wpm) / 60.0;
    // Only a gross miss is refused; a near miss gets advice after writing.
    if planned > 0.0 && !(0.4 * planned..=1.8 * planned).contains(&words) {
        problems.push(format!(
            "the narration has {words:.0} words; write about {planned:.0} (between {:.0} and {:.0})",
            0.7 * planned,
            1.3 * planned
        ));
    }
    problems
}

/// What every scene's request shares.
struct Shared<'a> {
    ctx: &'a Ctx<'a>,
    template: &'a Template,
    schema: &'a Value,
    repo: &'a Repo,
    filter: &'a Filter,
    board: &'a Storyboard,
    narrative: &'a str,
    tone: &'a str,
}

fn scene_request(shared: &Shared, index: usize) -> Result<Request> {
    let Shared {
        ctx,
        template,
        schema,
        repo,
        filter,
        board,
        narrative,
        tone,
    } = *shared;
    let scene = &board.scenes[index];
    let words = scene.target_duration_s * f64::from(ctx.config.wpm) / 60.0;
    let neighbour = |other: Option<&Scene>| {
        other.map_or("(none: this is the edge of the film)".to_string(), |s| {
            format!("{}: {}", s.title, s.narration_hint)
        })
    };
    let required = required_cues(scene);
    let optional: Vec<&str> = scene
        .visuals
        .iter()
        .skip(1)
        .map(|v| v.id.as_str())
        .collect();
    let (system, user) = template.render(&[
        ("tone", tone_description(tone)),
        ("words", &format!("{words:.0}")),
        ("seconds", &format!("{:.0}", scene.target_duration_s)),
        ("min_words", &format!("{:.0}", words * 0.7)),
        ("max_words", &format!("{:.0}", words * 1.3)),
        (
            "required_cues",
            &if required.is_empty() {
                "none".to_string()
            } else {
                required.join(", ")
            },
        ),
        (
            "visual_ids",
            &if optional.is_empty() {
                "none".to_string()
            } else {
                optional.join(", ")
            },
        ),
        ("storyarc", narrative),
        ("position", &(index + 1).to_string()),
        ("total", &board.scenes.len().to_string()),
        (
            "previous",
            &neighbour(index.checked_sub(1).and_then(|i| board.scenes.get(i))),
        ),
        ("next", &neighbour(board.scenes.get(index + 1))),
        ("scene", serde_yaml_ng::to_string(scene)?.trim()),
        ("code", &scene_code(repo, scene, filter)?),
    ])?;
    Ok(Request {
        template: template.id(),
        label: format!("script {}", scene.id),
        system,
        user,
        schema: schema.clone(),
        max_tokens: ctx.config.max_tokens.min(4000),
    })
}

/// Run the stage. Returns `None` on a dry run.
pub fn run(
    ctx: &Ctx,
    storyboard_path: &Path,
    repo_override: Option<&str>,
    options: &Options,
    out: &Path,
) -> Result<Option<Written>> {
    if !TONES.contains(&options.tone.as_str()) {
        bail!(
            "unknown tone {:?}; use one of {}",
            options.tone,
            TONES.join(", ")
        );
    }
    let what = storyboard_path.display().to_string();
    let board_text =
        std::fs::read_to_string(storyboard_path).with_context(|| format!("reading {what}"))?;
    let unchecked = Storyboard::parse(&board_text, &what, None)?;
    let repo = storyboard::open_repo(&unchecked.repo, repo_override, ctx)?;
    let board = Storyboard::parse(&board_text, &what, Some(&repo))?;
    let filter = Filter::new(&board.exclude, board.redact)?;

    let arc_path = options.storyarc.clone().or_else(|| {
        storyboard_path
            .parent()
            .map(|dir| dir.join("storyarc.md"))
            .filter(|p| p.exists())
    });
    let narrative = match &arc_path {
        Some(path) => {
            let text = std::fs::read_to_string(path)
                .with_context(|| format!("reading {}", path.display()))?;
            StoryArc::parse(&text, &path.display().to_string())?.narrative()
        }
        None => {
            progress::warn(
                "no storyarc.md beside the storyboard (pass --storyarc): writing from the storyboard alone",
            );
            "(not available; rely on the scene below)".to_string()
        }
    };

    // Which scenes to write, and what to keep.
    let existing = match std::fs::read_to_string(out) {
        Ok(text) => Some(Script::parse(&text, &out.display().to_string())?),
        Err(_) => None,
    };
    let indices: Vec<usize> = match &options.scene {
        Some(id) => {
            let Some(index) = board.scenes.iter().position(|s| &s.id == id) else {
                bail!(
                    "{what}: no scene {id}; the scenes are: {}",
                    board
                        .scenes
                        .iter()
                        .map(|s| s.id.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            };
            if existing.is_none() {
                bail!(
                    "--scene {id} regenerates one segment of an existing script, but {} does not exist; run without --scene first",
                    out.display()
                );
            }
            vec![index]
        }
        None => (0..board.scenes.len()).collect(),
    };

    let template = Template::load("script-scene", ctx.home)?;
    let schema: Value = serde_json::from_str(SCHEMA).context("script-scene schema")?;
    let shared = Shared {
        ctx,
        template: &template,
        schema: &schema,
        repo: &repo,
        filter: &filter,
        board: &board,
        narrative: &narrative,
        tone: &options.tone,
    };
    let requests: Vec<Request> = indices
        .iter()
        .map(|&i| scene_request(&shared, i))
        .collect::<Result<_>>()?;
    // Asking for one scene again is asking for a new take.
    let runner = Runner::new(ctx.llm, ctx.workdir).refreshing(options.scene.is_some());
    runner.estimate("script", &requests, 220);
    if ctx.dry_run {
        progress::info("script: dry run, nothing called or written");
        return Ok(None);
    }
    let wpm = ctx.config.wpm;
    let replies = runner.call_all(&requests, &|i, value| {
        check_narration(
            &repo,
            &board.scenes[indices[i]],
            value["narration"].as_str().unwrap_or(""),
            wpm,
        )
    })?;

    let mut lexicon: Vec<(String, String)> = existing
        .as_ref()
        .map(|s| s.lexicon.clone())
        .unwrap_or_default();
    let mut fresh: BTreeMap<&str, Segment> = BTreeMap::new();
    for (reply, &index) in replies.iter().zip(&indices) {
        let scene = &board.scenes[index];
        for entry in reply["lexicon"].as_array().into_iter().flatten() {
            if let (Some(term), Some(say)) = (entry["term"].as_str(), entry["say"].as_str())
                && !lexicon.iter().any(|(known, _)| known == term)
            {
                lexicon.push((term.to_string(), say.to_string()));
            }
        }
        fresh.insert(
            &scene.id,
            Segment {
                id: scene.id.clone(),
                title: scene.title.clone(),
                voice: String::new(),
                text: reply["narration"]
                    .as_str()
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
                line: 0,
            },
        );
    }

    // Storyboard order; segments not regenerated are kept as they are.
    let mut segments = Vec::new();
    for scene in &board.scenes {
        match (
            fresh.remove(scene.id.as_str()),
            existing.as_ref().and_then(|s| s.segment(&scene.id)),
        ) {
            (Some(mut new), old) => {
                if let Some(old) = old {
                    new.voice = old.voice.clone();
                }
                segments.push(new);
            }
            (None, Some(old)) => segments.push(old.clone()),
            (None, None) => progress::warn(format!(
                "scene {} has no segment yet; run `git-movie script --scene {}` or a full run",
                scene.id, scene.id
            )),
        }
    }
    let script = Script {
        front: Front {
            storyboard_hash: hash_str(&board_text),
            tone: options.tone.clone(),
            wpm,
            generated_at: ctx.generated_at.clone(),
            tool_version: TOOL_VERSION.to_string(),
            model: runner.model().to_string(),
            // A voice chosen in the file survives regeneration.
            tts: existing
                .as_ref()
                .map_or_else(|| ctx.config.tts.provider.clone(), |s| s.front.tts.clone()),
            voice: existing
                .as_ref()
                .map_or_else(|| ctx.config.tts.voice.clone(), |s| s.front.voice.clone()),
        },
        lexicon,
        segments,
    };
    let targets: BTreeMap<String, f64> = board
        .scenes
        .iter()
        .map(|s| (s.id.clone(), s.target_duration_s))
        .collect();
    let text = script.render(&targets)?;

    // Edit-safety: a full run protects the whole file; a one-scene run
    // only the segment it replaces.
    let protect = match (&options.scene, &existing) {
        (Some(id), Some(old)) => {
            let recorded = ctx
                .workdir
                .record(out)
                .and_then(|r| r.segments.get(id).cloned());
            old.segment(id)
                .is_some_and(|segment| recorded.as_deref() != Some(segment.hash().as_str()))
        }
        // The file hash alone would miss an edit that a one-scene run
        // carried over, so the segments are compared too.
        _ => {
            ctx.workdir.hand_edited(out)
                || existing.as_ref().is_some_and(|old| {
                    let recorded = ctx
                        .workdir
                        .record(out)
                        .map(|r| r.segments)
                        .unwrap_or_default();
                    old.segments
                        .iter()
                        .any(|s| recorded.get(&s.id) != Some(&s.hash()))
                })
        }
    };
    // Segments kept from a hand-edited file stay "edited": record their
    // old hashes, not the hashes of the text just carried over.
    let mut hashes = script.segment_hashes();
    if options.scene.is_some()
        && let Some(record) = ctx.workdir.record(out)
    {
        for (id, hash) in &mut hashes {
            if Some(id) != options.scene.as_ref() {
                match record.segments.get(id) {
                    Some(old) => *hash = old.clone(),
                    None => hash.clear(),
                }
            }
        }
    }
    let written = ctx
        .workdir
        .write_output(out, &text, hashes, protect, ctx.force)?;
    runner.report("script");

    let mut total = 0.0;
    for segment in &script.segments {
        total += estimate_s(&segment.text, wpm);
        if let Some(advice) = duration_advice(&segment.id, &segment.text, targets[&segment.id], wpm)
        {
            progress::warn(advice);
        }
    }
    progress::info(format!(
        "script: wrote {} ({} segments, about {} spoken; the film is planned for {})",
        written.path().display(),
        script.segments.len(),
        crate::llm::human_duration(total),
        crate::llm::human_duration(board.target_length_s)
    ));
    Ok(Some(written))
}
