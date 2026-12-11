//! Deterministic analysis of a commit range: no LLM, same input → same
//! output. The result is cached in the workdir and is the only view of the
//! history the LLM stages and the film's data visuals get.

pub mod detect;
pub mod text;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use anyhow::{Result, bail};
use chrono::{DateTime, Datelike, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::filter::Filter;
use crate::git::{Commit, RangeSpec, Repo};
use crate::workdir::Workdir;
use crate::{hash_parts, progress};

/// Bump when the analysis changes shape, so stale cache entries are ignored.
const ANALYSIS_VERSION: &str = "1";

/// Modules shown individually; the rest are summed as [`OTHER`].
const MAX_MODULES: usize = 12;
pub const OTHER: &str = "(other)";
pub const ROOT: &str = "(root)";

/// First path components that only group things, so the module is the
/// component under them.
const CONTAINERS: &[&str] = &[
    "src",
    "crates",
    "packages",
    "apps",
    "cmd",
    "internal",
    "lib",
    "pkg",
    "services",
    "modules",
    "components",
    "plugins",
];

const MANIFESTS: &[&str] = &[
    "Cargo.toml",
    "package.json",
    "go.mod",
    "pyproject.toml",
    "requirements.txt",
    "setup.py",
    "Gemfile",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "composer.json",
    "mix.exs",
];

const PUBLIC_DEF: &str = r"^[[:space:]]*(pub (async )?(fn|struct|enum|trait|const|type) |export (default )?(async )?(function|class|const|interface|type) |def [a-z]|func [A-Z]|public (static |final |abstract )*(class|interface|enum) )";

/// The width of one time bucket.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bucket {
    Day,
    Week,
    Month,
}

impl Bucket {
    /// Day under 60 days of history, week under 3 years, else month.
    pub fn choose(span_days: i64) -> Bucket {
        match span_days {
            ..60 => Bucket::Day,
            60..1095 => Bucket::Week,
            _ => Bucket::Month,
        }
    }

    /// A monotonically increasing bucket number for a Unix time.
    pub fn index(self, time: i64) -> i64 {
        let day = time.div_euclid(86_400);
        match self {
            Bucket::Day => day,
            // Day 0 (1970-01-01) was a Thursday; +3 starts weeks on Monday.
            Bucket::Week => (day + 3).div_euclid(7),
            Bucket::Month => {
                let date = date_of(time);
                i64::from(date.year()) * 12 + i64::from(date.month0())
            }
        }
    }

    /// The first day of bucket `index`.
    pub fn start(self, index: i64) -> NaiveDate {
        let from_day = |day: i64| date_of(day * 86_400);
        match self {
            Bucket::Day => from_day(index),
            Bucket::Week => from_day(index * 7 - 3),
            Bucket::Month => NaiveDate::from_ymd_opt(
                index.div_euclid(12) as i32,
                index.rem_euclid(12) as u32 + 1,
                1,
            )
            .unwrap_or_default(),
        }
    }

    pub fn noun(self) -> &'static str {
        match self {
            Bucket::Day => "day",
            Bucket::Week => "week",
            Bucket::Month => "month",
        }
    }
}

fn date_of(time: i64) -> NaiveDate {
    DateTime::from_timestamp(time, 0)
        .map(|dt| dt.date_naive())
        .unwrap_or_default()
}

fn iso(time: i64) -> String {
    date_of(time).to_string()
}

