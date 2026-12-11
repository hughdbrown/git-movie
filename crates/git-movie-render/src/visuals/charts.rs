//! Charts over time: the commit timeline and the feature lifelines.

use git_movie_core::storyboard::model::{FeatureLifeline, Timeline as TimelineParams};

use super::{CONTENT, Context, Draw, Theme};
use crate::canvas::{Canvas, Face, fit, measure, progress};

/// Evenly spaced tick positions (bucket indices) with their labels.
fn ticks(buckets: &[String], count: usize) -> Vec<(usize, String)> {
    let n = buckets.len();
    if n == 0 {
        return Vec::new();
    }
    let count = count.min(n).max(1);
    (0..count)
        .map(|i| {
            let index = if count == 1 {
                0
            } else {
                i * (n - 1) / (count - 1)
            };
            // "2024-03-11" → "2024-03"
            (index, buckets[index].chars().take(7).collect())
        })
        .collect()
}

pub struct Timeline {
    counts: Vec<u32>,
    buckets: Vec<String>,
    noun: &'static str,
    /// `(bucket, label)`.
    markers: Vec<(usize, String)>,
    /// `(first bucket, last bucket, label)`.
    bands: Vec<(usize, usize, String)>,
}

impl Timeline {
    pub fn new(params: TimelineParams, context: &Context) -> Self {
        let a = context.analysis;
        Self {
            counts: a.commits_per_bucket.clone(),
            buckets: a.buckets.clone(),
            noun: a.bucket.noun(),
            markers: params
                .markers
                .iter()
                .map(|m| (a.bucket_of_date(&m.date), m.label.clone()))
                .collect(),
            bands: params
                .phases
                .iter()
                .map(|p| {
                    let (start, end) = (a.bucket_of_date(&p.start), a.bucket_of_date(&p.end));
                    (start.min(end), start.max(end), p.label.clone())
                })
                .collect(),
        }
    }
}

impl Draw for Timeline {
    fn draw(&self, canvas: &mut Canvas, theme: &Theme, t: f64, duration: f64) {
        let a = CONTENT;
        let n = self.counts.len().max(1);
        let (left, right) = (a.x + 30.0, a.x + a.w - 30.0);
        let (top, base) = (a.y + 190.0, a.y + a.h - 110.0);
        let step = (right - left) / n as f32;
        let x_of = |bucket: usize| left + (bucket as f32 + 0.5) * step;
        let max = self.counts.iter().copied().max().unwrap_or(1).max(1) as f32;

        let appear = progress(t, 0.0, 0.5);
        canvas.text(
            a.x + 30.0,
            a.y + 50.0,
            &format!("Commits per {}", self.noun),
            38.0,
            Face::UiBold,
            theme.fg.alpha(appear),
        );
        canvas.text_right(
            right,
            a.y + 50.0,
            &format!(
                "{} commits  ·  peak {} in a {}",
                self.counts.iter().sum::<u32>(),
                max as u32,
                self.noun
            ),
            28.0,
            Face::Ui,
            theme.muted.alpha(appear),
        );

        // Phase bands sit behind the bars, their labels above the chart.
        let bands = progress(t, 0.2, 0.8);
        for (i, (start, end, label)) in self.bands.iter().enumerate() {
            let (x0, x1) = (
                left + *start as f32 * step,
                left + (*end as f32 + 1.0) * step,
            );
            let color = theme.series(i);
            canvas.rect(
                x0 + 2.0,
                top - 20.0,
                x1 - x0 - 4.0,
                base - top + 20.0,
                color.alpha(0.13 * bands),
            );
            canvas.rect(x0 + 2.0, top - 26.0, x1 - x0 - 4.0, 6.0, color.alpha(bands));
            let text = fit(label, 26.0, Face::UiBold, x1 - x0 - 12.0);
            canvas.text(
                x0 + 8.0,
                top - 38.0,
                &text,
                26.0,
                Face::UiBold,
                color.alpha(bands),
            );
        }

        canvas.rect(left, base, right - left, 2.0, theme.muted.alpha(appear));
        for (bucket, label) in ticks(&self.buckets, 7) {
            let x = x_of(bucket);
            canvas.rect(x - 1.0, base, 2.0, 10.0, theme.muted.alpha(appear));
            canvas.text_centered(
                x.clamp(left + 50.0, right - 50.0),
                base + 44.0,
                &label,
                26.0,
                Face::Mono,
                theme.muted.alpha(appear),
            );
        }

        // The bars sweep in from the left.
        let sweep_time = (duration * 0.55).clamp(1.0, 7.0);
        // Two buckets past the end, so the last bars finish growing.
        let sweep = f64::from(progress(t, 0.4, sweep_time)) * (n + 2) as f64;
        for (i, &count) in self.counts.iter().enumerate() {
            let grow = ((sweep - i as f64) / 2.0).clamp(0.0, 1.0) as f32;
            let height = (base - top) * count as f32 / max * grow;
            canvas.rect(
                left + i as f32 * step + step * 0.12,
                base - height,
                (step * 0.76).max(1.0),
                height,
                theme.fg.alpha(0.85),
            );
        }

        // Markers appear as the sweep passes them; labels alternate rows.
        for (i, (bucket, label)) in self.markers.iter().enumerate() {
            let passed = ((sweep - *bucket as f64) / 2.0).clamp(0.0, 1.0) as f32;
            let x = x_of(*bucket);
            let row = a.y + 96.0 + (i % 2) as f32 * 40.0;
            canvas.rect(
                x - 2.0,
                row + 10.0,
                4.0,
                base - row - 10.0,
                theme.accent.alpha(passed),
            );
            canvas.circle(x, row + 10.0, 8.0, theme.accent.alpha(passed));
            let width = measure(label, 28.0, Face::UiBold);
            let text_x = if x + 18.0 + width > right {
                x - 18.0 - width
            } else {
                x + 18.0
            };
            canvas.text(
                text_x,
                row + 20.0,
                label,
                28.0,
                Face::UiBold,
                theme.accent.alpha(passed),
            );
        }
    }
}

