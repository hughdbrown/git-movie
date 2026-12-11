//! Cards: title, text, commit quotation, counters.

use anyhow::Result;
use git_movie_core::storyboard::model::{
    QuoteCommit, StatsCounter, TextCard as TextParams, TitleCard as TitleParams,
};

use super::{CONTENT, Context, Draw, Theme};
use crate::canvas::{Canvas, Face, measure, progress, wrap};

pub struct TitleCard {
    params: TitleParams,
}

impl TitleCard {
    pub fn new(params: TitleParams) -> Self {
        Self { params }
    }
}

impl Draw for TitleCard {
    fn draw(&self, canvas: &mut Canvas, theme: &Theme, t: f64, _duration: f64) {
        let appear = progress(t, 0.1, 0.9);
        // Shrink long titles to fit, down to a readable floor.
        let mut size = 112.0f32;
        while size > 56.0 && measure(&self.params.title, size, Face::UiBold) > CONTENT.w {
            size -= 8.0;
        }
        let lines = wrap(&self.params.title, size, Face::UiBold, CONTENT.w);
        let block = lines.len() as f32 * size * 1.15;
        let top = 500.0 - block / 2.0 + (1.0 - appear) * 30.0;
        for (i, line) in lines.iter().enumerate() {
            canvas.text_centered(
                960.0,
                top + size * 0.85 + i as f32 * size * 1.15,
                line,
                size,
                Face::UiBold,
                theme.fg.alpha(appear),
            );
        }
        let rule = progress(t, 0.5, 0.9) * 360.0;
        canvas.rect(
            960.0 - rule / 2.0,
            top + block + 18.0,
            rule,
            6.0,
            theme.accent,
        );
        let sub = progress(t, 0.9, 0.8);
        for (i, line) in wrap(&self.params.subtitle, 44.0, Face::Ui, CONTENT.w - 200.0)
            .iter()
            .take(3)
            .enumerate()
        {
            canvas.text_centered(
                960.0,
                top + block + 92.0 + i as f32 * 58.0,
                line,
                44.0,
                Face::Ui,
                theme.muted.alpha(sub),
            );
        }
    }
}

pub struct TextCard {
    params: TextParams,
}

impl TextCard {
    pub fn new(params: TextParams) -> Self {
        Self { params }
    }
}

impl Draw for TextCard {
    fn draw(&self, canvas: &mut Canvas, theme: &Theme, t: f64, duration: f64) {
        let a = CONTENT;
        let mut y = a.y + 90.0;
        if !self.params.heading.is_empty() {
            let appear = progress(t, 0.0, 0.6);
            for line in wrap(&self.params.heading, 64.0, Face::UiBold, a.w - 100.0)
                .iter()
                .take(2)
            {
                canvas.text(
                    a.x + 50.0,
                    y,
                    line,
                    64.0,
                    Face::UiBold,
                    theme.fg.alpha(appear),
                );
                y += 80.0;
            }
            canvas.rect(a.x + 50.0, y - 40.0, 160.0 * appear, 5.0, theme.accent);
            y += 40.0;
        }
        // Lines arrive one by one over the first 60% of the card's time.
        let count = self.params.lines.len().max(1);
        let spread = (duration * 0.6).clamp(0.6, 8.0);
        for (i, text) in self.params.lines.iter().enumerate() {
            let appear = progress(t, 0.5 + spread * i as f64 / count as f64, 0.6);
            let shift = (1.0 - appear) * 24.0;
            canvas.circle(
                a.x + 68.0 + shift,
                y - 14.0,
                9.0,
                theme.accent.alpha(appear),
            );
            for line in wrap(text, 44.0, Face::Ui, a.w - 220.0).iter().take(3) {
                canvas.text(
                    a.x + 110.0 + shift,
                    y,
                    line,
                    44.0,
                    Face::Ui,
                    theme.fg.alpha(appear),
                );
                y += 60.0;
            }
            y += 28.0;
        }
    }
}

pub struct Quote {
    subject: String,
    body: Vec<String>,
    attribution: String,
}

impl Quote {
    pub fn new(params: &QuoteCommit, context: &Context) -> Result<Self> {
        let text = context.repo.git(&[
            "log",
            "-1",
            "--date=format:%B %-d, %Y",
            "--format=%s%x1f%b%x1f%an%x1f%ad%x1f%h",
            &params.commit,
        ])?;
        let mut fields = text.trim_end().split('\x1f');
        let mut next = || fields.next().unwrap_or("").trim().to_string();
        let (subject, body, author, date, sha) = (next(), next(), next(), next(), next());
        Ok(Self {
            subject,
            body: body
                .lines()
                .filter(|l| !l.trim().is_empty())
                .take(4)
                .map(str::to_string)
                .collect(),
            attribution: format!("{author}, {date}  ·  {sha}"),
        })
    }
}

