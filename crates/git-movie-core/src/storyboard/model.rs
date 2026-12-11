//! `storyboard.yaml`: the scene-by-scene visual plan, its typed visual
//! parameters, and validation against the schema and the repository.

use std::collections::BTreeSet;
use std::fmt;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::git::{RangeSpec, Repo};
use crate::llm::schema_errors;
use crate::refs::{self, Ref};

pub const SCHEMA: &str = include_str!("../../schemas/storyboard.schema.json");

/// The visual kinds, in the order the reference lists them.
pub const KINDS: [&str; 15] = [
    "title_card",
    "text_card",
    "timeline",
    "code_view",
    "diff_view",
    "code_morph",
    "algorithm_explainer",
    "feature_lifeline",
    "stats_counter",
    "quote_commit_message",
    "transition",
    "churn_heatmap",
    "treemap_evolution",
    "architecture_diagram",
    "author_activity",
];

pub const EDIT_NOTE: &str =
    "# git-movie storyboard. Input of `git-movie script` and `git-movie film`.
# Schema: crates/git-movie-core/schemas/storyboard.schema.json (see README, \"storyboard.yaml\").
# Safe to edit: titles, hints, importance, target_duration_s, the style block,
# and each scene's visuals (add, remove, reorder, change params and timing).
# Keep scene ids unique: script.md segments are matched to scenes by id.
# Every commit, path and line range is checked against the repository.
";

fn default_theme() -> String {
    "dark".to_string()
}
fn default_resolution() -> String {
    "1920x1080".to_string()
}
fn default_fps() -> u32 {
    30
}
fn default_font_ui() -> String {
    "DejaVu Sans".to_string()
}
fn default_font_code() -> String {
    "DejaVu Sans Mono".to_string()
}
fn default_code_max_lines() -> usize {
    18
}
fn default_syntax_theme() -> String {
    "base16-ocean.dark".to_string()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Colors {
    pub bg: String,
    pub panel: String,
    pub fg: String,
    pub muted: String,
    pub accent: String,
    pub add: String,
    pub del: String,
}

impl Default for Colors {
    fn default() -> Self {
        Self {
            bg: "#0f1419".to_string(),
            panel: "#1a2028".to_string(),
            fg: "#e6e6e6".to_string(),
            muted: "#8a94a3".to_string(),
            accent: "#f2b84b".to_string(),
            add: "#5fbf77".to_string(),
            del: "#e0626b".to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_resolution")]
    pub resolution: String,
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default = "default_font_ui")]
    pub font_ui: String,
    #[serde(default = "default_font_code")]
    pub font_code: String,
    /// Most lines of code on screen at once.
    #[serde(default = "default_code_max_lines")]
    pub code_max_lines: usize,
    #[serde(default = "default_syntax_theme")]
    pub syntax_theme: String,
    #[serde(default)]
    pub colors: Colors,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            resolution: default_resolution(),
            fps: default_fps(),
            font_ui: default_font_ui(),
            font_code: default_font_code(),
            code_max_lines: default_code_max_lines(),
            syntax_theme: default_syntax_theme(),
            colors: Colors::default(),
        }
    }
}

