//! Code on screen: a file at a commit, an animated diff, a function
//! changing across commits, and an algorithm explained step by step.

use anyhow::{Context as _, Result, bail};
use git_movie_core::storyboard::model::{
    AlgorithmExplainer, CodeMorph as MorphParams, CodeView as ViewParams, DiffView as DiffParams,
};

use super::{Area, CONTENT, Context, Draw, Theme};
use crate::canvas::{Canvas, Face, Rgba, measure, progress, wrap};
use crate::code::{self, DiffKind, Line};

const CODE_SIZE: f32 = 30.0;
const HEADER: f32 = 64.0;

/// One row of a code panel.
struct Row<'a> {
    number: Option<usize>,
    spans: &'a Line,
    alpha: f32,
    /// Background bar behind the row.
    tint: Option<Rgba>,
    /// A `+` or `-` in the gutter.
    sign: Option<char>,
}

fn line_height(size: f32) -> f32 {
    size * 1.42
}

/// How many rows fit in `area` under the header.
fn rows_that_fit(area: Area, size: f32) -> usize {
    ((area.h - HEADER - 24.0) / line_height(size))
        .floor()
        .max(1.0) as usize
}

/// Draw a panel with a header and `rows`, scrolled by `scroll` rows. Rows
/// outside the panel are skipped; rows at its edges fade.
fn draw_panel(
    canvas: &mut Canvas,
    theme: &Theme,
    area: Area,
    header: (&str, &str),
    size: f32,
    rows: &[Row],
    scroll: f32,
) {
    let (title, detail) = header;
    canvas.round_rect(area.x, area.y, area.w, area.h, 18.0, theme.panel);
    canvas.text(
        area.x + 28.0,
        area.y + 43.0,
        title,
        28.0,
        Face::MonoBold,
        theme.fg,
    );
    canvas.text_right(
        area.x + area.w - 28.0,
        area.y + 43.0,
        detail,
        26.0,
        Face::Mono,
        theme.muted,
    );
    canvas.rect(area.x, area.y + HEADER - 2.0, area.w, 2.0, theme.bg);

    let height = line_height(size);
    let visible = rows_that_fit(area, size) as f32;
    let char_width = measure("m", size, Face::Mono);
    let gutter = char_width * 7.5;
    let max_chars = ((area.w - gutter - 40.0) / char_width).floor().max(8.0) as usize;
    for (i, row) in rows.iter().enumerate() {
        let position = i as f32 - scroll;
        if position <= -1.0 || position >= visible {
            continue;
        }
        // Fade rows that are sliding in or out at the top and bottom.
        let edge = (position + 1.0).min(visible - position).clamp(0.0, 1.0);
        let alpha = row.alpha * edge;
        let top = area.y + HEADER + 12.0 + position * height;
        let baseline = top + size * 1.02;
        if let Some(tint) = row.tint {
            canvas.rect(area.x + 6.0, top, area.w - 12.0, height, tint.alpha(alpha));
        }
        if let Some(number) = row.number {
            canvas.text_right(
                area.x + gutter - char_width * 2.8,
                baseline,
                &number.to_string(),
                size * 0.86,
                Face::Mono,
                theme.muted.alpha(alpha * 0.8),
            );
        }
        if let Some(sign) = row.sign {
            let color = if sign == '+' { theme.add } else { theme.del };
            canvas.text(
                area.x + gutter - char_width * 1.9,
                baseline,
                &sign.to_string(),
                size,
                Face::MonoBold,
                color.alpha(alpha),
            );
        }
        let mut x = area.x + gutter;
        let mut used = 0usize;
        for span in row.spans {
            let room = max_chars.saturating_sub(used);
            if room == 0 {
                break;
            }
            let count = span.text.chars().count();
            if count > room {
                let cut: String = span.text.chars().take(room.saturating_sub(1)).collect();
                x += canvas.text(x, baseline, &cut, size, Face::Mono, span.color.alpha(alpha));
                canvas.text(x, baseline, "…", size, Face::Mono, theme.muted.alpha(alpha));
                break;
            }
            x += canvas.text(
                x,
                baseline,
                &span.text,
                size,
                Face::Mono,
                span.color.alpha(alpha),
            );
            used += count;
        }
    }
}

