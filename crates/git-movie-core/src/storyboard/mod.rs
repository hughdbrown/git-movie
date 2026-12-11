//! Stage 2: `storyboard`. An LLM plans the scenes from `storyarc.md`; the
//! program validates the plan against the schema and the repository, and
//! allots screen time by importance.

pub mod model;

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::Value;

use crate::analysis::{self, Analysis};
use crate::filter::Filter;
use crate::git::Repo;
use crate::llm::{Request, Runner};
use crate::prompts::Template;
use crate::stage::Ctx;
use crate::storyarc::{self, StoryArc};
use crate::workdir::Written;
use crate::{TOOL_VERSION, hash_str, progress, refs};

pub use model::{
    Params, Problem, Scene, Storyboard, Style, Visual, allocate_durations, check_scenes,
};

const LLM_SCHEMA: &str = include_str!("../../schemas/storyboard-llm.schema.json");
pub const VISUAL_REFERENCE: &str = include_str!("../../prompts/visual-reference.md");
/// Seconds of film per scene when suggesting a scene count.
const SECONDS_PER_SCENE: f64 = 22.0;
const CATALOGUE_COMMITS: usize = 80;

pub struct Options {
    pub target_length_s: f64,
}

/// Numbered source lines `first..=last` of `text`.
pub fn numbered(text: &str, first: usize, last: usize) -> String {
    let mut out = String::new();
    for (i, line) in text
        .lines()
        .enumerate()
        .skip(first.saturating_sub(1))
        .take(last + 1 - first.max(1))
    {
        let _ = writeln!(out, "{:>4}| {line}", i + 1);
    }
    out
}

fn algorithm_code(repo: &Repo, arc: &StoryArc, filter: &Filter) -> Result<String> {
    let mut out = String::new();
    for (item, location) in arc.algorithms() {
        let (Some(path), Some((first, last))) = (&location.path, location.lines) else {
            continue;
        };
        if !filter.sendable(path) {
            continue;
        }
        let Some(text) = repo.show_file(&location.sha, path)? else {
            continue;
        };
        let _ = writeln!(out, "### {}: {} {location}", item.id, item.title);
        if let Some(history) = item.get("history") {
            let _ = writeln!(out, "Commits that changed {path}, oldest first: {history}");
        }
        let _ = writeln!(
            out,
            "```\n{}```\n",
            numbered(&filter.redact(&text), first, last)
        );
    }
    if out.is_empty() {
        out.push_str("(none)\n");
    }
    Ok(out)
}

/// The commits the story arc cites, each with the files it changed, so
/// the model can choose diffs that exist.
fn catalogue(a: &Analysis, narrative: &str) -> String {
    let mut seen = Vec::new();
    let mut out = String::new();
    for located in refs::extract(narrative) {
        let sha = located.reference.sha;
        if seen.contains(&sha) || seen.len() >= CATALOGUE_COMMITS {
            continue;
        }
        let Some(commit) = a.commits.iter().find(|c| c.sha.starts_with(&sha)) else {
            continue;
        };
        let _ = writeln!(
            out,
            "{} {} {} | files: {}",
            a.short(&commit.sha),
            commit.date,
            commit.subject,
            commit.files.join(", ")
        );
        seen.push(sha);
    }
    if out.is_empty() {
        out.push_str("(none)\n");
    }
    out
}

/// Open the repository a stage file names, unless `--repo` overrides it.
pub fn open_repo(recorded: &str, override_spec: Option<&str>, ctx: &Ctx) -> Result<Repo> {
    let spec = override_spec.unwrap_or(recorded);
    Repo::open(spec, &ctx.workdir.clones_dir()).with_context(|| {
        format!("opening the repository {spec} (pass --repo to use another location)")
    })
}

/// Run the stage. Returns `None` on a dry run.
pub fn run(
    ctx: &Ctx,
    storyarc_path: &Path,
    repo_override: Option<&str>,
    options: &Options,
    out: &Path,
) -> Result<Option<Written>> {
    let what = storyarc_path.display().to_string();
    let text = std::fs::read_to_string(storyarc_path).with_context(|| format!("reading {what}"))?;
    let arc = StoryArc::parse(&text, &what)?;
    let repo = open_repo(&arc.front.repo, repo_override, ctx)?;
    for warning in storyarc::dangling_refs(&repo, &text, &what)? {
        progress::warn(warning);
    }
    let filter = Filter::new(&arc.front.exclude, arc.front.redact)?;
    let a = analysis::analyze(
        &repo,
        &arc.front.range,
        &filter,
        ctx.config.max_commits,
        ctx.workdir,
    )?;
    let narrative = arc.narrative();

    let template = Template::load("storyboard", ctx.home)?;
    let scene_count = ((options.target_length_s / SECONDS_PER_SCENE).round() as usize).clamp(3, 40);
    let style = Style::default();
    let (system, user) = template.render(&[
        ("scene_count", &scene_count.to_string()),
        (
            "target_length",
            &crate::llm::human_duration(options.target_length_s),
        ),
        ("max_lines", &style.code_max_lines.to_string()),
        ("visual_reference", VISUAL_REFERENCE),
        ("storyarc", &narrative),
        ("metrics", arc.metrics()),
        ("algorithm_code", &algorithm_code(&repo, &arc, &filter)?),
        ("catalogue", &catalogue(&a, &narrative)),
    ])?;
    let request = Request {
        template: template.id(),
        label: "storyboard".to_string(),
        system,
        user,
        schema: serde_json::from_str(LLM_SCHEMA).context("storyboard-llm schema")?,
        max_tokens: ctx.config.max_tokens,
    };
    let runner = Runner::new(ctx.llm, ctx.workdir);
    runner.estimate(
        "storyboard",
        std::slice::from_ref(&request),
        300 * scene_count as u64,
    );
    if ctx.dry_run {
        progress::info("storyboard: dry run, nothing called or written");
        return Ok(None);
    }

    let reply = runner.call(&request, &|value: &Value| {
        let scenes: Vec<Scene> = match serde_json::from_value(value["scenes"].clone()) {
            Ok(scenes) => scenes,
            Err(e) => return vec![e.to_string()],
        };
        match check_scenes(&repo, &scenes) {
            Ok(problems) => problems.iter().map(Problem::to_string).collect(),
            Err(e) => vec![e.to_string()],
        }
    })?;
    let mut scenes: Vec<Scene> =
        serde_json::from_value(reply["scenes"].clone()).context("reading the storyboard reply")?;
    allocate_durations(&mut scenes, options.target_length_s);

    let board = Storyboard {
        version: 1,
        repo: arc.front.repo.clone(),
        range: arc.front.range.clone(),
        to_sha: arc.front.to_sha.clone(),
        exclude: arc.front.exclude.clone(),
        redact: arc.front.redact,
        storyarc_hash: hash_str(&text),
        generated_at: ctx.generated_at.clone(),
        tool_version: TOOL_VERSION.to_string(),
        model: runner.model().to_string(),
        target_length_s: options.target_length_s,
        style,
        scenes,
    };
    let yaml = board.to_yaml()?;
    Storyboard::parse(&yaml, "generated storyboard", Some(&repo))
        .context("internal error: the generated storyboard does not validate")?;
    let written = ctx.write(out, &yaml, BTreeMap::new())?;
    runner.report("storyboard");
    progress::info(format!(
        "storyboard: wrote {} ({} scenes, {} planned)",
        written.path().display(),
        board.scenes.len(),
        crate::llm::human_duration(board.scenes.iter().map(|s| s.target_duration_s).sum())
    ));
    Ok(Some(written))
}