impl Style {
    /// `(width, height)` in pixels.
    pub fn size(&self) -> Result<(u32, u32)> {
        let parsed = self
            .resolution
            .split_once('x')
            .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)));
        match parsed {
            // libx264 with yuv420p needs even dimensions.
            Some((w, h)) if w >= 160 && h >= 90 && w % 2 == 0 && h % 2 == 0 => Ok((w, h)),
            _ => bail!(
                "style.resolution {:?} must be WIDTHxHEIGHT with even numbers, e.g. 1920x1080",
                self.resolution
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Visual {
    pub id: String,
    pub kind: String,
    #[serde(default = "empty_object")]
    pub params: Value,
    /// `cue:<visual id>`: start when the narration reaches that cue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_to: Option<String>,
    /// Seconds from the start of the scene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
}

fn empty_object() -> Value {
    Value::Object(serde_json::Map::new())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub id: String,
    pub title: String,
    pub act: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub phase: String,
    pub importance: u8,
    /// Set by the stage from `importance`; a person may change it.
    #[serde(default)]
    pub target_duration_s: f64,
    pub narrative_purpose: String,
    pub narration_hint: String,
    #[serde(default)]
    pub evidence: Vec<String>,
    pub visuals: Vec<Visual>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Storyboard {
    pub version: u32,
    pub repo: String,
    #[serde(default)]
    pub range: RangeSpec,
    pub to_sha: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
    #[serde(default)]
    pub redact: bool,
    #[serde(default)]
    pub storyarc_hash: String,
    #[serde(default)]
    pub generated_at: String,
    #[serde(default)]
    pub tool_version: String,
    #[serde(default)]
    pub model: String,
    pub target_length_s: f64,
    #[serde(default)]
    pub style: Style,
    pub scenes: Vec<Scene>,
}

// ----- typed visual parameters -----

type Lines = (usize, usize);

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TitleCard {
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextCard {
    #[serde(default)]
    pub heading: String,
    pub lines: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Marker {
    pub date: String,
    pub label: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Band {
    pub start: String,
    pub end: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Timeline {
    #[serde(default)]
    pub markers: Vec<Marker>,
    #[serde(default)]
    pub phases: Vec<Band>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Annotation {
    pub line: usize,
    pub text: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodeView {
    pub commit: String,
    pub path: String,
    #[serde(default)]
    pub lines: Option<Lines>,
    #[serde(default)]
    pub highlight: Vec<Lines>,
    #[serde(default)]
    pub annotations: Vec<Annotation>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiffView {
    #[serde(default)]
    pub from: Option<String>,
    pub to: String,
    pub path: String,
    #[serde(default)]
    pub focus_lines: Option<Lines>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MorphStep {
    pub commit: String,
    #[serde(default)]
    pub lines: Option<Lines>,
    #[serde(default)]
    pub label: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodeMorph {
    pub path: String,
    #[serde(default)]
    pub symbol: Option<String>,
    pub steps: Vec<MorphStep>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExplainStep {
    pub text: String,
    #[serde(default)]
    pub lines: Option<Lines>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlgorithmExplainer {
    pub commit: String,
    pub path: String,
    pub lines: Lines,
    pub steps: Vec<ExplainStep>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lifeline {
    pub name: String,
    pub start: String,
    #[serde(default)]
    pub end: Option<String>,
    #[serde(default)]
    pub intensified: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeatureLifeline {
    pub features: Vec<Lifeline>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stat {
    pub label: String,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub metric: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatsCounter {
    pub stats: Vec<Stat>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuoteCommit {
    pub commit: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransitionStyle {
    Cut,
    Fade,
    Wipe,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    pub style: TransitionStyle,
}

/// A visual's parameters, by kind.
#[derive(Clone, Debug)]
pub enum Params {
    TitleCard(TitleCard),
    TextCard(TextCard),
    Timeline(Timeline),
    CodeView(CodeView),
    DiffView(DiffView),
    CodeMorph(CodeMorph),
    AlgorithmExplainer(AlgorithmExplainer),
    FeatureLifeline(FeatureLifeline),
    StatsCounter(StatsCounter),
    QuoteCommit(QuoteCommit),
    Transition(Transition),
    /// Registered kinds that are drawn as a labelled placeholder card.
    Placeholder {
        kind: String,
        params: Value,
    },
}

pub const STAT_METRICS: [&str; 6] = [
    "commits",
    "authors",
    "lines_added",
    "lines_deleted",
    "modules",
    "days",
];

impl Visual {
    /// The parameters as their typed form, or why they do not fit the kind.
    pub fn typed(&self) -> Result<Params, String> {
        fn parse<T: serde::de::DeserializeOwned>(kind: &str, params: &Value) -> Result<T, String> {
            serde_json::from_value(params.clone()).map_err(|e| format!("{kind} params: {e}"))
        }
        let (kind, params) = (self.kind.as_str(), &self.params);
        Ok(match kind {
            "title_card" => Params::TitleCard(parse(kind, params)?),
            "text_card" => Params::TextCard(parse(kind, params)?),
            "timeline" => Params::Timeline(parse(kind, params)?),
            "code_view" => Params::CodeView(parse(kind, params)?),
            "diff_view" => Params::DiffView(parse(kind, params)?),
            "code_morph" => Params::CodeMorph(parse(kind, params)?),
            "algorithm_explainer" => Params::AlgorithmExplainer(parse(kind, params)?),
            "feature_lifeline" => Params::FeatureLifeline(parse(kind, params)?),
            "stats_counter" => Params::StatsCounter(parse(kind, params)?),
            "quote_commit_message" => Params::QuoteCommit(parse(kind, params)?),
            "transition" => Params::Transition(parse(kind, params)?),
            "churn_heatmap" | "treemap_evolution" | "architecture_diagram" | "author_activity" => {
                Params::Placeholder {
                    kind: kind.to_string(),
                    params: params.clone(),
                }
            }
            other => {
                return Err(format!(
                    "unknown visual kind {other:?}; the kinds are: {}",
                    KINDS.join(", ")
                ));
            }
        })
    }
}

/// One thing wrong with a storyboard, located by scene and visual.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub scene: String,
    pub visual: Option<String>,
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.scene, &self.visual) {
            (scene, _) if scene.is_empty() => write!(f, "{}", self.message),
            (scene, Some(visual)) => write!(f, "scene {scene}, visual {visual}: {}", self.message),
            (scene, None) => write!(f, "scene {scene}: {}", self.message),
        }
    }
}

fn is_date(text: &str) -> bool {
    chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").is_ok()
}

fn file_ref(commit: &str, path: &str, lines: Option<Lines>) -> Ref {
    Ref {
        sha: commit.to_string(),
        path: Some(path.to_string()),
        lines,
    }
}

/// Problems with one visual's parameters: shape, dates, and every commit,
/// path and line range against the repository.
fn check_visual(repo: &Repo, visual: &Visual, out: &mut Vec<String>) -> Result<()> {
    fn check(repo: &Repo, out: &mut Vec<String>, reference: Ref) -> Result<()> {
        if let Some(problem) = refs::check(repo, &reference)? {
            out.push(problem);
        }
        Ok(())
    }
    let commit_only = |sha: &str| Ref {
        sha: sha.to_string(),
        path: None,
        lines: None,
    };
    let params = match visual.typed() {
        Ok(params) => params,
        Err(problem) => {
            out.push(problem);
            return Ok(());
        }
    };
    let mut bad_dates: Vec<String> = Vec::new();
    let mut date = |text: &str| {
        if !is_date(text) {
            bad_dates.push(format!("{text:?} is not a date (YYYY-MM-DD)"));
        }
    };
    match params {
        Params::TitleCard(_) | Params::Transition(_) => {}
        Params::TextCard(card) => {
            if card.lines.is_empty() || card.lines.len() > 6 {
                out.push("text_card needs 1 to 6 lines".to_string());
            }
        }
        Params::Timeline(timeline) => {
            timeline.markers.iter().for_each(|m| date(&m.date));
            timeline.phases.iter().for_each(|p| {
                date(&p.start);
                date(&p.end);
            });
        }
        Params::CodeView(view) => {
            check(repo, out, file_ref(&view.commit, &view.path, view.lines))?;
            for range in &view.highlight {
                check(repo, out, file_ref(&view.commit, &view.path, Some(*range)))?;
            }
            for note in &view.annotations {
                check(
                    repo,
                    out,
                    file_ref(&view.commit, &view.path, Some((note.line, note.line))),
                )?;
            }
        }
        Params::DiffView(diff) => {
            check(repo, out, commit_only(&diff.to))?;
            if let Some(from) = &diff.from {
                check(repo, out, commit_only(from))?;
            }
            if repo.commit_exists(&diff.to) {
                let before = match &diff.from {
                    Some(from) => from.clone(),
                    None => format!("{}^", diff.to),
                };
                let in_new = repo.line_count(&diff.to, &diff.path)?;
                let in_old = if repo.commit_exists(&before) {
                    repo.line_count(&before, &diff.path)?
                } else {
                    None
                };
                if in_new.is_none() && in_old.is_none() {
                    out.push(format!(
                        "diff_view: {} exists neither at {} nor before it",
                        diff.path, diff.to
                    ));
                } else if repo.commit_exists(&before)
                    && repo.diff(&before, &diff.to, &diff.path)?.trim().is_empty()
                {
                    out.push(format!(
                        "diff_view: {} did not change between {before} and {}; pick a commit that changed it",
                        diff.path, diff.to
                    ));
                }
                if let (Some(lines), Some(_)) = (diff.focus_lines, in_new) {
                    check(repo, out, file_ref(&diff.to, &diff.path, Some(lines)))?;
                }
            }
        }
        Params::CodeMorph(morph) => {
            if !(2..=6).contains(&morph.steps.len()) {
                out.push("code_morph needs 2 to 6 steps".to_string());
            }
            let last = morph.steps.len().saturating_sub(1);
            for (i, step) in morph.steps.iter().enumerate() {
                // The last step may show the code gone.
                if i == last
                    && repo.commit_exists(&step.commit)
                    && repo.line_count(&step.commit, &morph.path)?.is_none()
                {
                    continue;
                }
                check(repo, out, file_ref(&step.commit, &morph.path, step.lines))?;
            }
        }
        Params::AlgorithmExplainer(explainer) => {
            check(
                repo,
                out,
                file_ref(&explainer.commit, &explainer.path, Some(explainer.lines)),
            )?;
            if explainer.steps.is_empty() || explainer.steps.len() > 6 {
                out.push("algorithm_explainer needs 1 to 6 steps".to_string());
            }
            for step in &explainer.steps {
                if let Some((a, b)) = step.lines
                    && (a < explainer.lines.0 || b > explainer.lines.1 || a > b)
                {
                    out.push(format!(
                        "algorithm_explainer: step lines {a}-{b} are outside the shown lines {}-{}",
                        explainer.lines.0, explainer.lines.1
                    ));
                }
            }
        }
        Params::FeatureLifeline(lifeline) => {
            if lifeline.features.is_empty() || lifeline.features.len() > 8 {
                out.push("feature_lifeline needs 1 to 8 features".to_string());
            }
            for feature in &lifeline.features {
                date(&feature.start);
                feature.end.iter().for_each(|d| date(d));
                feature.intensified.iter().for_each(|d| date(d));
            }
        }
        Params::StatsCounter(counter) => {
            if counter.stats.is_empty() || counter.stats.len() > 4 {
                out.push("stats_counter needs 1 to 4 stats".to_string());
            }
            for stat in &counter.stats {
                match (&stat.value, &stat.metric) {
                    (Some(_), None) => {}
                    (None, Some(metric)) if STAT_METRICS.contains(&metric.as_str()) => {}
                    (None, Some(metric)) => out.push(format!(
                        "stats_counter: unknown metric {metric:?}; use one of {}",
                        STAT_METRICS.join(", ")
                    )),
                    _ => out.push(format!(
                        "stats_counter: {:?} needs exactly one of `value` and `metric`",
                        stat.label
                    )),
                }
            }
        }
        Params::QuoteCommit(quote) => check(repo, out, commit_only(&quote.commit))?,
        Params::Placeholder { params, .. } => {
            for key in ["commit", "compare_to"] {
                if let Some(sha) = params.get(key).and_then(Value::as_str) {
                    check(repo, out, commit_only(sha))?;
                }
            }
        }
    }
    out.extend(bad_dates);
    Ok(())
}

/// Everything wrong with `scenes` beyond what the schema checks: ids,
/// timing references, parameters per kind, and every ref.
pub fn check_scenes(repo: &Repo, scenes: &[Scene]) -> Result<Vec<Problem>> {
    let mut problems = Vec::new();
    let mut scene_ids = BTreeSet::new();
    for scene in scenes {
        let mut scene_problem = |visual: Option<&str>, message: String| {
            problems.push(Problem {
                scene: scene.id.clone(),
                visual: visual.map(str::to_string),
                message,
            })
        };
        if !scene_ids.insert(scene.id.as_str()) {
            scene_problem(None, "this scene id is used more than once".to_string());
        }
        if scene.visuals.is_empty() {
            scene_problem(None, "a scene needs at least one visual".to_string());
        }
        if scene.visuals.iter().all(|v| v.kind == "transition") && !scene.visuals.is_empty() {
            scene_problem(
                None,
                "a scene needs a visual besides its transition".to_string(),
            );
        }
        for text in &scene.evidence {
            match refs::parse_one(text) {
                None => scene_problem(
                    None,
                    format!(
                        "evidence {text:?} is not a ref like [a1b2c3d] or [path:10-40@a1b2c3d]"
                    ),
                ),
                Some(reference) => {
                    if let Some(problem) = refs::check(repo, &reference)? {
                        scene_problem(None, format!("evidence {problem}"));
                    }
                }
            }
        }
        let ids: Vec<&str> = scene.visuals.iter().map(|v| v.id.as_str()).collect();
        for (i, visual) in scene.visuals.iter().enumerate() {
            if ids[..i].contains(&visual.id.as_str()) {
                scene_problem(
                    Some(&visual.id),
                    "this visual id is used more than once in the scene".to_string(),
                );
            }
            if let Some(sync) = &visual.sync_to {
                match sync.strip_prefix("cue:") {
                    Some(target) if ids.contains(&target) => {}
                    _ => scene_problem(
                        Some(&visual.id),
                        format!(
                            "sync_to {sync:?} must be `cue:<id of a visual in this scene>` ({})",
                            ids.join(", ")
                        ),
                    ),
                }
            }
            let mut found = Vec::new();
            check_visual(repo, visual, &mut found)?;
            for message in found {
                scene_problem(Some(&visual.id), message);
            }
        }
    }
    Ok(problems)
}

impl Storyboard {
    /// Parse and fully validate a storyboard file. Errors name the file
    /// and line: the YAML position for syntax, the scene's line otherwise.
    pub fn parse(text: &str, what: &str, repo: Option<&Repo>) -> Result<Storyboard> {
        let value: Value = serde_yaml_ng::from_str(text).map_err(|e| {
            let line = e.location().map_or(1, |l| l.line());
            anyhow::anyhow!("{what}:{line}: {e}")
        })?;
        let scene_line = |id: &str| -> usize {
            text.lines()
                .position(|line| {
                    let line = line.trim_start().trim_start_matches("- ");
                    line.strip_prefix("id:")
                        .is_some_and(|rest| rest.trim().trim_matches(['"', '\'']) == id)
                })
                .map_or(1, |index| index + 1)
        };
        let schema: Value = serde_json::from_str(SCHEMA).context("storyboard schema")?;
        let violations = schema_errors(&schema, &value)?;
        if !violations.is_empty() {
            let lines: Vec<String> = violations
                .iter()
                .map(|violation| {
                    // "/scenes/2/visuals/0/params: ..." → the scene's id and line.
                    let scene = violation
                        .strip_prefix("/scenes/")
                        .and_then(|rest| rest.split(['/', ':']).next())
                        .and_then(|index| index.parse::<usize>().ok())
                        .and_then(|index| value["scenes"][index]["id"].as_str());
                    match scene {
                        Some(id) => format!("{what}:{}: scene {id}: {violation}", scene_line(id)),
                        None => format!("{what}:1: {violation}"),
                    }
                })
                .collect();
            bail!("{}", lines.join("\n"));
        }
        let board: Storyboard =
            serde_json::from_value(value).map_err(|e| anyhow::anyhow!("{what}:1: {e}"))?;
        board
            .style
            .size()
            .map_err(|e| anyhow::anyhow!("{what}:1: {e}"))?;
        if let Some(repo) = repo {
            let problems = check_scenes(repo, &board.scenes)?;
            if !problems.is_empty() {
                let lines: Vec<String> = problems
                    .iter()
                    .map(|p| format!("{what}:{}: {p}", scene_line(&p.scene)))
                    .collect();
                bail!("{}", lines.join("\n"));
            }
        }
        Ok(board)
    }

    pub fn to_yaml(&self) -> Result<String> {
        Ok(format!("{EDIT_NOTE}{}", serde_yaml_ng::to_string(self)?))
    }

    pub fn scene(&self, id: &str) -> Option<&Scene> {
        self.scenes.iter().find(|s| s.id == id)
    }
}

/// Give each scene a share of `target_s` in proportion to its importance,
/// with a floor so that no scene is too short to read.
pub fn allocate_durations(scenes: &mut [Scene], target_s: f64) {
    const FLOOR_S: f64 = 6.0;
    let weight: f64 = scenes.iter().map(|s| f64::from(s.importance.max(1))).sum();
    if weight <= 0.0 {
        return;
    }
    for scene in scenes.iter_mut() {
        let share = target_s * f64::from(scene.importance.max(1)) / weight;
        scene.target_duration_s = (share.max(FLOOR_S) * 2.0).round() / 2.0;
    }
}