/// Scroll position for `total` rows in a window of `visible`: hold at the
/// top, glide, hold at the bottom.
fn scroll_for(total: usize, visible: usize, t: f64, duration: f64) -> f32 {
    if total <= visible {
        return 0.0;
    }
    let hold = (duration * 0.18).min(2.0);
    progress(t, hold, (duration - 2.0 * hold).max(0.5)) * (total - visible) as f32
}

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

/// The text of `path` at `commit`, or an error that says what is missing.
fn file_text(context: &Context, commit: &str, path: &str) -> Result<String> {
    context.repo.show_file(commit, path)?.with_context(|| {
        format!("{path} does not exist at {commit} (or is binary or too large to show)")
    })
}

/// Lines `first..=last` of a highlighted file, with their numbers.
fn slice(lines: Vec<Line>, range: Option<(usize, usize)>) -> Vec<(usize, Line)> {
    let (first, last) = range.unwrap_or((1, lines.len().max(1)));
    lines
        .into_iter()
        .enumerate()
        .map(|(i, line)| (i + 1, line))
        .filter(|(number, _)| (first..=last).contains(number))
        .collect()
}

pub struct CodeView {
    title: String,
    detail: String,
    lines: Vec<(usize, Line)>,
    highlight: Vec<(usize, usize)>,
    annotations: Vec<(usize, String)>,
}

impl CodeView {
    pub fn new(params: &ViewParams, context: &Context) -> Result<Self> {
        let text = file_text(context, &params.commit, &params.path)?;
        let lines = code::highlight(
            &text,
            &params.path,
            &context.theme.syntax_theme,
            context.theme.fg,
        );
        Ok(Self {
            title: params.path.clone(),
            detail: format!("at {}", short(&params.commit)),
            lines: slice(lines, params.lines),
            highlight: params.highlight.clone(),
            annotations: params
                .annotations
                .iter()
                .map(|a| (a.line, a.text.clone()))
                .collect(),
        })
    }
}

impl Draw for CodeView {
    fn draw(&self, canvas: &mut Canvas, theme: &Theme, t: f64, duration: f64) {
        // Annotations take a column on the right when there are any.
        let notes = !self.annotations.is_empty();
        let area = Area {
            w: if notes { CONTENT.w - 480.0 } else { CONTENT.w },
            ..CONTENT
        };
        let visible = rows_that_fit(area, CODE_SIZE).min(theme.code_max_lines);
        let area = Area {
            h: HEADER + 24.0 + visible as f32 * line_height(CODE_SIZE),
            ..area
        };
        let scroll = scroll_for(self.lines.len(), visible, t, duration);
        let lit = progress(t, 0.8, 0.6);
        let rows: Vec<Row> = self
            .lines
            .iter()
            .enumerate()
            .map(|(i, (number, spans))| {
                let highlighted = self
                    .highlight
                    .iter()
                    .any(|(a, b)| (a..=b).contains(&number));
                Row {
                    number: Some(*number),
                    spans,
                    // Lines arrive top-down in the first half second.
                    alpha: progress(t, 0.02 * i as f64, 0.35),
                    tint: highlighted.then(|| theme.accent.alpha(0.2 * lit)),
                    sign: None,
                }
            })
            .collect();
        draw_panel(
            canvas,
            theme,
            area,
            (&self.title, &self.detail),
            CODE_SIZE,
            &rows,
            scroll,
        );

        let count = self.annotations.len().max(1);
        let spread = (duration * 0.5).clamp(0.5, 6.0);
        let mut y = area.y + HEADER + 30.0;
        for (i, (line, text)) in self.annotations.iter().enumerate() {
            let appear = progress(t, 1.0 + spread * i as f64 / count as f64, 0.5);
            let x = area.x + area.w + 30.0;
            let wrapped = wrap(text, 30.0, Face::Ui, 400.0);
            let height = 54.0 + wrapped.len().min(4) as f32 * 40.0;
            canvas.round_rect(x, y, 450.0, height, 14.0, theme.panel.alpha(appear));
            canvas.rect(x, y + 12.0, 6.0, height - 24.0, theme.accent.alpha(appear));
            canvas.text(
                x + 24.0,
                y + 36.0,
                &format!("line {line}"),
                24.0,
                Face::MonoBold,
                theme.accent.alpha(appear),
            );
            for (row, piece) in wrapped.iter().take(4).enumerate() {
                canvas.text(
                    x + 24.0,
                    y + 76.0 + row as f32 * 40.0,
                    piece,
                    30.0,
                    Face::Ui,
                    theme.fg.alpha(appear),
                );
            }
            y += height + 18.0;
        }
    }
}

