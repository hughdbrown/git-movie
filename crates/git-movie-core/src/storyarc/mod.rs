//! Stage 1: `storyarc`. Deterministic analysis, then LLM interpretation
//! by map-reduce: one summary per chunk of each phase, one pick of the
//! code worth explaining, one reduce into the story arc.

pub mod format;
pub mod metrics;

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::analysis::{self, Analysis, CommitBrief, truncate_chars};
use crate::filter::Filter;
use crate::git::{RangeSpec, Repo};
use crate::llm::{Request, Runner};
use crate::prompts::Template;
use crate::refs::{self, Ref};
use crate::stage::Ctx;
use crate::workdir::Written;
use crate::{TOOL_VERSION, hash_parts, progress};

pub use format::{Front, Item, StoryArc};

const MAP_SCHEMA: &str = include_str!("../../schemas/storyarc-map.schema.json");
const ALGORITHMS_SCHEMA: &str = include_str!("../../schemas/storyarc-algorithms.schema.json");
const REDUCE_SCHEMA: &str = include_str!("../../schemas/storyarc-reduce.schema.json");

/// Commits per map call, and map calls per phase. A phase with more
/// commits than the product is sampled evenly.
const CHUNK_COMMITS: usize = 150;
const MAX_CHUNK_COMMITS: usize = 600;
const CHUNKS_PER_PHASE: usize = 4;
/// Longest passage an algorithm pick may cover.
const MAX_ALGORITHM_LINES: usize = 60;
const CANDIDATE_FILES: usize = 12;
const CANDIDATE_LINES: usize = 300;
const CANDIDATE_CHARS: usize = 80_000;

const CODE_EXTENSIONS: &[&str] = &[
    "rs", "go", "py", "js", "ts", "tsx", "jsx", "java", "kt", "c", "h", "cc", "cpp", "hpp", "cs",
    "rb", "php", "swift", "scala", "ex", "exs", "hs", "ml", "clj", "lua", "sh", "zig", "dart",
    "sql", "r", "jl",
];

