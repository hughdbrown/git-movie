//! The visual registry: one renderer per storyboard visual kind.
//!
//! A visual is prepared once per scene (reading code, diffs and metrics)
//! and then drawn for every frame it is on screen. To add a kind: add its
//! parameters to `git_movie_core::storyboard::Params`, a row to the visual
//! reference and the schema, and an arm to [`prepare`].

mod cards;
mod charts;
mod code_views;

use anyhow::Result;
use git_movie_core::analysis::Analysis;
use git_movie_core::git::Repo;
use git_movie_core::storyboard::{Params, Style, Visual};

use crate::canvas::{Canvas, Face, Rgba, wrap};

/// Resolved colours and limits for drawing.
#[derive(Clone, Debug)]
pub struct Theme {
    pub bg: Rgba,
    pub panel: Rgba,
    pub fg: Rgba,
    pub muted: Rgba,
    pub accent: Rgba,
    pub add: Rgba,
    pub del: Rgba,
    pub code_max_lines: usize,
    pub syntax_theme: String,
}

impl Theme {
    pub fn from_style(style: &Style) -> Theme {
        let dark = git_movie_core::storyboard::model::Colors::default();
        let mut colors = style.colors.clone();
        let mut syntax_theme = style.syntax_theme.clone();
        // `theme: light` with the stock dark colours means "the light set".
        if style.theme == "light" && colors == dark {
            colors.bg = "#fafafa".into();
            colors.panel = "#eef0f3".into();
            colors.fg = "#1c2128".into();
            colors.muted = "#667085".into();
            colors.accent = "#b35900".into();
            colors.add = "#1a7f37".into();
            colors.del = "#cf222e".into();
            if syntax_theme == "base16-ocean.dark" {
                syntax_theme = "InspiredGitHub".into();
            }
        }
        let grey = Rgba::rgb(128, 128, 128);
        Theme {
            bg: Rgba::hex(&colors.bg, Rgba::rgb(15, 20, 25)),
            panel: Rgba::hex(&colors.panel, Rgba::rgb(26, 32, 40)),
            fg: Rgba::hex(&colors.fg, Rgba::rgb(230, 230, 230)),
            muted: Rgba::hex(&colors.muted, grey),
            accent: Rgba::hex(&colors.accent, Rgba::rgb(242, 184, 75)),
            add: Rgba::hex(&colors.add, Rgba::rgb(95, 191, 119)),
            del: Rgba::hex(&colors.del, Rgba::rgb(224, 98, 107)),
            code_max_lines: style.code_max_lines.clamp(4, 60),
            syntax_theme,
        }
    }

    /// Distinct hues for bands and lanes, derived from the accent.
    pub fn series(&self, index: usize) -> Rgba {
        const HUES: [Rgba; 6] = [
            Rgba::rgb(242, 184, 75),
            Rgba::rgb(95, 170, 220),
            Rgba::rgb(160, 130, 230),
            Rgba::rgb(95, 191, 119),
            Rgba::rgb(230, 120, 150),
            Rgba::rgb(90, 200, 200),
        ];
        if index == 0 {
            self.accent
        } else {
            HUES[index % HUES.len()]
        }
    }
}

/// A rectangle in virtual pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Where visuals draw: below the scene header, above the subtitles.
pub const CONTENT: Area = Area {
    x: 90.0,
    y: 130.0,
    w: 1740.0,
    h: 790.0,
};

/// A prepared visual, drawn once per frame.
pub trait Draw: Send + Sync {
    /// `t` is seconds since the visual appeared; `duration` is how long it
    /// stays on screen.
    fn draw(&self, canvas: &mut Canvas, theme: &Theme, t: f64, duration: f64);
}

/// What preparing a visual needs.
pub struct Context<'a> {
    pub repo: &'a Repo,
    pub analysis: &'a Analysis,
    pub theme: &'a Theme,
}

struct Placeholder {
    kind: String,
    params: String,
}

impl Draw for Placeholder {
    fn draw(&self, canvas: &mut Canvas, theme: &Theme, t: f64, _duration: f64) {
        let alpha = crate::canvas::progress(t, 0.0, 0.5);
        let a = CONTENT;
        canvas.round_rect(
            a.x + 200.0,
            a.y + 180.0,
            a.w - 400.0,
            a.h - 360.0,
            24.0,
            theme.panel.alpha(alpha),
        );
        canvas.text_centered(
            960.0,
            a.y + 330.0,
            &self.kind.replace('_', " "),
            64.0,
            Face::UiBold,
            theme.fg.alpha(alpha),
        );
        canvas.text_centered(
            960.0,
            a.y + 400.0,
            "placeholder: this visual kind is not drawn yet",
            30.0,
            Face::Ui,
            theme.muted.alpha(alpha),
        );
        for (i, line) in wrap(&self.params, 26.0, Face::Mono, a.w - 520.0)
            .iter()
            .take(4)
            .enumerate()
        {
            canvas.text_centered(
                960.0,
                a.y + 470.0 + i as f32 * 36.0,
                line,
                26.0,
                Face::Mono,
                theme.muted.alpha(alpha),
            );
        }
    }
}

/// Build the renderer for one visual. `transition` has none: it only
/// changes how the next visual enters.
pub fn prepare(visual: &Visual, context: &Context) -> Result<Option<Box<dyn Draw>>> {
    let params = visual
        .typed()
        .map_err(|problem| anyhow::anyhow!("visual {}: {problem}", visual.id))?;
    Ok(Some(match params {
        Params::Transition(_) => return Ok(None),
        Params::TitleCard(p) => Box::new(cards::TitleCard::new(p)),
        Params::TextCard(p) => Box::new(cards::TextCard::new(p)),
        Params::QuoteCommit(p) => Box::new(cards::Quote::new(&p, context)?),
        Params::StatsCounter(p) => Box::new(cards::Stats::new(&p, context)),
        Params::Timeline(p) => Box::new(charts::Timeline::new(p, context)),
        Params::FeatureLifeline(p) => Box::new(charts::Lifeline::new(p, context)),
        Params::CodeView(p) => Box::new(code_views::CodeView::new(&p, context)?),
        Params::DiffView(p) => Box::new(code_views::DiffView::new(&p, context)?),
        Params::CodeMorph(p) => Box::new(code_views::CodeMorph::new(&p, context)?),
        Params::AlgorithmExplainer(p) => Box::new(code_views::Explainer::new(&p, context)?),
        Params::Placeholder { kind, params } => Box::new(Placeholder {
            kind,
            params: params.to_string(),
        }),
    }))
}
