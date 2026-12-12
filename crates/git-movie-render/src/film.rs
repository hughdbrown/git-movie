//! Stage 4: `film`. Speak each segment, time each scene from its audio,
//! draw its frames, and assemble the MP4.
//!
//! Scenes are rendered to video-only clips cached by a hash of everything
//! that affects their pixels, so an edit re-renders only what it touched.
//! The audio is joined separately and muxed once, which keeps it in sync
//! however the clips were produced.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use git_movie_core::analysis::{self, Analysis};
use git_movie_core::config::Config;
use git_movie_core::filter::Filter;
use git_movie_core::git::Repo;
use git_movie_core::llm::human_duration;
use git_movie_core::script::{Script, Segment, estimate_s};
use git_movie_core::storyboard::model::TransitionStyle;
use git_movie_core::storyboard::{Scene, Storyboard};
use git_movie_core::workdir::Workdir;
use git_movie_core::{TOOL_VERSION, hash_parts, hash_str, progress};
use rayon::prelude::*;

use crate::canvas::{self, Canvas, Face, VIRTUAL_H, VIRTUAL_W, wrap};
use crate::ffmpeg::{self, Encoder, Quality};
use crate::timing::{self, Slot, Subtitle};
use crate::tts::{self, SAMPLE_RATE, TtsProvider};
use crate::visuals::{self, Draw, Theme};

/// Bump when drawing changes, so cached clips are not reused.
const RENDER_VERSION: &str = "1";
/// Seconds a visual takes to enter.
const ENTRY_S: f64 = 0.45;
const SUBTITLE_CHARS: usize = 84;
const PREVIEW_SIZE: (u32, u32) = (640, 360);
const PREVIEW_FPS: u32 = 15;

#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Low resolution, fast encode, first `preview_scenes` scenes.
    pub preview: bool,
    pub preview_scenes: usize,
    /// Render only this scene.
    pub scene: Option<String>,
    /// No speech: scene lengths come from the word-count estimate.
    pub no_audio: bool,
    /// Draw subtitles into the frames. The `.srt` is written either way.
    pub subtitles: bool,
    /// TTS provider name; default from `config.json`.
    pub tts: Option<String>,
    /// The default voice for this run, in place of script.md's `voice`.
    pub voice: Option<String>,
    /// Render every scene again, ignoring cached clips.
    pub force: bool,
    /// Validate, print the plan and the estimated length, render nothing.
    pub dry_run: bool,
}

/// What was produced.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub movie: PathBuf,
    pub srt: PathBuf,
    pub duration_s: f64,
    pub scenes: usize,
    pub scenes_rendered: usize,
}

/// One scene, timed.
struct Timed<'a> {
    scene: &'a Scene,
    frames: usize,
    duration: f64,
    slots: Vec<Slot>,
    /// Times are relative to the start of the scene.
    subtitles: Vec<Subtitle>,
    /// Exactly `frames / fps` seconds of samples; empty with `--no-audio`.
    audio: Vec<i16>,
}

fn silence(seconds: f64) -> usize {
    (seconds * f64::from(SAMPLE_RATE)).round() as usize
}

/// Speak one piece, from the cache when the same text was spoken before.
fn speak(
    provider: &dyn TtsProvider,
    workdir: &Workdir,
    text: &str,
    voice: &str,
) -> Result<Vec<i16>> {
    let key = hash_parts([provider.settings_key().as_str(), voice, text]);
    let path = workdir.cache_path("tts", &key, "wav")?;
    if !path.exists() {
        let partial = path.with_extension("partial.wav");
        provider.synthesize(text, voice, &partial)?;
        std::fs::rename(&partial, &path)
            .with_context(|| format!("moving speech to {}", path.display()))?;
    }
    tts::read_wav(&path)
}

/// Who speaks a segment: its own voice, else script.md's, else the
/// provider's default.
fn voice_of<'a>(
    segment: &'a Segment,
    script: &'a Script,
    provider: &'a dyn TtsProvider,
) -> &'a str {
    [segment.voice.as_str(), script.front.voice.as_str()]
        .into_iter()
        .find(|voice| !voice.is_empty())
        .unwrap_or_else(|| provider.default_voice())
}

