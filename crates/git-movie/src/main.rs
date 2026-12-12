//! `git-movie`: turn a git repository's history into a narrated MP4.
//!
//! Four stages, each writing a file a person can edit before the next:
//! `storyarc` → `storyboard` → `script` → `film`.

mod configure;
mod doctor;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use git_movie_core::config::{self, Config};
use git_movie_core::git::{RangeSpec, Repo};
use git_movie_core::stage::{Ctx, now_rfc3339};
use git_movie_core::workdir::{Workdir, Written};
use git_movie_core::{llm, parse_duration_s, progress, script, storyarc, storyboard};
use git_movie_render::film;

#[derive(Parser)]
#[command(
    name = "git-movie",
    version,
    about = "Turn a git repository's history into an explanatory, narrated MP4",
    long_about = "Turn a git repository's history into an explanatory, narrated MP4.\n\n\
        Four stages run in order. Each writes a text file you can edit before running the next:\n\n  \
        git-movie storyarc <repo>                    -> storyarc.md      what happened, with evidence\n  \
        git-movie storyboard storyarc.md             -> storyboard.yaml  the scene-by-scene visual plan\n  \
        git-movie script storyboard.yaml             -> script.md        the narration\n  \
        git-movie film storyboard.yaml script.md     -> movie.mp4        the video, with movie.srt\n\n\
        `git-movie all <repo>` runs the chain. `git-movie doctor` checks the environment.\n\
        The repository is only ever read."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

/// Flags every stage takes.
#[derive(Args, Clone)]
struct Common {
    /// Cache and intermediate files.
    #[arg(long, default_value = ".git-movie", value_name = "DIR", global = true)]
    workdir: PathBuf,
    /// The model, as PROVIDER/MODEL from llm.json (a server or subscription, and a model of it).
    /// A provider with one model can be named alone. Default: $GIT_MOVIE_LLM, else "model" in llm.json.
    #[arg(
        long,
        visible_alias = "model",
        value_name = "PROVIDER/MODEL",
        global = true
    )]
    llm: Option<String>,
    /// Print the plan and cost estimates; call no model and write nothing.
    #[arg(long, global = true)]
    dry_run: bool,
    /// More progress detail on stderr.
    #[arg(long, short, global = true)]
    verbose: bool,
    /// Overwrite output files that were edited by hand (default: write FILE.new beside them).
    #[arg(long, global = true)]
    force: bool,
}

/// Which history to read.
#[derive(Args, Clone)]
struct Range {
    /// The repository: a path or a URL (a URL is cloned into the workdir).
    #[arg(long = "repo", value_name = "PATH|URL")]
    repo_flag: Option<String>,
    /// Start after this revision (exclusive). Default: the beginning.
    #[arg(long, value_name = "REV")]
    from: Option<String>,
    /// End at this revision (inclusive). Default: --branch, else HEAD.
    #[arg(long, value_name = "REV")]
    to: Option<String>,
    /// Only commits after this date (combined with --from/--to).
    #[arg(long, value_name = "DATE")]
    since: Option<String>,
    /// Only commits before this date.
    #[arg(long, value_name = "DATE")]
    until: Option<String>,
    /// The branch to read. Default: the checked-out branch.
    #[arg(long)]
    branch: Option<String>,
    /// Only commits touching this path (repeatable; for monorepos).
    #[arg(long, value_name = "PATH")]
    path: Vec<String>,
    /// Glob of paths to leave out of the analysis and never send to the model (repeatable).
    #[arg(long, value_name = "GLOB")]
    exclude: Vec<String>,
    /// Mask emails, credentials and token-shaped strings in everything sent to the model.
    #[arg(long)]
    redact: bool,
}