/// What to analyse and what to keep away from the model.
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub range: RangeSpec,
    pub exclude: Vec<String>,
    pub redact: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Purpose {
    pub text: String,
    pub evidence: Vec<String>,
    pub shift: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct PhaseOut {
    pub id: String,
    pub name: String,
    pub start: String,
    pub end: String,
    pub theme: String,
    pub modules: Vec<String>,
    pub features: Vec<String>,
    pub evidence: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct FeatureOut {
    pub id: String,
    pub name: String,
    pub description: String,
    pub introduced: String,
    pub intensified: Vec<String>,
    pub changed: Vec<String>,
    pub removed: String,
    pub evidence: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TurningPoint {
    pub id: String,
    pub title: String,
    pub date: String,
    pub before: String,
    pub after: String,
    pub inference: bool,
    pub evidence: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct BurstOut {
    pub id: String,
    pub what: String,
    pub when: String,
    pub why: String,
    pub evidence: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TrendOut {
    pub id: String,
    pub what: String,
    pub direction: String,
    pub why: String,
    pub evidence: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Act {
    pub id: String,
    pub title: String,
    pub phases: Vec<String>,
    pub summary: String,
}

/// The reduce reply.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Interpretation {
    pub purpose: Purpose,
    pub phases: Vec<PhaseOut>,
    pub features: Vec<FeatureOut>,
    pub turning_points: Vec<TurningPoint>,
    pub bursts: Vec<BurstOut>,
    pub trends: Vec<TrendOut>,
    pub narrative_arc: Vec<Act>,
    pub facts: Vec<String>,
    pub inferences: Vec<String>,
    pub caveats: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct AlgorithmPick {
    title: String,
    path: String,
    start_line: usize,
    end_line: usize,
    reason: String,
    summary: String,
}

/// A code passage chosen for on-screen explanation.
#[derive(Clone, Debug)]
pub struct Algorithm {
    pub title: String,
    pub location: Ref,
    pub reason: String,
    pub summary: String,
    /// Commits that touched the file, oldest first, at most 6.
    pub history: Vec<String>,
}

fn commit_line(a: &Analysis, commit: &CommitBrief, filter: &Filter) -> String {
    let subject = truncate_chars(&filter.redact(&commit.subject), 160).replace('\n', " ");
    let mut line = format!(
        "{} {} +{}/-{} [{}] {}",
        a.short(&commit.sha),
        commit.date,
        commit.added,
        commit.deleted,
        commit.modules.join(","),
        subject
    );
    if commit.low_info {
        let _ = write!(line, " (low-info) | files: {}", commit.files.join(", "));
    }
    line
}

/// The commits of each phase, split into at most [`CHUNKS_PER_PHASE`]
/// chunks, sampling evenly when a phase is too large. Returns the chunks
/// and how many commits were left out.
fn phase_chunks(a: &Analysis) -> (Vec<(usize, Vec<&CommitBrief>)>, usize) {
    let mut chunks = Vec::new();
    let mut dropped = 0;
    for (index, phase) in a.phases.iter().enumerate() {
        let mut inside: Vec<&CommitBrief> = a
            .commits
            .iter()
            .filter(|c| (phase.start_bucket..=phase.end_bucket).contains(&c.bucket))
            .collect();
        let cap = MAX_CHUNK_COMMITS * CHUNKS_PER_PHASE;
        if inside.len() > cap {
            dropped += inside.len() - cap;
            let total = inside.len();
            inside = (0..cap).map(|i| inside[i * total / cap]).collect();
        }
        let size = inside.len().div_ceil(CHUNKS_PER_PHASE).max(CHUNK_COMMITS);
        for chunk in inside.chunks(size) {
            chunks.push((index, chunk.to_vec()));
        }
    }
    (chunks, dropped)
}

fn map_requests(
    ctx: &Ctx,
    a: &Analysis,
    filter: &Filter,
) -> Result<(Vec<Request>, Vec<usize>, usize)> {
    let template = Template::load("storyarc-map", ctx.home)?;
    let schema: Value = serde_json::from_str(MAP_SCHEMA).context("storyarc-map schema")?;
    let (chunks, dropped) = phase_chunks(a);
    let mut per_phase: BTreeMap<usize, usize> = BTreeMap::new();
    for (phase, _) in &chunks {
        *per_phase.entry(*phase).or_default() += 1;
    }
    let mut seen: BTreeMap<usize, usize> = BTreeMap::new();
    let mut requests = Vec::new();
    let mut phases = Vec::new();
    for (index, commits) in &chunks {
        let phase = &a.phases[*index];
        let number = seen.entry(*index).or_default();
        *number += 1;
        let change_point = a
            .change_points
            .iter()
            .find(|cp| cp.bucket == phase.start_bucket)
            .map(|cp| {
                format!(
                    "This phase starts at a measured change point ({}): {} → {}.",
                    cp.signals.join(", "),
                    cp.modules_before.join(", "),
                    cp.modules_after.join(", ")
                )
            })
            .unwrap_or_default();
        let lines: Vec<String> = commits.iter().map(|c| commit_line(a, c, filter)).collect();
        let (system, user) = template.render(&[
            ("repo", &a.repo),
            ("phase_id", &phase.id),
            ("start", &phase.start),
            ("end", &phase.end),
            ("chunk", &number.to_string()),
            ("chunks", &per_phase[index].to_string()),
            ("modules", &phase.top_modules.join(", ")),
            ("terms", &phase.top_terms.join(", ")),
            ("change_point", &change_point),
            ("commits", &lines.join("\n")),
        ])?;
        requests.push(Request {
            template: template.id(),
            label: format!("map {} {}/{}", phase.id, number, per_phase[index]),
            system,
            user,
            schema: schema.clone(),
            max_tokens: ctx.config.max_tokens,
        });
        phases.push(*index);
    }
    Ok((requests, phases, dropped))
}

fn is_candidate(path: &str) -> bool {
    let lower = path.to_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");
    CODE_EXTENSIONS.contains(&ext)
        && !["test", "spec", "mock", "fixture", "example", "bench"]
            .iter()
            .any(|word| lower.contains(word))
}

/// The most-worked-on source files at the end of the range, with their
/// numbered text: `(path, line count, numbered text)`.
fn algorithm_candidates(
    repo: &Repo,
    a: &Analysis,
    filter: &Filter,
) -> Result<Vec<(String, usize, String)>> {
    let mut out = Vec::new();
    let mut chars = 0;
    for hotspot in a
        .hotspots
        .iter()
        .filter(|h| h.alive && is_candidate(&h.path) && filter.sendable(&h.path))
    {
        if out.len() == CANDIDATE_FILES || chars > CANDIDATE_CHARS {
            break;
        }
        let Some(text) = repo.show_file(&a.to_sha, &hotspot.path)? else {
            continue;
        };
        let text = filter.redact(&text);
        let count = text.lines().count();
        let mut numbered = String::new();
        for (i, line) in text.lines().take(CANDIDATE_LINES).enumerate() {
            let _ = writeln!(numbered, "{:>4}| {}", i + 1, truncate_chars(line, 200));
        }
        if count > CANDIDATE_LINES {
            let _ = writeln!(
                numbered,
                "     [... {} more lines not shown]",
                count - CANDIDATE_LINES
            );
        }
        chars += numbered.len();
        out.push((hotspot.path.clone(), count.min(CANDIDATE_LINES), numbered));
    }
    Ok(out)
}

fn docs_text(docs: &[analysis::Doc], a: &Analysis) -> String {
    if docs.is_empty() {
        return "(no README or manifest found)".to_string();
    }
    docs.iter()
        .map(|d| {
            format!(
                "### {} [{}@{}]\n\n{}\n",
                d.path,
                d.path,
                a.short(&d.sha),
                d.text
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn algorithms_request(
    ctx: &Ctx,
    a: &Analysis,
    candidates: &[(String, usize, String)],
) -> Result<Request> {
    let template = Template::load("storyarc-algorithms", ctx.home)?;
    let files: String = candidates
        .iter()
        .map(|(path, _, numbered)| format!("=== {path} ===\n{numbered}\n"))
        .collect();
    let (system, user) = template.render(&[
        ("repo", &a.repo),
        ("max_lines", &MAX_ALGORITHM_LINES.to_string()),
        ("purpose", &docs_text(&a.purpose_end, a)),
        ("sha", a.short(&a.to_sha)),
        ("files", &files),
    ])?;
    Ok(Request {
        template: template.id(),
        label: "algorithms".to_string(),
        system,
        user,
        schema: serde_json::from_str(ALGORITHMS_SCHEMA).context("storyarc-algorithms schema")?,
        max_tokens: ctx.config.max_tokens,
    })
}

fn check_algorithms(value: &Value, candidates: &[(String, usize, String)]) -> Vec<String> {
    let picks: Vec<AlgorithmPick> = match serde_json::from_value(value["algorithms"].clone()) {
        Ok(picks) => picks,
        Err(e) => return vec![e.to_string()],
    };
    let mut problems = Vec::new();
    for pick in &picks {
        let Some((_, count, _)) = candidates.iter().find(|(path, _, _)| *path == pick.path) else {
            problems.push(format!(
                "{:?}: path {} is not one of the files shown",
                pick.title, pick.path
            ));
            continue;
        };
        if pick.start_line > pick.end_line || pick.end_line > *count {
            problems.push(format!(
                "{:?}: lines {}-{} are outside the {} numbered lines shown for {}",
                pick.title, pick.start_line, pick.end_line, count, pick.path
            ));
        } else if pick.end_line - pick.start_line + 1 > MAX_ALGORITHM_LINES {
            problems.push(format!(
                "{:?}: {} lines is too long; choose at most {MAX_ALGORITHM_LINES} lines",
                pick.title,
                pick.end_line - pick.start_line + 1
            ));
        }
    }
    problems
}

fn reduce_request(
    ctx: &Ctx,
    a: &Analysis,
    metrics: &str,
    summaries: &str,
    algorithms: &[Algorithm],
) -> Result<Request> {
    let template = Template::load("storyarc-reduce", ctx.home)?;
    let chosen = if algorithms.is_empty() {
        "(none)".to_string()
    } else {
        algorithms
            .iter()
            .map(|g| format!("- {} {}: {}", g.title, g.location, g.summary))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let (system, user) = template.render(&[
        ("repo", &a.repo),
        ("first_date", &a.first_date),
        ("last_date", &a.last_date),
        ("commits", &a.analyzed_commits.to_string()),
        ("metrics", metrics),
        ("purpose_start", &docs_text(&a.purpose_start, a)),
        ("purpose_end", &docs_text(&a.purpose_end, a)),
        ("summaries", summaries),
        ("algorithms", &chosen),
    ])?;
    Ok(Request {
        template: template.id(),
        label: "reduce".to_string(),
        system,
        user,
        schema: serde_json::from_str(REDUCE_SCHEMA).context("storyarc-reduce schema")?,
        max_tokens: ctx.config.max_tokens,
    })
}

fn check_interpretation(repo: &Repo, value: &Value) -> Vec<String> {
    let mut problems = refs::check_value(repo, value);
    let ids: Vec<&str> = value["phases"]
        .as_array()
        .map(|phases| phases.iter().filter_map(|p| p["id"].as_str()).collect())
        .unwrap_or_default();
    for act in value["narrative_arc"].as_array().into_iter().flatten() {
        for phase in act["phases"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if !ids.contains(&phase) {
                problems.push(format!(
                    "narrative_arc {}: phase {phase} is not one of the phases ({})",
                    act["id"].as_str().unwrap_or("?"),
                    ids.join(", ")
                ));
            }
        }
    }
    problems
}

fn evidence(refs: &[String]) -> String {
    refs.join(" ")
}

fn list(out: &mut String, key: &str, value: &str) {
    if !value.trim().is_empty() {
        let _ = writeln!(out, "- {key}: {}", value.trim().replace('\n', " "));
    }
}

/// Render `storyarc.md`.
pub fn render(
    front: &Front,
    interp: &Interpretation,
    algorithms: &[Algorithm],
    metrics: &str,
) -> Result<String> {
    let mut out = format::front_matter(front)?;
    out.push_str(format::EDIT_NOTE);
    out.push_str("\n\n## Purpose\n\n");
    let _ = writeln!(out, "{}\n", interp.purpose.text.trim());
    out.push_str("### Sources\n");
    list(&mut out, "evidence", &evidence(&interp.purpose.evidence));
    list(&mut out, "shift", &interp.purpose.shift);

    out.push_str("\n## Phases\n");
    for p in &interp.phases {
        let _ = writeln!(out, "\n### {}: {} ({} → {})", p.id, p.name, p.start, p.end);
        list(&mut out, "theme", &p.theme);
        list(&mut out, "modules", &p.modules.join(", "));
        list(&mut out, "features", &p.features.join(", "));
        list(&mut out, "evidence", &evidence(&p.evidence));
    }

    out.push_str("\n## Features\n");
    for f in &interp.features {
        let _ = writeln!(out, "\n### {}: {}", f.id, f.name);
        list(&mut out, "description", &f.description);
        list(&mut out, "introduced", &f.introduced);
        f.intensified
            .iter()
            .for_each(|v| list(&mut out, "intensified", v));
        f.changed.iter().for_each(|v| list(&mut out, "changed", v));
        list(&mut out, "removed", &f.removed);
        list(&mut out, "evidence", &evidence(&f.evidence));
    }

    out.push_str("\n## Turning Points\n");
    for t in &interp.turning_points {
        let _ = writeln!(out, "\n### {}: {} ({})", t.id, t.title, t.date);
        list(&mut out, "before", &t.before);
        list(&mut out, "after", &t.after);
        list(
            &mut out,
            "kind",
            if t.inference { "inference" } else { "fact" },
        );
        list(&mut out, "evidence", &evidence(&t.evidence));
    }

    out.push_str("\n## Bursts and Trends\n");
    for b in &interp.bursts {
        let _ = writeln!(
            out,
            "\n### {}: {} ({})",
            b.id,
            b.what,
            b.when.replace(['(', ')'], "")
        );
        list(&mut out, "why", &b.why);
        list(&mut out, "evidence", &evidence(&b.evidence));
    }
    for t in &interp.trends {
        let _ = writeln!(out, "\n### {}: {}", t.id, t.what);
        list(&mut out, "direction", &t.direction);
        list(&mut out, "why", &t.why);
        list(&mut out, "evidence", &evidence(&t.evidence));
    }

    out.push_str("\n## Algorithms\n");
    for (i, g) in algorithms.iter().enumerate() {
        let _ = writeln!(out, "\n### A{}: {}", i + 1, g.title);
        list(&mut out, "location", &g.location.to_string());
        list(&mut out, "reason", &g.reason);
        list(&mut out, "summary", &g.summary);
        list(
            &mut out,
            "history",
            &g.history
                .iter()
                .map(|sha| format!("[{sha}]"))
                .collect::<Vec<_>>()
                .join(" "),
        );
    }

    out.push_str("\n## Narrative Arc\n");
    for act in &interp.narrative_arc {
        let _ = writeln!(out, "\n### {}: {}", act.id, act.title);
        list(&mut out, "phases", &act.phases.join(", "));
        list(&mut out, "summary", &act.summary);
    }

    out.push_str("\n## Confidence and Caveats\n");
    for (title, items) in [
        ("Facts (from git)", &interp.facts),
        ("Inferences", &interp.inferences),
        ("Caveats", &interp.caveats),
    ] {
        let _ = writeln!(out, "\n### {title}");
        for item in items {
            let _ = writeln!(out, "- {}", item.trim().replace('\n', " "));
        }
    }

    out.push_str("\n## Metrics\n\n");
    out.push_str(metrics);
    Ok(out)
}

/// Run the stage. Returns `None` on a dry run.
pub fn run(ctx: &Ctx, repo: &Repo, options: &Options, out: &Path) -> Result<Option<Written>> {
    let filter = Filter::new(&options.exclude, options.redact)?;
    let a = analysis::analyze(
        repo,
        &options.range,
        &filter,
        ctx.config.max_commits,
        ctx.workdir,
    )?;
    progress::info(format!(
        "analysis: {} commits, {} to {}, {} {}s, {} phases, {} change points, {} bursts, {} trends",
        a.analyzed_commits,
        a.first_date,
        a.last_date,
        a.buckets.len(),
        a.bucket.noun(),
        a.phases.len(),
        a.change_points.len(),
        a.bursts.len(),
        a.trends.len()
    ));
    let metrics = filter.redact(&metrics::markdown(&a)).into_owned();
    let runner = Runner::new(ctx.llm, ctx.workdir);

    let (map, map_phases, dropped) = map_requests(ctx, &a, &filter)?;
    let candidates = algorithm_candidates(repo, &a, &filter)?;
    let algorithm_request = if candidates.is_empty() {
        None
    } else {
        Some(algorithms_request(ctx, &a, &candidates)?)
    };
    let mut planned = map.clone();
    planned.extend(algorithm_request.clone());
    // The reduce prompt depends on the map replies; estimate it from the
    // parts already known plus a typical summary per map call.
    let placeholder = "x".repeat(2400 * map.len());
    planned.push(reduce_request(ctx, &a, &metrics, &placeholder, &[])?);
    runner.estimate("storyarc", &planned, 1500);
    if ctx.dry_run {
        progress::info("storyarc: dry run, nothing called or written");
        return Ok(None);
    }

    let replies = runner.call_all(&map, &|_, value| refs::check_value(repo, value))?;
    let mut summaries = String::new();
    for (reply, phase) in replies.iter().zip(&map_phases) {
        let p = &a.phases[*phase];
        let _ = writeln!(
            summaries,
            "## Measured phase {} ({} to {})\n",
            p.id, p.start, p.end
        );
        let _ = writeln!(summaries, "{}\n", serde_json::to_string_pretty(reply)?);
    }

    let mut algorithms = Vec::new();
    if let Some(request) = &algorithm_request {
        let reply = runner.call(request, &|value| check_algorithms(value, &candidates))?;
        let picks: Vec<AlgorithmPick> = serde_json::from_value(reply["algorithms"].clone())?;
        for pick in picks {
            let all = repo.file_history(&a.to_sha, &pick.path)?;
            let keep = all.len().min(6);
            let history = (0..keep)
                .map(|i| {
                    a.short(
                        &all[if keep == 1 {
                            0
                        } else {
                            i * (all.len() - 1) / (keep - 1)
                        }],
                    )
                    .to_string()
                })
                .collect();
            algorithms.push(Algorithm {
                title: pick.title,
                location: Ref {
                    sha: a.short(&a.to_sha).to_string(),
                    path: Some(pick.path),
                    lines: Some((pick.start_line, pick.end_line)),
                },
                reason: pick.reason,
                summary: pick.summary,
                history,
            });
        }
    }

    let reduce = reduce_request(ctx, &a, &metrics, &summaries, &algorithms)?;
    let reply = runner.call(&reduce, &|value| check_interpretation(repo, value))?;
    let mut interp: Interpretation =
        serde_json::from_value(reply).context("reading the reduce reply")?;
    if a.sampled {
        interp.caveats.push(format!(
            "The history was sampled: {} of {} commits were analysed.",
            a.analyzed_commits, a.total_commits
        ));
    }
    if dropped > 0 {
        interp.caveats.push(format!(
            "{dropped} commits in very large phases were left out of the summaries (an even sample was read)."
        ));
    }
    if a.shallow {
        interp
            .caveats
            .push("The repository is a shallow clone: its early history is missing.".to_string());
    }

    let front = Front {
        repo: repo.spec().to_string(),
        range: options.range.clone(),
        first_sha: a.first_sha.clone(),
        to_sha: a.to_sha.clone(),
        bucket: a.bucket,
        exclude: options.exclude.clone(),
        redact: options.redact,
        sampled: a.sampled,
        generated_at: ctx.generated_at.clone(),
        tool_version: TOOL_VERSION.to_string(),
        input_hash: hash_parts([
            a.to_sha.as_str(),
            &serde_json::to_string(&options.range)?,
            filter.key(),
        ]),
        model: runner.model().to_string(),
    };
    let text = render(&front, &interp, &algorithms, &metrics)?;
    // What was just written must be readable by the next stage.
    StoryArc::parse(&text, "generated storyarc")
        .context("internal error: the generated storyarc does not parse")?;
    let written = ctx.write(out, &text, BTreeMap::new())?;
    runner.report("storyarc");
    progress::info(format!("storyarc: wrote {}", written.path().display()));
    Ok(Some(written))
}

/// Dangling refs in a storyarc a person may have edited, as warnings.
pub fn dangling_refs(repo: &Repo, text: &str, what: &str) -> Result<Vec<String>> {
    Ok(refs::check_text(repo, text)?
        .into_iter()
        .map(|problem| format!("{what}: {problem}"))
        .collect())
}