/// Time one scene: speech (or its estimate), cues, visuals, subtitles.
fn time_scene<'a>(
    scene: &'a Scene,
    segment: &Segment,
    script: &Script,
    config: &Config,
    fps: u32,
    speech: Option<(&dyn TtsProvider, &Workdir)>,
) -> Result<Timed<'a>> {
    let voice = match &speech {
        Some((provider, _)) => voice_of(segment, script, *provider).to_string(),
        None => segment.voice.clone(),
    };
    let mut audio: Vec<i16> = vec![0; silence(config.lead_s)];
    let mut at = config.lead_s;
    let mut cue_times = BTreeMap::new();
    let mut subtitles = Vec::new();
    for piece in timing::pieces(&segment.text) {
        if let Some(cue) = &piece.cue {
            cue_times.entry(cue.clone()).or_insert(at);
        }
        if piece.text.is_empty() {
            continue;
        }
        let length = match speech {
            Some((provider, workdir)) => {
                let spoken = timing::apply_lexicon(&piece.text, &script.lexicon);
                let samples = speak(provider, workdir, &spoken, &voice)
                    .with_context(|| format!("speaking segment {}", segment.id))?;
                let length = samples.len() as f64 / f64::from(SAMPLE_RATE);
                audio.extend(samples);
                length
            }
            None => estimate_s(&piece.text, script.front.wpm),
        };
        subtitles.extend(timing::subtitles_for(
            &piece.text,
            at,
            length,
            SUBTITLE_CHARS,
        ));
        at += length;
    }
    let frames = (((at + config.tail_s).max(2.0)) * f64::from(fps)).ceil() as usize;
    let duration = frames as f64 / f64::from(fps);
    if speech.is_some() {
        audio.resize(silence(duration), 0);
    } else {
        audio.clear();
    }
    for visual in &scene.visuals {
        if let Some(cue) = visual
            .sync_to
            .as_deref()
            .and_then(|s| s.strip_prefix("cue:"))
            && !cue_times.contains_key(cue)
        {
            progress::warn(format!(
                "scene {}: visual {} waits for [[cue: {cue}]], which segment {} does not contain; it will share the scene's time instead",
                scene.id, visual.id, segment.id
            ));
        }
    }
    Ok(Timed {
        scene,
        frames,
        duration,
        slots: timing::schedule(scene, &cue_times, duration),
        subtitles,
        audio,
    })
}

/// What one frame needs besides the time.
struct Painter<'a> {
    size: (u32, u32),
    theme: &'a Theme,
    title: &'a str,
    slots: &'a [Slot],
    drawers: &'a [Option<Box<dyn Draw>>],
    /// Subtitles to draw into the frame, when asked for.
    subtitles: Option<&'a [Subtitle]>,
}