#[derive(Args, Clone)]
struct FilmArgs {
    /// Text-to-speech provider: say or kokoro. Default: "tts" at the top of
    /// script.md, else "tts.provider" in config.json.
    #[arg(long, value_name = "NAME")]
    tts: Option<String>,
    /// The voice of the provider, for segments that name none. Default:
    /// "voice" at the top of script.md, else "tts.voice" in config.json.
    #[arg(long, value_name = "NAME")]
    voice: Option<String>,
    /// Draw subtitles into the video. The .srt file is written either way.
    #[arg(long)]
    subtitles: bool,
    /// Fast low-resolution render (640x360, 15 fps) of the first scenes.
    #[arg(long)]
    preview: bool,
    /// How many scenes --preview renders.
    #[arg(long, default_value_t = 3, value_name = "N")]
    preview_scenes: usize,
    /// No speech: a silent video timed from word counts.
    #[arg(long)]
    no_audio: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Stage 1: analyse the history and write storyarc.md.
    Storyarc {
        /// The repository: a path or a URL. Same as --repo; default ".".
        repo: Option<String>,
        #[command(flatten)]
        range: Range,
        /// Output file.
        #[arg(long, short, default_value = "storyarc.md", value_name = "FILE")]
        out: PathBuf,
        #[command(flatten)]
        common: Common,
    },
    /// Stage 2: plan the scenes from storyarc.md and write storyboard.yaml.
    Storyboard {
        /// The story arc to plan from.
        #[arg(default_value = "storyarc.md")]
        storyarc: PathBuf,
        /// Use this repository instead of the one storyarc.md names.
        #[arg(long, value_name = "PATH|URL")]
        repo: Option<String>,
        /// Length of the film, e.g. 5m, 90s, 2m30s. Default:
        /// "target_length" in config.json (5m).
        #[arg(long, value_name = "DURATION")]
        target_length: Option<String>,
        #[arg(long, short, default_value = "storyboard.yaml", value_name = "FILE")]
        out: PathBuf,
        #[command(flatten)]
        common: Common,
    },
    /// Stage 3: write the narration for each scene to script.md.
    Script {
        #[arg(default_value = "storyboard.yaml")]
        storyboard: PathBuf,
        #[arg(long, value_name = "PATH|URL")]
        repo: Option<String>,
        /// The voice of the narration.
        #[arg(long, default_value = "documentary", value_parser = script::TONES)]
        tone: String,
        /// Regenerate only this scene's segment; the others are left as they are.
        #[arg(long, value_name = "ID")]
        scene: Option<String>,
        /// The story arc, for context. Default: storyarc.md beside the storyboard.
        #[arg(long, value_name = "FILE")]
        storyarc: Option<PathBuf>,
        #[arg(long, short, default_value = "script.md", value_name = "FILE")]
        out: PathBuf,
        #[command(flatten)]
        common: Common,
    },
    /// Stage 4: render movie.mp4 (and movie.srt) from the storyboard and script.
    Film {
        #[arg(default_value = "storyboard.yaml")]
        storyboard: PathBuf,
        #[arg(default_value = "script.md")]
        script: PathBuf,
        #[arg(long, value_name = "PATH|URL")]
        repo: Option<String>,
        /// Render only this scene.
        #[arg(long, value_name = "ID")]
        scene: Option<String>,
        #[command(flatten)]
        film: FilmArgs,
        #[arg(long, short, default_value = "movie.mp4", value_name = "FILE")]
        out: PathBuf,
        #[command(flatten)]
        common: Common,
    },
    /// Run all four stages. Files you edited by hand are kept and used.
    All {
        /// The repository: a path or a URL. Same as --repo; default ".".
        repo: Option<String>,
        #[command(flatten)]
        range: Range,
        /// Length of the film, e.g. 5m, 90s, 2m30s. Default:
        /// "target_length" in config.json (5m).
        #[arg(long, value_name = "DURATION")]
        target_length: Option<String>,
        #[arg(long, default_value = "documentary", value_parser = script::TONES)]
        tone: String,
        #[command(flatten)]
        film: FilmArgs,
        /// Directory for storyarc.md, storyboard.yaml, script.md, movie.mp4 and movie.srt.
        #[arg(long, short, default_value = ".", value_name = "DIR")]
        out: PathBuf,
        #[command(flatten)]
        common: Common,
    },
    /// Create a small demo repository ("wordbook", 65 commits) to try git-movie on.
    Fixture {
        /// The directory to create; it must not exist or must be empty.
        dir: PathBuf,
    },
    /// Choose the voice, the film length and the model by answering
    /// questions; writes config.json.
    Config,
    /// Check git, ffmpeg, text to speech and the model configuration.
    Doctor {
        /// Write starter config.json and llm.json if they do not exist.
        #[arg(long)]
        init: bool,
        /// Also send the selected model a one-word request.
        #[arg(long)]
        probe: bool,
        #[command(flatten)]
        common: Common,
    },
}

/// What a stage needs that comes from the environment.
struct Session {
    workdir: Workdir,
    home: PathBuf,
    config: Config,
    common: Common,
}

impl Session {
    fn new(common: &Common) -> Result<Session> {
        progress::set_verbose(common.verbose);
        let home = config::home_dir()?;
        Ok(Session {
            workdir: Workdir::new(&common.workdir),
            config: Config::load(&home)?,
            home,
            common: common.clone(),
        })
    }

    fn ctx<'a>(&'a self, model: &'a dyn llm::Llm) -> Ctx<'a> {
        Ctx {
            workdir: &self.workdir,
            home: &self.home,
            config: &self.config,
            llm: model,
            dry_run: self.common.dry_run,
            force: self.common.force,
            generated_at: now_rfc3339(),
        }
    }

    fn model(&self) -> Result<Box<dyn llm::Llm>> {
        llm::connect(&self.home, self.common.llm.as_deref())
    }
}

fn storyarc_options(range: &Range) -> storyarc::Options {
    storyarc::Options {
        range: RangeSpec {
            from: range.from.clone(),
            to: range.to.clone(),
            since: range.since.clone(),
            until: range.until.clone(),
            branch: range.branch.clone(),
            paths: range.path.clone(),
        },
        exclude: range.exclude.clone(),
        redact: range.redact,
    }
}