struct DiffRow {
    kind: DiffKind,
    number: Option<usize>,
    spans: Line,
}

pub struct DiffView {
    title: String,
    detail: String,
    rows: Vec<DiffRow>,
}

impl DiffView {
    pub fn new(params: &DiffParams, context: &Context) -> Result<Self> {
        let repo = context.repo;
        let from = match &params.from {
            Some(from) => from.clone(),
            None => format!("{}^", params.to),
        };
        // The first commit has no parent: everything in it is an addition.
        let from = if repo.commit_exists(&from) {
            from
        } else {
            repo.git(&["hash-object", "-t", "tree", "/dev/null"])?
                .trim()
                .to_string()
        };
        // Name the old side by its own sha, not as "parent of".
        let from_label = repo
            .resolve(&from)
            .map_or_else(|_| "(nothing)".to_string(), |sha| short(&sha).to_string());
        let diff = repo.diff(&from, &params.to, &params.path)?;
        let mut hunks = code::parse_diff(&diff);
        if hunks.is_empty() {
            bail!(
                "{} did not change between {from} and {}",
                params.path,
                params.to
            );
        }
        // The hunks that touch the focus lines, else the largest changes.
        if let Some((first, last)) = params.focus_lines {
            let touching: Vec<Vec<code::DiffLine>> = hunks
                .iter()
                .filter(|hunk| {
                    hunk.iter()
                        .any(|l| l.new.is_some_and(|n| (first..=last).contains(&n)))
                })
                .cloned()
                .collect();
            if !touching.is_empty() {
                hunks = touching;
            }
        }
        let budget = context.theme.code_max_lines * 2;
        let changes = |hunk: &Vec<code::DiffLine>| {
            hunk.iter().filter(|l| l.kind != DiffKind::Context).count()
        };
        let mut order: Vec<usize> = (0..hunks.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(changes(&hunks[i])));
        let mut keep = Vec::new();
        let mut used = 0;
        for index in order {
            if !keep.is_empty() && used + hunks[index].len() > budget {
                continue;
            }
            used += hunks[index].len();
            keep.push(index);
        }
        keep.sort_unstable();

        let (mut added, mut removed) = (0, 0);
        let mut rows = Vec::new();
        for index in keep {
            for line in &hunks[index] {
                match line.kind {
                    DiffKind::Added => added += 1,
                    DiffKind::Removed => removed += 1,
                    DiffKind::Context => {}
                }
                // Highlighting line by line loses multi-line state, which a
                // diff's interleaved old and new lines do not have anyway.
                let spans = code::highlight(
                    &line.text,
                    &params.path,
                    &context.theme.syntax_theme,
                    context.theme.fg,
                )
                .into_iter()
                .next()
                .unwrap_or_default();
                rows.push(DiffRow {
                    kind: line.kind,
                    number: line.new.or(line.old),
                    spans,
                });
            }
        }
        rows.truncate(budget.max(1) * 2);
        Ok(Self {
            title: params.path.clone(),
            detail: format!("{from_label} → {}   +{added} −{removed}", short(&params.to)),
            rows,
        })
    }
}