impl Draw for Quote {
    fn draw(&self, canvas: &mut Canvas, theme: &Theme, t: f64, _duration: f64) {
        let a = CONTENT;
        let appear = progress(t, 0.0, 0.7);
        canvas.rect(a.x + 110.0, a.y + 150.0, 8.0, 430.0 * appear, theme.accent);
        canvas.text(
            a.x + 150.0,
            a.y + 230.0,
            "“",
            200.0,
            Face::UiBold,
            theme.accent.alpha(appear * 0.6),
        );
        let mut y = a.y + 290.0;
        for line in wrap(&self.subject, 58.0, Face::UiBold, a.w - 420.0)
            .iter()
            .take(4)
        {
            canvas.text(
                a.x + 270.0,
                y,
                line,
                58.0,
                Face::UiBold,
                theme.fg.alpha(appear),
            );
            y += 78.0;
        }
        let body = progress(t, 0.6, 0.7);
        y += 14.0;
        for text in &self.body {
            for line in wrap(text, 34.0, Face::Ui, a.w - 420.0).iter().take(2) {
                canvas.text(
                    a.x + 270.0,
                    y,
                    line,
                    34.0,
                    Face::Ui,
                    theme.muted.alpha(body),
                );
                y += 48.0;
            }
        }
        let sign = progress(t, 1.0, 0.7);
        canvas.text(
            a.x + 270.0,
            y + 56.0,
            &self.attribution,
            32.0,
            Face::Mono,
            theme.accent.alpha(sign),
        );
    }
}

enum StatValue {
    Number(f64),
    Text(String),
}

pub struct Stats {
    stats: Vec<(String, StatValue)>,
}

fn grouped(value: f64) -> String {
    let digits = format!("{:.0}", value.abs());
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if value < 0.0 { format!("-{out}") } else { out }
}

impl Stats {
    pub fn new(params: &StatsCounter, context: &Context) -> Self {
        let a = context.analysis;
        let stats = params
            .stats
            .iter()
            .map(|stat| {
                let value = match (&stat.metric, &stat.value) {
                    (Some(metric), _) => StatValue::Number(match metric.as_str() {
                        "commits" => a.total_commits as f64,
                        "authors" => a.author_count as f64,
                        "lines_added" => a.lines_added as f64,
                        "lines_deleted" => a.lines_deleted as f64,
                        "modules" => a.lifecycle.len() as f64,
                        // Calendar days from the first commit to the last.
                        _ => {
                            let per_bucket = match a.bucket {
                                git_movie_core::analysis::Bucket::Day => 1.0,
                                git_movie_core::analysis::Bucket::Week => 7.0,
                                git_movie_core::analysis::Bucket::Month => 30.4,
                            };
                            (a.buckets.len() as f64 * per_bucket).round()
                        }
                    }),
                    (None, Some(value)) => match value.as_f64() {
                        Some(number) => StatValue::Number(number),
                        None => StatValue::Text(
                            value
                                .as_str()
                                .map_or_else(|| value.to_string(), str::to_string),
                        ),
                    },
                    (None, None) => StatValue::Text(String::new()),
                };
                (stat.label.clone(), value)
            })
            .collect();
        Self { stats }
    }
}

impl Draw for Stats {
    fn draw(&self, canvas: &mut Canvas, theme: &Theme, t: f64, _duration: f64) {
        let a = CONTENT;
        let count = self.stats.len().max(1) as f32;
        let column = a.w / count;
        for (i, (label, value)) in self.stats.iter().enumerate() {
            let start = 0.2 + i as f64 * 0.35;
            let appear = progress(t, start, 0.5);
            let cx = a.x + column * (i as f32 + 0.5);
            let shown = match value {
                StatValue::Number(number) => grouped(number * f64::from(progress(t, start, 1.6))),
                StatValue::Text(text) => text.clone(),
            };
            let mut size = 150.0f32;
            while size > 60.0 && measure(&shown, size, Face::UiBold) > column - 60.0 {
                size -= 10.0;
            }
            canvas.text_centered(
                cx,
                a.y + 400.0,
                &shown,
                size,
                Face::UiBold,
                theme.accent.alpha(appear),
            );
            for (line_no, line) in wrap(label, 40.0, Face::Ui, column - 60.0)
                .iter()
                .take(2)
                .enumerate()
            {
                canvas.text_centered(
                    cx,
                    a.y + 490.0 + line_no as f32 * 52.0,
                    line,
                    40.0,
                    Face::Ui,
                    theme.muted.alpha(appear),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::grouped;

    #[test]
    fn groups_thousands() {
        assert_eq!(grouped(0.0), "0");
        assert_eq!(grouped(999.0), "999");
        assert_eq!(grouped(1000.0), "1,000");
        assert_eq!(grouped(1234567.4), "1,234,567");
        assert_eq!(grouped(-4200.0), "-4,200");
    }
}