fn open_repo(positional: &Option<String>, range: &Range, workdir: &Workdir) -> Result<Repo> {
    if let (Some(a), Some(b)) = (positional, &range.repo_flag)
        && a != b
    {
        bail!("the repository was given twice: {a} and --repo {b}");
    }
    let spec = positional
        .as_deref()
        .or(range.repo_flag.as_deref())
        .unwrap_or(".");
    // A relative path is recorded absolute, so later stages find it from anywhere.
    let spec = match std::path::absolute(spec) {
        Ok(path) if Path::new(spec).exists() => path.display().to_string(),
        _ => spec.to_string(),
    };
    Repo::open(&spec, &workdir.clones_dir())
}

fn film_options(args: &FilmArgs, scene: Option<String>, common: &Common) -> film::Options {
    film::Options {
        preview: args.preview,
        preview_scenes: args.preview_scenes,
        scene,
        no_audio: args.no_audio,
        subtitles: args.subtitles,
        tts: args.tts.clone(),
        voice: args.voice.clone(),
        force: common.force,
        dry_run: common.dry_run,
    }
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Storyarc {
            repo,
            range,
            out,
            common,
        } => {
            let session = Session::new(&common)?;
            let repo = open_repo(&repo, &range, &session.workdir)?;
            let model = session.model()?;
            storyarc::run(
                &session.ctx(model.as_ref()),
                &repo,
                &storyarc_options(&range),
                &out,
            )?;
        }
        Command::Storyboard {
            storyarc,
            repo,
            target_length,
            out,
            common,
        } => {
            let session = Session::new(&common)?;
            let model = session.model()?;
            let options = storyboard::Options {
                target_length_s: parse_duration_s(
                    target_length
                        .as_deref()
                        .unwrap_or(&session.config.target_length),
                )?,
            };
            storyboard::run(
                &session.ctx(model.as_ref()),
                &storyarc,
                repo.as_deref(),
                &options,
                &out,
            )?;
        }
        Command::Script {
            storyboard,
            repo,
            tone,
            scene,
            storyarc,
            out,
            common,
        } => {
            let session = Session::new(&common)?;
            let model = session.model()?;
            let options = script::Options {
                tone,
                scene,
                storyarc,
            };
            script::run(
                &session.ctx(model.as_ref()),
                &storyboard,
                repo.as_deref(),
                &options,
                &out,
            )?;
        }
        Command::Film {
            storyboard,
            script,
            repo,
            scene,
            film,
            out,
            common,
        } => {
            let session = Session::new(&common)?;
            let options = film_options(&film, scene, &common);
            film::run(
                &session.workdir,
                &session.config,
                &storyboard,
                &script,
                repo.as_deref(),
                &options,
                &out,
            )?;
        }
        Command::All {
            repo,
            range,
            target_length,
            tone,
            film,
            out,
            common,
        } => {
            let session = Session::new(&common)?;
            let target_length_s = parse_duration_s(
                target_length
                    .as_deref()
                    .unwrap_or(&session.config.target_length),
            )?;
            let repo = open_repo(&repo, &range, &session.workdir)?;
            let model = session.model()?;
            let ctx = session.ctx(model.as_ref());
            std::fs::create_dir_all(&out).with_context(|| format!("creating {}", out.display()))?;
            let (arc, board, narration, movie) = (
                out.join("storyarc.md"),
                out.join("storyboard.yaml"),
                out.join("script.md"),
                out.join("movie.mp4"),
            );
            // A stage that finds its output edited by hand writes FILE.new
            // and the chain goes on with the edited file: the edit wins.
            let kept = |written: Option<Written>| {
                if let Some(Written::Beside(_)) = written {
                    progress::info("all: continuing with your edited file");
                }
            };
            kept(storyarc::run(&ctx, &repo, &storyarc_options(&range), &arc)?);
            if common.dry_run {
                progress::info("all: dry run stops here; later stages depend on the storyarc");
                return Ok(());
            }
            kept(storyboard::run(
                &ctx,
                &arc,
                None,
                &storyboard::Options { target_length_s },
                &board,
            )?);
            let options = script::Options {
                tone,
                scene: None,
                storyarc: Some(arc.clone()),
            };
            kept(script::run(&ctx, &board, None, &options, &narration)?);
            film::run(
                &session.workdir,
                &session.config,
                &board,
                &narration,
                None,
                &film_options(&film, None, &common),
                &movie,
            )?;
        }
        Command::Fixture { dir } => {
            let occupied =
                std::fs::read_dir(&dir).is_ok_and(|mut entries| entries.next().is_some());
            if occupied {
                bail!("{} is not empty; name a new directory", dir.display());
            }
            std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
            git_movie_core::fixture::build(&dir)?;
            println!("created the demo repository in {}", dir.display());
        }
        Command::Config => {
            let home = config::home_dir()?;
            configure::run(
                &home,
                Config::load(&home)?,
                &mut std::io::stdin().lock(),
                &mut std::io::stdout(),
                &|tts, name| git_movie_render::tts::provider(tts, Some(name))?.voices(),
            )?;
        }
        Command::Doctor {
            init,
            probe,
            common,
        } => {
            let session = Session::new(&common)?;
            if !doctor::run(
                &session.home,
                &session.config,
                common.llm.as_deref(),
                init,
                probe,
            )? {
                bail!("doctor found problems (see above)");
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}