impl Draw for DiffView {
    fn draw(&self, canvas: &mut Canvas, theme: &Theme, t: f64, duration: f64) {
        let visible = rows_that_fit(CONTENT, CODE_SIZE).min(theme.code_max_lines);
        let area = Area {
            h: HEADER + 24.0 + visible as f32 * line_height(CODE_SIZE),
            ..CONTENT
        };
        // Act one: the old code. Act two: removals are marked and fade.
        // Act three: additions arrive one by one.
        let mark_removed = progress(t, duration * 0.15, duration * 0.15);
        let arrive_from = duration * 0.38;
        let arrive_span = (duration * 0.42).max(0.4);
        let additions = self
            .rows
            .iter()
            .filter(|r| r.kind == DiffKind::Added)
            .count()
            .max(1);
        let mut seen = 0usize;
        let rows: Vec<Row> = self
            .rows
            .iter()
            .map(|row| match row.kind {
                DiffKind::Context => Row {
                    number: row.number,
                    spans: &row.spans,
                    alpha: 1.0,
                    tint: None,
                    sign: None,
                },
                DiffKind::Removed => Row {
                    number: row.number,
                    spans: &row.spans,
                    alpha: 1.0 - 0.62 * mark_removed,
                    tint: Some(theme.del.alpha(0.28 * mark_removed)),
                    sign: (mark_removed > 0.0).then_some('-'),
                },
                DiffKind::Added => {
                    let appear = progress(
                        t,
                        arrive_from + arrive_span * seen as f64 / additions as f64,
                        0.45,
                    );
                    seen += 1;
                    Row {
                        number: row.number,
                        spans: &row.spans,
                        alpha: appear,
                        tint: Some(theme.add.alpha(0.22)),
                        sign: Some('+'),
                    }
                }
            })
            .collect();
        let scroll = scroll_for(self.rows.len(), visible, t, duration);
        draw_panel(
            canvas,
            theme,
            area,
            (&self.title, &self.detail),
            CODE_SIZE,
            &rows,
            scroll,
        );
    }
}

struct MorphStep {
    label: String,
    /// `None` when the file is gone at this step.
    lines: Option<Vec<(usize, Line)>>,
    /// The plain text of each line, to tell kept lines from changed ones.
    texts: Vec<String>,
}

pub struct CodeMorph {
    path: String,
    steps: Vec<MorphStep>,
}

impl CodeMorph {
    pub fn new(params: &MorphParams, context: &Context) -> Result<Self> {
        let mut steps = Vec::new();
        for step in &params.steps {
            let label = if step.label.is_empty() {
                short(&step.commit).to_string()
            } else {
                step.label.clone()
            };
            let Some(text) = context.repo.show_file(&step.commit, &params.path)? else {
                steps.push(MorphStep {
                    label,
                    lines: None,
                    texts: Vec::new(),
                });
                continue;
            };
            let range = step.lines.or_else(|| {
                params
                    .symbol
                    .as_deref()
                    .and_then(|symbol| code::locate_symbol(&text, symbol))
            });
            let highlighted = code::highlight(
                &text,
                &params.path,
                &context.theme.syntax_theme,
                context.theme.fg,
            );
            let mut lines = slice(highlighted, range);
            lines.truncate(context.theme.code_max_lines);
            let texts = lines
                .iter()
                .map(|(_, spans)| {
                    spans
                        .iter()
                        .map(|s| s.text.as_str())
                        .collect::<String>()
                        .trim()
                        .to_string()
                })
                .collect();
            steps.push(MorphStep {
                label,
                lines: Some(lines),
                texts,
            });
        }
        if steps.is_empty() {
            bail!("code_morph has no steps");
        }
        Ok(Self {
            path: params.path.clone(),
            steps,
        })
    }
}