struct Lane {
    name: String,
    start: usize,
    /// `None` when the feature is still alive at the end of the range.
    end: Option<usize>,
    marks: Vec<usize>,
}

pub struct Lifeline {
    lanes: Vec<Lane>,
    buckets: Vec<String>,
}

impl Lifeline {
    pub fn new(params: FeatureLifeline, context: &Context) -> Self {
        let a = context.analysis;
        Self {
            lanes: params
                .features
                .iter()
                .map(|f| Lane {
                    name: f.name.clone(),
                    start: a.bucket_of_date(&f.start),
                    end: f.end.as_deref().map(|d| a.bucket_of_date(d)),
                    marks: f.intensified.iter().map(|d| a.bucket_of_date(d)).collect(),
                })
                .collect(),
            buckets: a.buckets.clone(),
        }
    }
}

impl Draw for Lifeline {
    fn draw(&self, canvas: &mut Canvas, theme: &Theme, t: f64, duration: f64) {
        let a = CONTENT;
        let n = self.buckets.len().max(1);
        let label_width = 400.0;
        let (left, right) = (a.x + label_width, a.x + a.w - 40.0);
        let step = (right - left) / n as f32;
        let room = a.h - 110.0 - 110.0;
        let lane_height = (room / self.lanes.len().max(1) as f32).min(110.0);
        // Centre the lanes in the space under the title.
        let top = a.y + 110.0 + (room - lane_height * self.lanes.len() as f32) / 2.0;
        let base = top + lane_height * self.lanes.len() as f32;

        let appear = progress(t, 0.0, 0.5);
        canvas.text(
            a.x + 30.0,
            a.y + 50.0,
            "Features over time",
            38.0,
            Face::UiBold,
            theme.fg.alpha(appear),
        );
        canvas.rect(left, base, right - left, 2.0, theme.muted.alpha(appear));
        for (bucket, label) in ticks(&self.buckets, 6) {
            let x = left + (bucket as f32 + 0.5) * step;
            canvas.rect(
                x - 1.0,
                top,
                2.0,
                base - top,
                theme.muted.alpha(0.18 * appear),
            );
            canvas.text_centered(
                x.clamp(left + 50.0, right - 50.0),
                base + 44.0,
                &label,
                26.0,
                Face::Mono,
                theme.muted.alpha(appear),
            );
        }

        let sweep_time = (duration * 0.55).clamp(1.0, 7.0);
        let sweep = progress(t, 0.4, sweep_time) * n as f32;
        for (i, lane) in self.lanes.iter().enumerate() {
            let color = theme.series(i);
            let y = top + lane_height * (i as f32 + 0.5);
            let label = fit(&lane.name, 32.0, Face::Ui, label_width - 60.0);
            canvas.text_right(
                left - 30.0,
                y + 11.0,
                &label,
                32.0,
                Face::Ui,
                theme.fg.alpha(appear),
            );
            let end = lane.end.map_or(n as f32, |e| e as f32 + 1.0);
            let drawn_to = end.min(sweep);
            if drawn_to <= lane.start as f32 {
                continue;
            }
            let (x0, x1) = (left + lane.start as f32 * step, left + drawn_to * step);
            let thickness = (lane_height * 0.34).clamp(14.0, 34.0);
            canvas.round_rect(
                x0,
                y - thickness / 2.0,
                x1 - x0,
                thickness,
                thickness / 2.0,
                color.alpha(0.85),
            );
            for &mark in lane.marks.iter().filter(|m| (**m as f32) < sweep) {
                let x = left + (mark as f32 + 0.5) * step;
                canvas.circle(x, y, thickness * 0.85, theme.bg);
                canvas.circle(x, y, thickness * 0.62, theme.fg);
            }
            // A feature that ended gets a stop mark; a living one an arrow.
            if sweep >= end {
                if lane.end.is_some() {
                    canvas.rect(x1 - 5.0, y - thickness, 10.0, thickness * 2.0, theme.del);
                } else {
                    canvas.text(x1 + 8.0, y + 12.0, "→", 34.0, Face::UiBold, color);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ticks;

    #[test]
    fn ticks_span_the_range() {
        let buckets: Vec<String> = (1..=12).map(|m| format!("2024-{m:02}-01")).collect();
        let found = ticks(&buckets, 4);
        assert_eq!(found.first().unwrap(), &(0, "2024-01".to_string()));
        assert_eq!(found.last().unwrap(), &(11, "2024-12".to_string()));
        assert_eq!(found.len(), 4);
        assert_eq!(ticks(&buckets[..2], 7).len(), 2);
        assert!(ticks(&[], 5).is_empty());
    }
}