/// The module a path belongs to.
pub fn module_of(path: &str) -> String {
    let mut parts = path.split('/');
    let (Some(first), second, third) = (parts.next(), parts.next(), parts.next()) else {
        return ROOT.to_string();
    };
    match (second, third) {
        (None, _) => ROOT.to_string(),
        // `src/parser/x.rs` → `src/parser`; `src/main.rs` → `src`.
        (Some(second), Some(_)) if CONTAINERS.contains(&first) => format!("{first}/{second}"),
        _ => first.to_string(),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommitBrief {
    pub sha: String,
    pub date: String,
    pub author: String,
    pub subject: String,
    /// The message says too little; rely on `files`.
    pub low_info: bool,
    pub bucket: usize,
    pub modules: Vec<String>,
    pub added: u32,
    pub deleted: u32,
    /// Sendable paths, largest change first, at most 6.
    pub files: Vec<String>,
}

impl CommitBrief {
    pub fn short(&self) -> &str {
        &self.sha[..self.sha.len().min(7)]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AuthorStat {
    pub name: String,
    pub commits: usize,
    pub first: String,
    pub last: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChangePoint {
    pub bucket: usize,
    pub date: String,
    pub score: f64,
    pub signals: Vec<String>,
    pub modules_before: Vec<String>,
    pub modules_after: Vec<String>,
    pub rate_before: f64,
    pub rate_after: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Phase {
    pub id: String,
    pub start_bucket: usize,
    /// Inclusive.
    pub end_bucket: usize,
    pub start: String,
    pub end: String,
    pub commits: usize,
    pub top_modules: Vec<String>,
    pub top_terms: Vec<String>,
    pub first_sha: String,
    pub last_sha: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Burst {
    pub module: String,
    pub start: String,
    pub end: String,
    pub peak_z: f64,
    pub peak_share: f64,
    pub lines: u64,
    /// The largest commits of the burst in that module.
    pub commits: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trend {
    pub module: String,
    /// `rising` or `fading`.
    pub direction: String,
    pub z: f64,
    /// Change in share of churn per bucket (Sen's slope).
    pub slope: f64,
    pub share_start: f64,
    pub share_end: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModuleLife {
    pub module: String,
    pub born: String,
    pub born_sha: String,
    /// Set when no file of the module is left at the end of the range.
    pub died: Option<String>,
    pub files_seen: usize,
    pub files_alive: usize,
    pub churn: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rename {
    pub from: String,
    pub to: String,
    pub sha: String,
    pub date: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hotspot {
    pub path: String,
    pub churn: u64,
    pub commits: usize,
    pub alive: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rewrite {
    pub sha: String,
    pub date: String,
    pub subject: String,
    pub added: u32,
    pub deleted: u32,
    pub top_file: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ManifestChange {
    pub sha: String,
    pub date: String,
    pub manifest: String,
    pub added: Vec<String>,
    pub removed: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ApiSurface {
    pub start_sha: String,
    pub public_defs_start: usize,
    pub public_defs_end: usize,
    /// Files whose count of public definitions changed most: path, before, after.
    pub biggest_changes: Vec<(String, usize, usize)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Doc {
    pub path: String,
    pub sha: String,
    pub text: String,
}

/// Everything computed from git.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    pub repo: String,
    pub range: RangeSpec,
    pub first_sha: String,
    pub to_sha: String,
    pub first_date: String,
    pub last_date: String,
    pub total_commits: usize,
    pub analyzed_commits: usize,
    pub sampled: bool,
    pub merges: usize,
    pub shallow: bool,
    pub binary_changes: usize,
    pub lines_added: u64,
    pub lines_deleted: u64,
    pub bucket: Bucket,
    /// First day of each bucket.
    pub buckets: Vec<String>,
    pub commits_per_bucket: Vec<u32>,
    pub authors_per_bucket: Vec<u32>,
    /// Module names, by total churn, with [`OTHER`] last when present.
    pub modules: Vec<String>,
    /// `[module][bucket]` lines added + deleted.
    pub module_churn: Vec<Vec<u64>>,
    /// Extension → churn per bucket, the top 8 extensions.
    pub ext_churn: BTreeMap<String, Vec<u64>>,
    pub authors: Vec<AuthorStat>,
    pub author_count: usize,
    pub change_points: Vec<ChangePoint>,
    pub phases: Vec<Phase>,
    pub bursts: Vec<Burst>,
    pub trends: Vec<Trend>,
    pub conventional_types: BTreeMap<String, u32>,
    pub issue_ref_count: usize,
    pub low_info_share: f64,
    pub lifecycle: Vec<ModuleLife>,
    pub renames: Vec<Rename>,
    pub hotspots: Vec<Hotspot>,
    pub rewrites: Vec<Rewrite>,
    pub manifest_changes: Vec<ManifestChange>,
    pub api: ApiSurface,
    pub purpose_start: Vec<Doc>,
    pub purpose_end: Vec<Doc>,
    /// Characters of a sha needed to tell the range's commits apart (≥ 7).
    pub sha_len: usize,
    pub commits: Vec<CommitBrief>,
}

impl Analysis {
    /// The index of the bucket containing ISO date `date`, clamped.
    pub fn bucket_of_date(&self, date: &str) -> usize {
        self.buckets
            .iter()
            .rposition(|start| start.as_str() <= date)
            .unwrap_or_default()
    }

    /// A sha shortened for refs: 7 characters, or more when two commits
    /// of the range would otherwise look the same.
    pub fn short<'a>(&self, sha: &'a str) -> &'a str {
        &sha[..sha.len().min(self.sha_len.max(7))]
    }

    pub fn total_churn_per_bucket(&self) -> Vec<u64> {
        (0..self.buckets.len())
            .map(|t| self.module_churn.iter().map(|row| row[t]).sum())
            .collect()
    }
}

fn top_modules(
    modules: &[String],
    churn: &[Vec<u64>],
    range: std::ops::Range<usize>,
    top: usize,
) -> Vec<String> {
    let mut sums: Vec<(&String, u64)> = modules
        .iter()
        .zip(churn)
        .map(|(name, row)| (name, row[range.clone()].iter().sum()))
        .filter(|(_, sum)| *sum > 0)
        .collect();
    sums.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    sums.into_iter()
        .take(top)
        .map(|(name, _)| name.clone())
        .collect()
}

fn churn(change: &crate::git::FileChange) -> u64 {
    u64::from(change.added.unwrap_or(0)) + u64::from(change.deleted.unwrap_or(0))
}

/// The pure part of the analysis: everything derivable from the commit
/// list and the set of paths alive at the end of the range.
pub fn compute(
    repo_spec: &str,
    range: &RangeSpec,
    mut commits: Vec<Commit>,
    alive: &HashSet<String>,
    filter: &Filter,
    max_commits: usize,
) -> Result<Analysis> {
    if commits.is_empty() {
        bail!(
            "no commits in the selected range of {repo_spec} (check --from/--to/--since/--until/--path)"
        );
    }
    let total_commits = commits.len();
    let sampled = total_commits > max_commits.max(1);
    if sampled {
        let keep = max_commits.max(1);
        commits = (0..keep)
            .map(|i| commits[i * total_commits / keep].clone())
            .collect();
    }
    for commit in &mut commits {
        commit.files.retain(|f| filter.analyzable(&f.path));
    }
    // Author dates can run backwards (rebases, clock skew); buckets need order.
    commits.sort_by_key(|c| c.time);

    let (first_time, last_time) = (commits[0].time, commits[commits.len() - 1].time);
    let bucket = Bucket::choose((last_time - first_time) / 86_400);
    let base = bucket.index(first_time);
    let n = (bucket.index(last_time) - base + 1) as usize;
    let slot = |time: i64| (bucket.index(time) - base) as usize;
    let buckets: Vec<String> = (0..n as i64)
        .map(|i| bucket.start(base + i).to_string())
        .collect();

    // Module totals decide which modules get their own row.
    let mut module_total: BTreeMap<String, u64> = BTreeMap::new();
    for change in commits.iter().flat_map(|c| &c.files) {
        *module_total.entry(module_of(&change.path)).or_default() += churn(change);
    }
    let mut ranked: Vec<(String, u64)> = module_total.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut modules: Vec<String> = ranked
        .iter()
        .take(MAX_MODULES)
        .map(|(m, _)| m.clone())
        .collect();
    if ranked.len() > MAX_MODULES {
        modules.push(OTHER.to_string());
    }
    let module_index: HashMap<String, usize> = modules
        .iter()
        .enumerate()
        .map(|(i, m)| (m.clone(), i))
        .collect();
    let row_of = |path: &str| -> usize {
        module_index
            .get(&module_of(path))
            .copied()
            .unwrap_or(modules.len() - 1)
    };

    let mut commits_per_bucket = vec![0u32; n];
    let mut author_sets: Vec<BTreeSet<&str>> = vec![BTreeSet::new(); n];
    let mut module_churn = vec![vec![0u64; n]; modules.len()];
    let mut ext_total: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    let mut authors: BTreeMap<&str, (usize, i64, i64)> = BTreeMap::new();
    let mut conventional_types: BTreeMap<String, u32> = BTreeMap::new();
    let mut issue_ref_count = 0;
    let mut low_info = 0usize;
    let mut binary_changes = 0;
    let (mut lines_added, mut lines_deleted) = (0u64, 0u64);
    let mut file_stats: BTreeMap<&str, (u64, usize)> = BTreeMap::new();
    let mut module_life: BTreeMap<String, (i64, String, i64, BTreeSet<&str>, u64)> =
        BTreeMap::new();
    let mut renames = Vec::new();
    let mut rewrites = Vec::new();
    let mut briefs = Vec::with_capacity(commits.len());
    let mut bucket_tokens: Vec<Vec<String>> = vec![Vec::new(); n];

    for commit in &commits {
        let t = slot(commit.time);
        commits_per_bucket[t] += 1;
        author_sets[t].insert(&commit.author);
        let entry = authors
            .entry(&commit.author)
            .or_insert((0, commit.time, commit.time));
        entry.0 += 1;
        entry.2 = commit.time;
        if let Some(kind) = text::conventional_type(&commit.subject) {
            *conventional_types.entry(kind.to_string()).or_default() += 1;
        }
        issue_ref_count += text::issue_refs(&format!("{}\n{}", commit.subject, commit.body)).len();
        let is_low = text::is_low_info(&commit.subject);
        low_info += usize::from(is_low);
        bucket_tokens[t].extend(text::tokenize(&commit.subject));

        let (mut added, mut deleted) = (0u32, 0u32);
        let mut touched: BTreeSet<String> = BTreeSet::new();
        for change in &commit.files {
            let lines = churn(change);
            if change.added.is_none() {
                binary_changes += 1;
            }
            added += change.added.unwrap_or(0);
            deleted += change.deleted.unwrap_or(0);
            module_churn[row_of(&change.path)][t] += lines;
            let module = module_of(&change.path);
            let ext = change
                .path
                .rsplit('/')
                .next()
                .and_then(|name| name.rsplit_once('.'))
                .map(|(_, ext)| ext.to_lowercase())
                .unwrap_or_else(|| "(none)".to_string());
            ext_total.entry(ext).or_insert_with(|| vec![0; n])[t] += lines;
            let stats = file_stats.entry(&change.path).or_default();
            stats.0 += lines;
            stats.1 += 1;
            let life = module_life.entry(module.clone()).or_insert_with(|| {
                (
                    commit.time,
                    commit.sha.clone(),
                    commit.time,
                    BTreeSet::new(),
                    0,
                )
            });
            life.2 = commit.time;
            life.3.insert(&change.path);
            life.4 += lines;
            touched.insert(module);
            if let Some(old) = &change.old_path
                && renames.len() < 20
            {
                renames.push(Rename {
                    from: old.clone(),
                    to: change.path.clone(),
                    sha: commit.sha.clone(),
                    date: iso(commit.time),
                });
            }
        }
        lines_added += u64::from(added);
        lines_deleted += u64::from(deleted);
        let mut by_size: Vec<&crate::git::FileChange> = commit.files.iter().collect();
        by_size.sort_by_key(|c| std::cmp::Reverse(churn(c)));
        if deleted >= 300 {
            rewrites.push(Rewrite {
                sha: commit.sha.clone(),
                date: iso(commit.time),
                subject: commit.subject.clone(),
                added,
                deleted,
                top_file: by_size.first().map(|c| c.path.clone()).unwrap_or_default(),
            });
        }
        briefs.push(CommitBrief {
            sha: commit.sha.clone(),
            date: iso(commit.time),
            author: commit.author.clone(),
            subject: commit.subject.clone(),
            low_info: is_low,
            bucket: t,
            modules: touched.into_iter().collect(),
            added,
            deleted,
            files: by_size.iter().take(6).map(|c| c.path.clone()).collect(),
        });
    }
    rewrites.sort_by_key(|r| std::cmp::Reverse(r.deleted));
    rewrites.truncate(10);
    rewrites.sort_by(|a, b| a.date.cmp(&b.date));

    // Change points over three signals.
    let w = detect::window_for(n);
    let as_f64 = |row: &Vec<u64>| row.iter().map(|&x| x as f64).collect::<Vec<f64>>();
    let module_rows: Vec<Vec<f64>> = module_churn.iter().map(as_f64).collect();
    let rate: Vec<f64> = commits_per_bucket.iter().map(|&c| f64::from(c)).collect();
    let mut term_total: BTreeMap<&str, usize> = BTreeMap::new();
    for token in bucket_tokens.iter().flatten() {
        *term_total.entry(token).or_default() += 1;
    }
    let mut top_terms: Vec<(&str, usize)> = term_total.into_iter().collect();
    top_terms.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let vocab_rows: Vec<Vec<f64>> = top_terms
        .iter()
        .take(40)
        .map(|(term, _)| {
            bucket_tokens
                .iter()
                .map(|tokens| tokens.iter().filter(|t| t == term).count() as f64)
                .collect()
        })
        .collect();
    let found = detect::strongest(
        detect::change_points(
            &[
                (
                    "module mix",
                    detect::divergence_scores(&module_rows, n, w),
                    detect::JSD_FLOOR,
                ),
                (
                    "commit rate",
                    detect::rate_scores(&rate, w),
                    detect::RATE_FLOOR,
                ),
                (
                    "vocabulary",
                    detect::divergence_scores(&vocab_rows, n, w),
                    detect::JSD_FLOOR,
                ),
            ],
            w,
            3.0,
        ),
        7,
    );
    let mean = |range: std::ops::Range<usize>| -> f64 {
        let len = range.len().max(1) as f64;
        rate[range].iter().sum::<f64>() / len
    };
    let change_points: Vec<ChangePoint> = found
        .iter()
        .map(|cp| ChangePoint {
            bucket: cp.index,
            date: buckets[cp.index].clone(),
            score: (cp.score * 10.0).round() / 10.0,
            signals: cp.signals.clone(),
            modules_before: top_modules(&modules, &module_churn, cp.index - w..cp.index, 3),
            modules_after: top_modules(&modules, &module_churn, cp.index..cp.index + w, 3),
            rate_before: (mean(cp.index - w..cp.index) * 10.0).round() / 10.0,
            rate_after: (mean(cp.index..cp.index + w) * 10.0).round() / 10.0,
        })
        .collect();

    // Phases are the segments between change points.
    let mut edges: Vec<usize> = vec![0];
    edges.extend(change_points.iter().map(|cp| cp.bucket));
    edges.push(n);
    let phase_docs: Vec<Vec<String>> = edges
        .windows(2)
        .map(|w| bucket_tokens[w[0]..w[1]].concat())
        .collect();
    let phase_terms = text::tfidf_top(&phase_docs, 6);
    let mut phases = Vec::new();
    for (i, edge) in edges.windows(2).enumerate() {
        let (start, end) = (edge[0], edge[1] - 1);
        let inside: Vec<&CommitBrief> = briefs
            .iter()
            .filter(|c| (start..=end).contains(&c.bucket))
            .collect();
        let (Some(first), Some(last)) = (inside.first(), inside.last()) else {
            continue;
        };
        phases.push(Phase {
            id: format!("P{}", phases.len() + 1),
            start_bucket: start,
            end_bucket: end,
            start: first.date.clone(),
            end: last.date.clone(),
            commits: inside.len(),
            top_modules: top_modules(&modules, &module_churn, start..end + 1, 3),
            top_terms: phase_terms[i].clone(),
            first_sha: first.sha.clone(),
            last_sha: last.sha.clone(),
        });
    }

    // Bursts and trends per module.
    let total: Vec<f64> = (0..n)
        .map(|t| module_rows.iter().map(|r| r[t]).sum())
        .collect();
    let grand_total: f64 = total.iter().sum();
    let mut bursts = Vec::new();
    let mut trends = Vec::new();
    for (i, module) in modules.iter().enumerate() {
        if module == OTHER {
            continue;
        }
        for span in detect::bursts(&module_rows[i], &total, 3.5, 0.15) {
            // A burst is short and matters: a long run is a phase or a
            // trend, and a few lines in a quiet week are noise.
            let lines: u64 = module_churn[i][span.start..=span.end].iter().sum();
            if span.end - span.start + 1 > (n / 8).max(3) || (lines as f64) < 0.02 * grand_total {
                continue;
            }
            let mut inside: Vec<(&Commit, u64)> = commits
                .iter()
                .filter(|c| (span.start..=span.end).contains(&slot(c.time)))
                .map(|c| {
                    let lines = c
                        .files
                        .iter()
                        .filter(|f| &module_of(&f.path) == module)
                        .map(churn)
                        .sum();
                    (c, lines)
                })
                .filter(|(_, lines)| *lines > 0)
                .collect();
            inside.sort_by_key(|(c, lines)| (std::cmp::Reverse(*lines), c.time));
            let end_day = bucket
                .start(base + span.end as i64 + 1)
                .pred_opt()
                .unwrap_or_default();
            bursts.push(Burst {
                module: module.clone(),
                start: buckets[span.start].clone(),
                end: end_day.to_string(),
                peak_z: (span.peak_z * 10.0).round() / 10.0,
                peak_share: (span.peak_share * 100.0).round() / 100.0,
                lines,
                commits: inside.iter().take(3).map(|(c, _)| c.sha.clone()).collect(),
            });
        }
        let shares: Vec<f64> = (0..n)
            .filter(|&t| total[t] > 0.0)
            .map(|t| module_rows[i][t] / total[t])
            .collect();
        if shares.len() >= 6 {
            let (_, z) = detect::mann_kendall(&shares);
            if z.abs() >= 1.96 {
                let third = (shares.len() / 3).max(1);
                let avg = |xs: &[f64]| xs.iter().sum::<f64>() / xs.len() as f64;
                trends.push(Trend {
                    module: module.clone(),
                    direction: if z > 0.0 { "rising" } else { "fading" }.to_string(),
                    z: (z * 100.0).round() / 100.0,
                    slope: (detect::sens_slope(&shares) * 10_000.0).round() / 10_000.0,
                    share_start: (avg(&shares[..third]) * 100.0).round() / 100.0,
                    share_end: (avg(&shares[shares.len() - third..]) * 100.0).round() / 100.0,
                });
            }
        }
    }
    bursts.sort_by(|a, b| a.start.cmp(&b.start).then(a.module.cmp(&b.module)));

    let mut lifecycle: Vec<ModuleLife> = module_life
        .into_iter()
        .map(|(module, (born, born_sha, last, files, churn))| {
            let files_alive = files.iter().filter(|f| alive.contains(**f)).count();
            ModuleLife {
                module,
                born: iso(born),
                born_sha,
                died: (files_alive == 0).then(|| iso(last)),
                files_seen: files.len(),
                files_alive,
                churn,
            }
        })
        .collect();
    lifecycle.sort_by(|a, b| a.born.cmp(&b.born).then(a.module.cmp(&b.module)));

    let mut hotspots: Vec<Hotspot> = file_stats
        .into_iter()
        .map(|(path, (churn, commits))| Hotspot {
            path: path.to_string(),
            churn,
            commits,
            alive: alive.contains(path),
        })
        .collect();
    hotspots.sort_by(|a, b| b.churn.cmp(&a.churn).then(a.path.cmp(&b.path)));
    hotspots.truncate(40);

    let mut ext_ranked: Vec<(String, Vec<u64>)> = ext_total.into_iter().collect();
    ext_ranked.sort_by_key(|(ext, row)| (std::cmp::Reverse(row.iter().sum::<u64>()), ext.clone()));
    let ext_churn: BTreeMap<String, Vec<u64>> = ext_ranked.into_iter().take(8).collect();

    let author_count = authors.len();
    let mut author_stats: Vec<AuthorStat> = authors
        .into_iter()
        .map(|(name, (count, first, last))| AuthorStat {
            name: name.to_string(),
            commits: count,
            first: iso(first),
            last: iso(last),
        })
        .collect();
    author_stats.sort_by(|a, b| b.commits.cmp(&a.commits).then(a.name.cmp(&b.name)));
    author_stats.truncate(10);

    Ok(Analysis {
        repo: repo_spec.to_string(),
        range: range.clone(),
        first_sha: commits[0].sha.clone(),
        to_sha: commits[commits.len() - 1].sha.clone(),
        first_date: iso(first_time),
        last_date: iso(last_time),
        total_commits,
        analyzed_commits: commits.len(),
        sampled,
        merges: 0,
        shallow: false,
        binary_changes,
        lines_added,
        lines_deleted,
        bucket,
        buckets,
        commits_per_bucket,
        authors_per_bucket: author_sets.iter().map(|s| s.len() as u32).collect(),
        modules,
        module_churn,
        ext_churn,
        authors: author_stats,
        author_count,
        change_points,
        phases,
        bursts,
        trends,
        conventional_types,
        issue_ref_count,
        low_info_share: low_info as f64 / commits.len() as f64,
        lifecycle,
        renames,
        hotspots,
        rewrites,
        manifest_changes: Vec::new(),
        api: ApiSurface::default(),
        purpose_start: Vec::new(),
        purpose_end: Vec::new(),
        sha_len: unique_prefix_len(briefs.iter().map(|c| c.sha.as_str())),
        commits: briefs,
    })
}

/// The shortest prefix length (at least 7) at which all `shas` differ.
fn unique_prefix_len<'a>(shas: impl Iterator<Item = &'a str>) -> usize {
    let mut sorted: Vec<&str> = shas.collect();
    sorted.sort_unstable();
    sorted
        .windows(2)
        .map(|pair| {
            pair[0]
                .bytes()
                .zip(pair[1].bytes())
                .take_while(|(a, b)| a == b)
                .count()
                + 1
        })
        .max()
        .unwrap_or(7)
        .max(7)
}

pub(crate) fn truncate_chars(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}\n[... truncated]", &text[..at]),
        None => text.to_string(),
    }
}

/// README, top-level docs and manifests at `rev`, for inferring purpose.
fn purpose_docs(repo: &Repo, rev: &str, filter: &Filter) -> Result<Vec<Doc>> {
    let files = repo.ls_files(rev)?;
    let mut docs = Vec::new();
    for path in &files {
        let lower = path.to_lowercase();
        let limit = if lower.starts_with("readme") && !path.contains('/') {
            6000
        } else if matches!(
            lower.as_str(),
            "docs/index.md" | "docs/readme.md" | "doc/index.md"
        ) {
            3000
        } else if MANIFESTS.contains(&path.as_str()) {
            1200
        } else {
            continue;
        };
        if !filter.sendable(path) {
            continue;
        }
        if let Some(text) = repo.show_file(rev, path)? {
            docs.push(Doc {
                path: path.clone(),
                sha: rev.to_string(),
                text: truncate_chars(filter.redact(&text).trim(), limit),
            });
        }
    }
    Ok(docs)
}

fn manifest_changes(
    repo: &Repo,
    commits: &[Commit],
    filter: &Filter,
) -> Result<Vec<ManifestChange>> {
    let mut touching: Vec<(&Commit, &str)> = commits
        .iter()
        .flat_map(|c| c.files.iter().map(move |f| (c, f.path.as_str())))
        .filter(|(_, path)| {
            let name = path.rsplit('/').next().unwrap_or(path);
            (MANIFESTS.contains(&name) || name.starts_with("requirements")) && filter.sendable(path)
        })
        .collect();
    // The earliest and the latest changes say most about direction.
    if touching.len() > 30 {
        let tail = touching.split_off(touching.len() - 15);
        touching.truncate(15);
        touching.extend(tail);
    }
    let mut out = Vec::new();
    for (commit, path) in touching {
        let diff = repo.git(&[
            "show",
            "--format=",
            "-U0",
            "--no-color",
            &commit.sha,
            "--",
            path,
        ])?;
        let pick = |sign: char| -> Vec<String> {
            diff.lines()
                .filter(|l| l.starts_with(sign) && !l.starts_with("+++") && !l.starts_with("---"))
                .map(|l| l[1..].trim().to_string())
                .filter(|l| !l.is_empty())
                .take(6)
                .map(|l| filter.redact(&truncate_chars(&l, 100)).into_owned())
                .collect()
        };
        let (added, removed) = (pick('+'), pick('-'));
        if added.is_empty() && removed.is_empty() {
            continue;
        }
        out.push(ManifestChange {
            sha: commit.sha.clone(),
            date: iso(commit.time),
            manifest: path.to_string(),
            added,
            removed,
        });
    }
    Ok(out)
}

fn api_surface(
    repo: &Repo,
    start: &str,
    end: &str,
    range: &RangeSpec,
    filter: &Filter,
) -> Result<ApiSurface> {
    let count = |rev: &str| -> Result<BTreeMap<String, usize>> {
        Ok(repo
            .grep_count(rev, PUBLIC_DEF, &range.paths)?
            .into_iter()
            .filter(|(path, _)| filter.analyzable(path))
            .collect())
    };
    let (before, after) = (count(start)?, count(end)?);
    let paths: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    let mut changes: Vec<(String, usize, usize)> = paths
        .into_iter()
        .map(|p| {
            (
                p.clone(),
                before.get(p).copied().unwrap_or(0),
                after.get(p).copied().unwrap_or(0),
            )
        })
        .filter(|(_, b, a)| a != b)
        .collect();
    changes.sort_by_key(|(path, b, a)| (std::cmp::Reverse(a.abs_diff(*b)), path.clone()));
    changes.truncate(8);
    Ok(ApiSurface {
        start_sha: start.to_string(),
        public_defs_start: before.values().sum(),
        public_defs_end: after.values().sum(),
        biggest_changes: changes,
    })
}

/// Analyse `range` of `repo`, reusing the cached result when the range
/// still ends at the same commit and the options are unchanged.
pub fn analyze(
    repo: &Repo,
    range: &RangeSpec,
    filter: &Filter,
    max_commits: usize,
    workdir: &Workdir,
) -> Result<Analysis> {
    let to = repo.range_end(range)?;
    let key = hash_parts([
        ANALYSIS_VERSION,
        repo.spec(),
        &to,
        &serde_json::to_string(range)?,
        filter.key(),
        &max_commits.to_string(),
    ]);
    if let Some(hit) = workdir.cache_get::<Analysis>("git", &key) {
        progress::verbose(format!(
            "analysis: cache hit ({} commits)",
            hit.analyzed_commits
        ));
        return Ok(hit);
    }
    progress::info("analysis: reading git history...");
    let commits = repo.log(range)?;
    let alive: HashSet<String> = repo.ls_files(&to)?.into_iter().collect();
    let mut analysis = compute(
        repo.spec(),
        range,
        commits.clone(),
        &alive,
        filter,
        max_commits,
    )?;
    analysis.merges = repo.merge_count(range)?;
    analysis.shallow = repo.is_shallow();
    if analysis.shallow {
        progress::warn("this is a shallow clone: history before the shallow boundary is missing");
    }
    if analysis.sampled {
        progress::warn(format!(
            "{} commits is more than --max-commits {}: analysing an even sample of {}",
            analysis.total_commits, max_commits, analysis.analyzed_commits
        ));
    }
    analysis.manifest_changes = manifest_changes(repo, &commits, filter)?;
    // The purpose "at the start" is read where a README first exists.
    let start_doc_sha = commits
        .iter()
        .find(|c| {
            c.files
                .iter()
                .any(|f| f.path.to_lowercase().starts_with("readme"))
        })
        .map_or(analysis.first_sha.clone(), |c| c.sha.clone());
    analysis.purpose_start = purpose_docs(repo, &start_doc_sha, filter)?;
    analysis.purpose_end = purpose_docs(repo, &to, filter)?;
    analysis.api = api_surface(repo, &analysis.first_sha, &to, range, filter)?;
    analysis.to_sha = to;
    workdir.cache_put("git", &key, &analysis)?;
    Ok(analysis)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::FileChange;

    const DAY: i64 = 86_400;

    fn commit(i: usize, time: i64, subject: &str, files: &[(&str, u32, u32)]) -> Commit {
        Commit {
            sha: format!("{i:040x}"),
            parents: vec![],
            author: if i.is_multiple_of(3) { "ann" } else { "bob" }.to_string(),
            email: "x@example.com".to_string(),
            time,
            subject: subject.to_string(),
            body: String::new(),
            files: files
                .iter()
                .map(|(path, added, deleted)| FileChange {
                    path: path.to_string(),
                    old_path: None,
                    added: Some(*added),
                    deleted: Some(*deleted),
                })
                .collect(),
        }
    }

    /// 40 weeks: weeks 0-19 work on the parser, weeks 20-39 on the server,
    /// with one week (30) of intense work on docs.
    fn synthetic() -> Vec<Commit> {
        let start = 1_700_000_000;
        let mut commits = Vec::new();
        for week in 0..40usize {
            let time = start + week as i64 * 7 * DAY;
            if week < 20 {
                commits.push(commit(
                    commits.len(),
                    time,
                    "parser: handle tokens",
                    &[("src/parser/lex.rs", 40, 5)],
                ));
                commits.push(commit(
                    commits.len(),
                    time + DAY,
                    "parser: grammar rules",
                    &[
                        ("src/parser/grammar.rs", 30, 10),
                        ("src/server/mod.rs", 3, 0),
                    ],
                ));
            } else {
                commits.push(commit(
                    commits.len(),
                    time,
                    "server: add route handler",
                    &[("src/server/routes.rs", 45, 5)],
                ));
                commits.push(commit(
                    commits.len(),
                    time + DAY,
                    "server: request middleware",
                    &[("src/server/mw.rs", 35, 5), ("src/parser/lex.rs", 2, 1)],
                ));
            }
            commits.push(commit(
                commits.len(),
                time + 2 * DAY,
                "docs: note",
                &[("docs/guide.md", 2, 0)],
            ));
            if week == 30 {
                commits.push(commit(
                    commits.len(),
                    time + 3 * DAY,
                    "docs: rewrite the whole guide",
                    &[("docs/guide.md", 900, 400)],
                ));
            }
        }
        commits
    }

    fn analysis() -> Analysis {
        let alive: HashSet<String> = [
            "src/server/routes.rs",
            "src/server/mw.rs",
            "src/server/mod.rs",
            "docs/guide.md",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let filter = Filter::new(&[], false).unwrap();
        compute(
            "synthetic",
            &RangeSpec::default(),
            synthetic(),
            &alive,
            &filter,
            20_000,
        )
        .unwrap()
    }

    #[test]
    fn modules() {
        assert_eq!(module_of("README.md"), ROOT);
        assert_eq!(module_of("src/main.rs"), "src");
        assert_eq!(module_of("src/parser/lex.rs"), "src/parser");
        assert_eq!(module_of("docs/a/b.md"), "docs");
        assert_eq!(module_of("crates/core/src/lib.rs"), "crates/core");
    }

    #[test]
    fn buckets_are_contiguous_and_ordered() {
        for bucket in [Bucket::Day, Bucket::Week, Bucket::Month] {
            let mut previous = bucket.index(1_600_000_000);
            for day in 1..800 {
                let index = bucket.index(1_600_000_000 + day * DAY);
                assert!(
                    index == previous || index == previous + 1,
                    "{bucket:?} jumped at day {day}"
                );
                previous = index;
            }
        }
        // 2023-11-14 is a Tuesday; its week starts Monday 2023-11-13.
        let week = Bucket::Week.index(1_700_000_000);
        assert_eq!(Bucket::Week.start(week).to_string(), "2023-11-13");
        assert_eq!(
            Bucket::Month
                .start(Bucket::Month.index(1_700_000_000))
                .to_string(),
            "2023-11-01"
        );
        assert_eq!(Bucket::choose(10), Bucket::Day);
        assert_eq!(Bucket::choose(400), Bucket::Week);
        assert_eq!(Bucket::choose(2000), Bucket::Month);
    }

    #[test]
    fn finds_the_pivot_from_parser_to_server() {
        let a = analysis();
        assert_eq!(a.bucket, Bucket::Week);
        assert_eq!(a.buckets.len(), 40);
        let pivot = a
            .change_points
            .iter()
            .find(|cp| cp.signals.iter().any(|s| s == "module mix"))
            .unwrap_or_else(|| panic!("no module-mix change point: {:?}", a.change_points));
        assert_eq!(pivot.bucket, 20);
        assert_eq!(pivot.modules_before[0], "src/parser");
        assert_eq!(pivot.modules_after[0], "src/server");
        assert!(a.phases.len() >= 2);
        assert_eq!(a.phases[0].top_modules[0], "src/parser");
        assert!(a.phases[0].top_terms.contains(&"parser".to_string()));
        assert_eq!(a.phases.last().unwrap().top_modules[0], "src/server");
    }

    #[test]
    fn finds_the_docs_burst() {
        let a = analysis();
        let burst = a
            .bursts
            .iter()
            .find(|b| b.module == "docs")
            .expect("docs burst");
        assert_eq!(burst.start, a.buckets[30]);
        assert!(burst.lines >= 1300);
        assert_eq!(burst.commits.len(), 2);
        assert!(a.rewrites.iter().any(|r| r.top_file == "docs/guide.md"));
    }

    #[test]
    fn finds_rising_and_fading_modules() {
        let a = analysis();
        let direction = |module: &str| {
            a.trends
                .iter()
                .find(|t| t.module == module)
                .map(|t| t.direction.as_str())
        };
        assert_eq!(direction("src/server"), Some("rising"));
        assert_eq!(direction("src/parser"), Some("fading"));
    }

    #[test]
    fn lifecycle_marks_dead_modules() {
        let a = analysis();
        let parser = a
            .lifecycle
            .iter()
            .find(|m| m.module == "src/parser")
            .unwrap();
        assert!(parser.died.is_some(), "no parser file is alive at the end");
        let server = a
            .lifecycle
            .iter()
            .find(|m| m.module == "src/server")
            .unwrap();
        assert_eq!(server.died, None);
    }

    #[test]
    fn empty_range_is_an_error() {
        let filter = Filter::new(&[], false).unwrap();
        let err = compute(
            "r",
            &RangeSpec::default(),
            vec![],
            &HashSet::new(),
            &filter,
            10,
        )
        .unwrap_err();
        assert!(err.to_string().contains("no commits"));
    }

    #[test]
    fn sampling_is_reported() {
        let filter = Filter::new(&[], false).unwrap();
        let a = compute(
            "r",
            &RangeSpec::default(),
            synthetic(),
            &HashSet::new(),
            &filter,
            50,
        )
        .unwrap();
        assert!(a.sampled);
        assert_eq!(a.analyzed_commits, 50);
        assert_eq!(a.total_commits, 121);
    }

    #[test]
    fn vendored_files_do_not_count() {
        let filter = Filter::new(&[], false).unwrap();
        let commits = vec![
            commit(
                0,
                1_700_000_000,
                "add code",
                &[("src/a.rs", 10, 0), ("vendor/big/x.go", 9000, 0)],
            ),
            commit(1, 1_700_086_400, "more", &[("src/a.rs", 5, 1)]),
        ];
        let a = compute(
            "r",
            &RangeSpec::default(),
            commits,
            &HashSet::new(),
            &filter,
            100,
        )
        .unwrap();
        assert_eq!(a.lines_added, 15);
        assert!(!a.modules.contains(&"vendor".to_string()));
    }
}