impl Draw for CodeMorph {
    fn draw(&self, canvas: &mut Canvas, theme: &Theme, t: f64, duration: f64) {
        let count = self.steps.len();
        let each = duration / count as f64;
        let index = ((t / each).floor() as usize).min(count - 1);
        let local = t - index as f64 * each;
        let step = &self.steps[index];
        let previous = index.checked_sub(1).map(|i| &self.steps[i]);

        // The chips across the top show where we are in the sequence.
        let a = CONTENT;
        let mut x = a.x;
        for (i, other) in self.steps.iter().enumerate() {
            let width = measure(&other.label, 28.0, Face::UiBold) + 44.0;
            let active = i == index;
            let chip = if active { theme.accent } else { theme.panel };
            canvas.round_rect(x, a.y, width, 50.0, 25.0, chip);
            let ink = if active {
                theme.bg
            } else if i < index {
                theme.fg
            } else {
                theme.muted
            };
            canvas.text(x + 22.0, a.y + 35.0, &other.label, 28.0, Face::UiBold, ink);
            x += width + 14.0;
            if i + 1 < count {
                canvas.text(x, a.y + 35.0, "→", 28.0, Face::Ui, theme.muted);
                x += 44.0;
            }
        }

        let area = Area {
            y: a.y + 74.0,
            h: a.h - 74.0,
            ..a
        };
        let Some(lines) = &step.lines else {
            canvas.round_rect(area.x, area.y, area.w, area.h, 18.0, theme.panel);
            let appear = progress(local, 0.0, 0.6);
            canvas.text_centered(
                960.0,
                area.y + area.h / 2.0 - 10.0,
                &self.path,
                44.0,
                Face::MonoBold,
                theme.muted.alpha(appear),
            );
            let width = measure(&self.path, 44.0, Face::MonoBold) * appear;
            canvas.rect(
                960.0 - width / 2.0,
                area.y + area.h / 2.0 - 26.0,
                width,
                5.0,
                theme.del,
            );
            canvas.text_centered(
                960.0,
                area.y + area.h / 2.0 + 60.0,
                "deleted",
                36.0,
                Face::UiBold,
                theme.del.alpha(appear),
            );
            return;
        };
        // Lines carried over from the previous step stay solid; new ones
        // arrive in order and are tinted until the step settles.
        let settle = progress(local, each * 0.55, each * 0.3);
        let mut fresh = 0usize;
        let rows: Vec<Row> = lines
            .iter()
            .zip(&step.texts)
            .map(|((number, spans), text)| {
                let kept = previous.is_none_or(|p| {
                    p.lines.is_some() && (text.is_empty() || p.texts.contains(text))
                });
                if kept {
                    return Row {
                        number: Some(*number),
                        spans,
                        alpha: 1.0,
                        tint: None,
                        sign: None,
                    };
                }
                let appear = progress(local, 0.25 + 0.07 * fresh as f64, 0.45);
                fresh += 1;
                Row {
                    number: Some(*number),
                    spans,
                    alpha: appear,
                    tint: Some(theme.add.alpha(0.2 * (1.0 - settle))),
                    sign: None,
                }
            })
            .collect();
        let detail = format!("step {} of {count}", index + 1);
        draw_panel(
            canvas,
            theme,
            area,
            (&self.path, &detail),
            CODE_SIZE,
            &rows,
            0.0,
        );
    }
}

pub struct Explainer {
    title: String,
    detail: String,
    lines: Vec<(usize, Line)>,
    /// Step text and the lines it lights up.
    steps: Vec<(String, Option<(usize, usize)>)>,
}

impl Explainer {
    pub fn new(params: &AlgorithmExplainer, context: &Context) -> Result<Self> {
        let text = file_text(context, &params.commit, &params.path)?;
        let lines = code::highlight(
            &text,
            &params.path,
            &context.theme.syntax_theme,
            context.theme.fg,
        );
        Ok(Self {
            title: params.path.clone(),
            detail: format!("at {}", short(&params.commit)),
            lines: slice(lines, Some(params.lines)),
            steps: params
                .steps
                .iter()
                .map(|s| (s.text.clone(), s.lines))
                .collect(),
        })
    }
}

