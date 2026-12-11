//! The measured facts as markdown: the `## Metrics` section of
//! `storyarc.md`, and the same text the reduce prompt is given.

use std::fmt::Write;

use crate::analysis::Analysis;

fn table(out: &mut String, header: &[&str], rows: Vec<Vec<String>>) {
    if rows.is_empty() {
        out.push_str("(none)\n\n");
        return;
    }
    let _ = writeln!(out, "| {} |", header.join(" | "));
    let _ = writeln!(
        out,
        "|{}|",
        header.iter().map(|_| "---").collect::<Vec<_>>().join("|")
    );
    for row in rows {
        let cells: Vec<String> = row
            .iter()
            .map(|c| c.replace('|', "\\|").replace('\n', " "))
            .collect();
        let _ = writeln!(out, "| {} |", cells.join(" | "));
    }
    out.push('\n');
}

fn percent(share: f64) -> String {
    format!("{:.0}%", share * 100.0)
}

/// Render every measured fact. Commit refs use the `[sha]` form so they
/// are checked like any other evidence.
pub fn markdown(a: &Analysis) -> String {
    let r = |sha: &str| format!("[{}]", a.short(sha));
    let mut out = String::new();

    out.push_str("### Overview\n\n");
    let types = if a.conventional_types.is_empty() {
        "none".to_string()
    } else {
        a.conventional_types
            .iter()
            .map(|(k, v)| format!("{k} {v}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let overview = vec![
        (
            "Range",
            format!(
                "{} to {} ({} to {})",
                a.first_date,
                a.last_date,
                r(&a.first_sha),
                r(&a.to_sha)
            ),
        ),
        (
            "Commits",
            if a.sampled {
                format!(
                    "{} analysed, an even sample of {}",
                    a.analyzed_commits, a.total_commits
                )
            } else {
                a.analyzed_commits.to_string()
            },
        ),
        ("Merge commits (not analysed)", a.merges.to_string()),
        ("Authors", a.author_count.to_string()),
        (
            "Lines",
            format!("+{} / -{}", a.lines_added, a.lines_deleted),
        ),
        ("Binary file changes", a.binary_changes.to_string()),
        ("Time bucket", a.bucket.noun().to_string()),
        (
            "Shallow clone",
            if a.shallow {
                "yes: early history is missing"
            } else {
                "no"
            }
            .to_string(),
        ),
        ("Low-information commit messages", percent(a.low_info_share)),
        ("Conventional-commit types", types),
        (
            "Issue/PR references in messages",
            a.issue_ref_count.to_string(),
        ),
        (
            "Public definitions",
            format!(
                "{} at {} → {} at the end",
                a.api.public_defs_start,
                r(&a.api.start_sha),
                a.api.public_defs_end
            ),
        ),
    ];
    table(
        &mut out,
        &["Metric", "Value"],
        overview
            .into_iter()
            .map(|(k, v)| vec![k.to_string(), v])
            .collect(),
    );

    let _ = writeln!(
        out,
        "Commits per {}, from {}: {}\n",
        a.bucket.noun(),
        a.buckets.first().map_or("", String::as_str),
        a.commits_per_bucket
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    );

    out.push_str("### Measured phases\n\n");
    table(
        &mut out,
        &[
            "Id",
            "Start",
            "End",
            "Commits",
            "Top modules",
            "Distinctive terms",
            "First",
            "Last",
        ],
        a.phases
            .iter()
            .map(|p| {
                vec![
                    p.id.clone(),
                    p.start.clone(),
                    p.end.clone(),
                    p.commits.to_string(),
                    p.top_modules.join(", "),
                    p.top_terms.join(", "),
                    r(&p.first_sha),
                    r(&p.last_sha),
                ]
            })
            .collect(),
    );

    out.push_str("### Change points\n\nA boundary where the mix of modules, the commit rate or the vocabulary of commit messages differs sharply between the periods before and after it. Score is in multiples of a typical boundary.\n\n");
    table(
        &mut out,
        &[
            "Date",
            "Score",
            "Signals",
            "Modules before",
            "Modules after",
            "Commits/bucket before → after",
        ],
        a.change_points
            .iter()
            .map(|c| {
                vec![
                    c.date.clone(),
                    format!("{:.1}", c.score),
                    c.signals.join(", "),
                    c.modules_before.join(", "),
                    c.modules_after.join(", "),
                    format!("{:.1} → {:.1}", c.rate_before, c.rate_after),
                ]
            })
            .collect(),
    );

    out.push_str("### Bursts\n\nShort periods where one module took far more work than is normal for it (robust z-score ≥ 3.5 and ≥ 15% of all changed lines).\n\n");
    table(
        &mut out,
        &[
            "Module",
            "Start",
            "End",
            "Lines",
            "Peak share",
            "Peak z",
            "Largest commits",
        ],
        a.bursts
            .iter()
            .map(|b| {
                vec![
                    b.module.clone(),
                    b.start.clone(),
                    b.end.clone(),
                    b.lines.to_string(),
                    percent(b.peak_share),
                    format!("{:.1}", b.peak_z),
                    b.commits.iter().map(|s| r(s)).collect::<Vec<_>>().join(" "),
                ]
            })
            .collect(),
    );

    out.push_str("### Trends\n\nModules whose share of all changed lines rises or falls steadily (Mann-Kendall, |Z| ≥ 1.96).\n\n");
    table(
        &mut out,
        &["Module", "Direction", "Share early → late", "Z"],
        a.trends
            .iter()
            .map(|t| {
                vec![
                    t.module.clone(),
                    t.direction.clone(),
                    format!("{} → {}", percent(t.share_start), percent(t.share_end)),
                    format!("{:.2}", t.z),
                ]
            })
            .collect(),
    );

    out.push_str("### Modules\n\n");
    table(
        &mut out,
        &[
            "Module",
            "Born",
            "First commit",
            "Died",
            "Files alive / seen",
            "Lines changed",
        ],
        a.lifecycle
            .iter()
            .map(|m| {
                vec![
                    m.module.clone(),
                    m.born.clone(),
                    r(&m.born_sha),
                    m.died.clone().unwrap_or_else(|| "-".to_string()),
                    format!("{} / {}", m.files_alive, m.files_seen),
                    m.churn.to_string(),
                ]
            })
            .collect(),
    );

    out.push_str("### Hotspots\n\n");
    table(
        &mut out,
        &["File", "Lines changed", "Commits", "At the end"],
        a.hotspots
            .iter()
            .take(12)
            .map(|h| {
                vec![
                    h.path.clone(),
                    h.churn.to_string(),
                    h.commits.to_string(),
                    if h.alive { "present" } else { "deleted" }.to_string(),
                ]
            })
            .collect(),
    );

    out.push_str("### Large deletions and rewrites\n\n");
    table(
        &mut out,
        &["Commit", "Date", "Lines", "Largest file", "Subject"],
        a.rewrites
            .iter()
            .map(|w| {
                vec![
                    r(&w.sha),
                    w.date.clone(),
                    format!("+{} / -{}", w.added, w.deleted),
                    w.top_file.clone(),
                    w.subject.clone(),
                ]
            })
            .collect(),
    );

    out.push_str("### Manifest changes\n\n");
    table(
        &mut out,
        &["Commit", "Date", "Manifest", "Added", "Removed"],
        a.manifest_changes
            .iter()
            .map(|m| {
                vec![
                    r(&m.sha),
                    m.date.clone(),
                    m.manifest.clone(),
                    m.added.join("; "),
                    m.removed.join("; "),
                ]
            })
            .collect(),
    );

    out.push_str("### Renames\n\n");
    table(
        &mut out,
        &["Commit", "Date", "From", "To"],
        a.renames
            .iter()
            .map(|n| vec![r(&n.sha), n.date.clone(), n.from.clone(), n.to.clone()])
            .collect(),
    );

    out.push_str("### Public API surface\n\n");
    table(
        &mut out,
        &["File", "Public definitions at the start", "At the end"],
        a.api
            .biggest_changes
            .iter()
            .map(|(path, before, after)| vec![path.clone(), before.to_string(), after.to_string()])
            .collect(),
    );

    out.push_str("### File types\n\n");
    let mut exts: Vec<(&String, u64)> = a
        .ext_churn
        .iter()
        .map(|(ext, row)| (ext, row.iter().sum()))
        .collect();
    exts.sort_by(|x, y| y.1.cmp(&x.1).then(x.0.cmp(y.0)));
    let half = a.buckets.len() / 2;
    table(
        &mut out,
        &["Extension", "Lines changed", "First half", "Second half"],
        exts.iter()
            .map(|(ext, total)| {
                let row = &a.ext_churn[*ext];
                vec![
                    (*ext).clone(),
                    total.to_string(),
                    row[..half].iter().sum::<u64>().to_string(),
                    row[half..].iter().sum::<u64>().to_string(),
                ]
            })
            .collect(),
    );

    out.push_str("### Authors\n\n");
    table(
        &mut out,
        &["Author", "Commits", "First", "Last"],
        a.authors
            .iter()
            .map(|s| {
                vec![
                    s.name.clone(),
                    s.commits.to_string(),
                    s.first.clone(),
                    s.last.clone(),
                ]
            })
            .collect(),
    );
    out
}