impl Painter<'_> {
    fn draw_slot(&self, canvas: &mut Canvas, slot: &Slot, t: f64) {
        if let Some(drawer) = &self.drawers[slot.visual] {
            drawer.draw(
                canvas,
                self.theme,
                t - slot.start,
                (slot.end - slot.start).max(0.1),
            );
        }
    }

    fn frame(&self, t: f64) -> Canvas {
        let mut canvas = Canvas::new(self.size.0, self.size.1);
        canvas.fill(self.theme.bg);
        let active = self.slots.iter().rposition(|slot| slot.start <= t);
        if let Some(index) = active {
            let slot = &self.slots[index];
            let entering = canvas::progress(t, slot.start, ENTRY_S);
            match slot.entry {
                TransitionStyle::Cut => self.draw_slot(&mut canvas, slot, t),
                TransitionStyle::Fade => {
                    self.draw_slot(&mut canvas, slot, t);
                    canvas.wash(self.theme.bg, 1.0 - entering);
                }
                TransitionStyle::Wipe => {
                    // The previous visual stays, frozen, to the right of the edge.
                    if entering < 1.0
                        && let Some(previous) = index.checked_sub(1).map(|i| &self.slots[i])
                    {
                        self.draw_slot(&mut canvas, previous, previous.end);
                    }
                    let mut incoming = Canvas::new(self.size.0, self.size.1);
                    incoming.fill(self.theme.bg);
                    self.draw_slot(&mut incoming, slot, t);
                    canvas.copy_left_of(&incoming, entering * VIRTUAL_W);
                }
            }
        }
        // The scene's title, above everything a visual draws.
        canvas.rect(90.0, 52.0, 6.0, 34.0, self.theme.accent);
        canvas.text(
            112.0,
            80.0,
            self.title,
            30.0,
            Face::UiBold,
            self.theme.muted,
        );
        if let Some(subtitle) = self
            .subtitles
            .and_then(|all| all.iter().find(|s| (s.start..s.end).contains(&t)))
        {
            let lines = wrap(&subtitle.text, 36.0, Face::Ui, VIRTUAL_W - 400.0);
            let height = lines.len() as f32 * 48.0 + 28.0;
            let top = VIRTUAL_H - 40.0 - height;
            let width = lines
                .iter()
                .map(|l| canvas::measure(l, 36.0, Face::Ui))
                .fold(0.0, f32::max)
                + 60.0;
            canvas.round_rect(
                960.0 - width / 2.0,
                top,
                width,
                height,
                12.0,
                canvas::Rgba::rgb(0, 0, 0).alpha(0.72),
            );
            for (i, line) in lines.iter().enumerate() {
                canvas.text_centered(
                    960.0,
                    top + 50.0 + i as f32 * 48.0,
                    line,
                    36.0,
                    Face::Ui,
                    canvas::Rgba::rgb(255, 255, 255),
                );
            }
        }
        canvas
    }
}

/// Draw one frame of a scene at `t` seconds, for tests and stills.
pub fn still(
    scene: &Scene,
    repo: &Repo,
    analysis: &Analysis,
    board: &Storyboard,
    size: (u32, u32),
    duration: f64,
    t: f64,
) -> Result<Canvas> {
    let theme = Theme::from_style(&board.style);
    let context = visuals::Context {
        repo,
        analysis,
        theme: &theme,
    };
    let drawers: Vec<Option<Box<dyn Draw>>> = scene
        .visuals
        .iter()
        .map(|visual| visuals::prepare(visual, &context))
        .collect::<Result<_>>()?;
    let slots = timing::schedule(scene, &BTreeMap::new(), duration);
    let painter = Painter {
        size,
        theme: &theme,
        title: &scene.title,
        slots: &slots,
        drawers: &drawers,
        subtitles: None,
    };
    Ok(painter.frame(t))
}