impl Draw for Explainer {
    fn draw(&self, canvas: &mut Canvas, theme: &Theme, t: f64, duration: f64) {
        const SIZE: f32 = 26.0;
        let count = self.steps.len().max(1);
        // A beat to read the code, then equal time for each step.
        let intro = (duration * 0.12).min(2.0);
        let each = ((duration - intro) / count as f64).max(0.1);
        let current = if t < intro {
            None
        } else {
            Some((((t - intro) / each).floor() as usize).min(count - 1))
        };
        let since = current.map_or(0.0, |i| t - intro - i as f64 * each);
        let lit = progress(since, 0.0, 0.45);

        let code_area = Area {
            w: CONTENT.w * 0.58,
            ..CONTENT
        };
        let visible = rows_that_fit(code_area, SIZE);
        let active = current.and_then(|i| self.steps[i].1);
        // Keep the active lines in view when the passage is long.
        let scroll = match active {
            Some((first, _)) if self.lines.len() > visible => {
                let row = self
                    .lines
                    .iter()
                    .position(|(n, _)| *n >= first)
                    .unwrap_or(0) as f32;
                (row - 2.0).clamp(0.0, (self.lines.len() - visible) as f32)
            }
            _ => 0.0,
        };
        let rows: Vec<Row> = self
            .lines
            .iter()
            .map(|(number, spans)| {
                let on = active.is_some_and(|(a, b)| (a..=b).contains(number));
                Row {
                    number: Some(*number),
                    spans,
                    // Lines outside the active step dim, so the eye follows.
                    alpha: if active.is_some() && !on {
                        1.0 - 0.5 * lit
                    } else {
                        1.0
                    },
                    tint: on.then(|| theme.accent.alpha(0.22 * lit)),
                    sign: None,
                }
            })
            .collect();
        draw_panel(
            canvas,
            theme,
            code_area,
            (&self.title, &self.detail),
            SIZE,
            &rows,
            scroll,
        );

        let x = code_area.x + code_area.w + 44.0;
        let width = CONTENT.x + CONTENT.w - x;
        let mut y = CONTENT.y + 40.0;
        for (i, (text, _)) in self.steps.iter().enumerate() {
            let reached = current.is_some_and(|c| i <= c);
            let is_current = current == Some(i);
            let appear = if is_current {
                lit
            } else if reached {
                1.0
            } else {
                0.0
            };
            let ink = if is_current { theme.fg } else { theme.muted };
            let badge = if is_current {
                theme.accent
            } else {
                theme.panel
            };
            canvas.circle(x + 26.0, y + 4.0, 26.0, badge.alpha(appear));
            let number_ink = if is_current { theme.bg } else { theme.muted };
            canvas.text_centered(
                x + 26.0,
                y + 15.0,
                &(i + 1).to_string(),
                30.0,
                Face::UiBold,
                number_ink.alpha(appear),
            );
            let wrapped = wrap(text, 32.0, Face::Ui, width - 80.0);
            for (row, line) in wrapped.iter().take(4).enumerate() {
                canvas.text(
                    x + 72.0,
                    y + 15.0 + row as f32 * 44.0,
                    line,
                    32.0,
                    Face::Ui,
                    ink.alpha(appear),
                );
            }
            y += wrapped.len().min(4) as f32 * 44.0 + 40.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_holds_then_glides_then_holds() {
        assert_eq!(
            scroll_for(10, 18, 3.0, 10.0),
            0.0,
            "everything fits: no scroll"
        );
        assert_eq!(scroll_for(30, 18, 0.5, 10.0), 0.0, "held at the top");
        assert_eq!(scroll_for(30, 18, 9.9, 10.0), 12.0, "held at the bottom");
        let middle = scroll_for(30, 18, 5.0, 10.0);
        assert!((middle - 6.0).abs() < 0.01, "{middle}");
    }

    #[test]
    fn slicing_keeps_line_numbers() {
        let lines: Vec<Line> = (0..10).map(|_| Vec::new()).collect();
        let picked = slice(lines.clone(), Some((4, 6)));
        assert_eq!(
            picked.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
            vec![4, 5, 6]
        );
        assert_eq!(slice(lines, None).len(), 10);
    }
}