/// Render the film.
pub fn run(
    workdir: &Workdir,
    config: &Config,
    storyboard_path: &Path,
    script_path: &Path,
    repo_override: Option<&str>,
    options: &Options,
    out: &Path,
) -> Result<Outcome> {
    let started = Instant::now();
    ffmpeg::check()?;

    // Read and validate both files against each other and the repository.
    let board_name = storyboard_path.display().to_string();
    let board_text = std::fs::read_to_string(storyboard_path)
        .with_context(|| format!("reading {board_name}"))?;
    let unchecked = Storyboard::parse(&board_text, &board_name, None)?;
    let repo_spec = repo_override.unwrap_or(&unchecked.repo);
    let repo = Repo::open(repo_spec, &workdir.clones_dir()).with_context(|| {
        format!("opening the repository {repo_spec} (pass --repo to use another location)")
    })?;
    let board = Storyboard::parse(&board_text, &board_name, Some(&repo))?;
    let script_name = script_path.display().to_string();
    let script_text =
        std::fs::read_to_string(script_path).with_context(|| format!("reading {script_name}"))?;
    let mut script = Script::parse(&script_text, &script_name)?;
    // --voice stands in for script.md's `voice:` for this run.
    if let Some(voice) = &options.voice {
        script.front.voice.clone_from(voice);
    }
    if script.front.storyboard_hash != hash_str(&board_text) {
        progress::warn(format!(
            "{board_name} changed since {script_name} was written; if scenes changed, run `git-movie script` again (or `--scene ID`)"
        ));
    }
    for problem in git_movie_core::refs::check_text(&repo, &script_text)? {
        progress::warn(format!("{script_name}: {problem}"));
    }
    let mut problems = Vec::new();
    for segment in &script.segments {
        let Some(scene) = board.scene(&segment.id) else {
            problems.push(format!(
                "{script_name}:{}: segment {} has no scene in {board_name}",
                segment.line, segment.id
            ));
            continue;
        };
        let ids: Vec<&str> = scene.visuals.iter().map(|v| v.id.as_str()).collect();
        for (cue, _) in git_movie_core::refs::cues(&segment.text) {
            if !ids.contains(&cue.as_str()) {
                problems.push(format!(
                    "{script_name}:{}: segment {}: [[cue: {cue}]] names no visual of the scene (its visuals: {})",
                    segment.line,
                    segment.id,
                    ids.join(", ")
                ));
            }
        }
    }
    if !problems.is_empty() {
        bail!("{}", problems.join("\n"));
    }

    // Which scenes, at what size.
    let mut scenes: Vec<&Scene> = match &options.scene {
        Some(id) => vec![board.scene(id).with_context(|| {
            format!(
                "{board_name}: no scene {id}; the scenes are: {}",
                board
                    .scenes
                    .iter()
                    .map(|s| s.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })?],
        None => board.scenes.iter().collect(),
    };
    if options.preview && options.scene.is_none() {
        scenes.truncate(options.preview_scenes.max(1));
    }
    for scene in &scenes {
        if script.segment(&scene.id).is_none() {
            bail!(
                "{script_name}: no segment for scene {}; run `git-movie script {board_name} --scene {}`",
                scene.id,
                scene.id
            );
        }
    }
    let (size, fps, quality) = if options.preview {
        (PREVIEW_SIZE, PREVIEW_FPS, Quality::Preview)
    } else {
        (board.style.size()?, board.style.fps, Quality::Full)
    };

    let provider = if options.no_audio || options.dry_run {
        None
    } else {
        // --tts, else script.md's `tts:`, else config.json.
        let name = options
            .tts
            .as_deref()
            .or(Some(script.front.tts.as_str()).filter(|name| !name.is_empty()));
        Some(tts::provider(&config.tts, name)?)
    };
    if let Some(provider) = &provider {
        let mut voices: Vec<&str> = scenes
            .iter()
            .filter_map(|scene| script.segment(&scene.id))
            .map(|segment| voice_of(segment, &script, provider.as_ref()))
            .collect();
        voices.sort_unstable();
        voices.dedup();
        for voice in voices {
            provider.check(voice)?;
        }
    }

    let filter = Filter::new(&board.exclude, board.redact)?;
    let analysis = analysis::analyze(&repo, &board.range, &filter, config.max_commits, workdir)?;
    let theme = Theme::from_style(&board.style);

    progress::info(format!(
        "film: {} scene(s) at {}x{} {} fps{}",
        scenes.len(),
        size.0,
        size.1,
        fps,
        if options.no_audio { ", no audio" } else { "" }
    ));
    let mut timed = Vec::new();
    for scene in &scenes {
        let segment = script.segment(&scene.id).expect("checked above");
        let speech = provider.as_deref().map(|p| (p, workdir));
        timed.push(time_scene(scene, segment, &script, config, fps, speech)?);
    }
    let total: f64 = timed.iter().map(|t| t.duration).sum();
    let total_frames: usize = timed.iter().map(|t| t.frames).sum();
    progress::info(format!(
        "film: {} of video, {total_frames} frames",
        human_duration(total)
    ));

    if options.dry_run {
        progress::info(
            "film: dry run (lengths estimated from word counts), nothing rendered or written",
        );
        return Ok(Outcome {
            movie: out.to_path_buf(),
            srt: out.with_extension("srt"),
            duration_s: total,
            scenes: timed.len(),
            scenes_rendered: 0,
        });
    }

    // Render each scene to a clip, unless an identical one is cached.
    let style_key = serde_json::to_string(&board.style)?;
    let mut clips = Vec::new();
    let mut rendered = 0;
    for scene_timing in &timed {
        let scene = scene_timing.scene;
        let burned = if options.subtitles {
            format!("{:?}", scene_timing.subtitles)
        } else {
            String::new()
        };
        let key = hash_parts([
            RENDER_VERSION,
            TOOL_VERSION,
            &serde_json::to_string(scene)?,
            &format!("{:?}", scene_timing.slots),
            &scene_timing.frames.to_string(),
            &format!("{size:?}@{fps}/{quality:?}"),
            &style_key,
            &analysis.to_sha,
            &burned,
        ]);
        let clip = workdir.cache_path("clips", &key, "mp4")?;
        if clip.exists() && !options.force {
            progress::info(format!(
                "film: scene {} {:.1}s (cached)",
                scene.id, scene_timing.duration
            ));
            clips.push(clip);
            continue;
        }
        let scene_started = Instant::now();
        let context = visuals::Context {
            repo: &repo,
            analysis: &analysis,
            theme: &theme,
        };
        let drawers: Vec<Option<Box<dyn Draw>>> = scene
            .visuals
            .iter()
            .map(|visual| {
                visuals::prepare(visual, &context)
                    .with_context(|| format!("scene {}, visual {}", scene.id, visual.id))
            })
            .collect::<Result<_>>()?;
        let painter = Painter {
            size,
            theme: &theme,
            title: &scene.title,
            slots: &scene_timing.slots,
            drawers: &drawers,
            subtitles: options
                .subtitles
                .then_some(scene_timing.subtitles.as_slice()),
        };
        let mut encoder = Encoder::start(&clip, size.0, size.1, fps, quality)?;
        let indices: Vec<usize> = (0..scene_timing.frames).collect();
        // Draw a batch in parallel, then write it in order.
        for batch in indices.chunks(rayon::current_num_threads().max(1) * 2) {
            let frames: Vec<Canvas> = batch
                .par_iter()
                .map(|&i| painter.frame(i as f64 / f64::from(fps)))
                .collect();
            for frame in &frames {
                encoder.write(frame.data())?;
            }
        }
        encoder.finish()?;
        rendered += 1;
        progress::info(format!(
            "film: scene {} {:.1}s, {} frames in {}",
            scene.id,
            scene_timing.duration,
            scene_timing.frames,
            human_duration(scene_started.elapsed().as_secs_f64())
        ));
        clips.push(clip);
    }

    // One audio track for the whole film, muxed once.
    let scratch = workdir.root().join("tmp");
    std::fs::create_dir_all(&scratch).with_context(|| format!("creating {}", scratch.display()))?;
    let audio_path = if provider.is_none() {
        None
    } else {
        let path = scratch.join("narration.wav");
        let samples: Vec<i16> = timed.iter().flat_map(|t| t.audio.iter().copied()).collect();
        tts::write_wav(&path, &samples)?;
        Some(path)
    };
    ffmpeg::assemble(&clips, audio_path.as_deref(), out, &scratch)?;

    let mut offset = 0.0;
    let mut subtitles = Vec::new();
    for scene_timing in &timed {
        subtitles.extend(scene_timing.subtitles.iter().map(|s| Subtitle {
            start: s.start + offset,
            end: s.end + offset,
            text: s.text.clone(),
        }));
        offset += scene_timing.duration;
    }
    let srt = out.with_extension("srt");
    std::fs::write(&srt, timing::srt(&subtitles))
        .with_context(|| format!("writing {}", srt.display()))?;

    progress::info(format!(
        "film: wrote {} ({}, {} of {} scene(s) rendered, {} from cache) and {} in {}",
        out.display(),
        human_duration(total),
        rendered,
        timed.len(),
        timed.len() - rendered,
        srt.display(),
        human_duration(started.elapsed().as_secs_f64())
    ));
    Ok(Outcome {
        movie: out.to_path_buf(),
        srt,
        duration_s: total,
        scenes: timed.len(),
        scenes_rendered: rendered,
    })
}
