//! The `git-movie` binary from the outside: help, configuration errors,
//! dry runs, and a smoke test that renders a short silent video.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use git_movie_core::fixture;
use git_movie_core::git::{RangeSpec, Repo};
use git_movie_core::script::{Front, Script, Segment};
use git_movie_core::storyboard::{Scene, Storyboard, Style, Visual};
use serde_json::{Value, json};

struct Sandbox {
    tmp: tempfile::TempDir,
}

impl Sandbox {
    fn new() -> Sandbox {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("home")).unwrap();
        Sandbox { tmp }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.tmp.path().join(name)
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_git-movie"))
            .args(args)
            .current_dir(self.tmp.path())
            .env("GIT_MOVIE_HOME", self.path("home"))
            .env_remove("GIT_MOVIE_LLM")
            .output()
            .unwrap()
    }

    /// Build the fixture repository and return its path and commits.
    fn fixture(&self) -> (PathBuf, Vec<git_movie_core::git::Commit>) {
        let dir = self.path("wordbook");
        std::fs::create_dir_all(&dir).unwrap();
        fixture::build(&dir).unwrap();
        let repo = Repo::open(dir.to_str().unwrap(), &self.path("clones")).unwrap();
        let commits = repo.log(&RangeSpec::default()).unwrap();
        (dir, commits)
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn have(program: &str) -> bool {
    Command::new(program)
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success())
}

#[test]
fn help_for_every_command() {
    let sandbox = Sandbox::new();
    let top = sandbox.run(&["--help"]);
    assert!(top.status.success());
    let text = String::from_utf8_lossy(&top.stdout).into_owned();
    for command in ["storyarc", "storyboard", "script", "film", "all", "doctor"] {
        assert!(text.contains(command), "top-level help lists {command}");
        let help = sandbox.run(&[command, "--help"]);
        assert!(help.status.success(), "{command} --help");
        assert!(
            String::from_utf8_lossy(&help.stdout).contains("--workdir"),
            "{command} takes the common flags"
        );
    }
    assert!(text.contains("config"), "top-level help lists config");
    let version = sandbox.run(&["--version"]);
    assert!(String::from_utf8_lossy(&version.stdout).starts_with("git-movie "));
}

#[test]
fn missing_model_configuration_says_what_to_do() {
    let sandbox = Sandbox::new();
    let (repo, _) = sandbox.fixture();
    let output = sandbox.run(&["storyarc", repo.to_str().unwrap()]);
    assert!(!output.status.success());
    let text = stderr(&output);
    assert!(text.contains("llm.json does not exist"), "{text}");
    assert!(text.contains("git-movie doctor --init"), "{text}");
    assert!(!sandbox.path("storyarc.md").exists());
}

#[test]
fn doctor_init_writes_starter_files_once() {
    let sandbox = Sandbox::new();
    let first = sandbox.run(&["doctor", "--init"]);
    let text = String::from_utf8_lossy(&first.stdout).into_owned();
    assert!(
        text.contains("wrote") && text.contains("llm.json"),
        "{text}"
    );
    assert!(
        text.contains("claude-code/claude-sonnet-5"),
        "the starter models are listed: {text}"
    );
    assert!(
        text.contains("selected model: claude-code/claude-sonnet-5 (subscription)"),
        "{text}"
    );
    // A second --init never overwrites.
    std::fs::write(sandbox.path("home/config.json"), "{\"wpm\": 120}").unwrap();
    let second = sandbox.run(&["doctor", "--init"]);
    assert!(String::from_utf8_lossy(&second.stdout).contains("kept"));
    assert_eq!(
        std::fs::read_to_string(sandbox.path("home/config.json")).unwrap(),
        "{\"wpm\": 120}"
    );
}

#[test]
fn storyarc_dry_run_estimates_without_calling_or_writing() {
    let sandbox = Sandbox::new();
    let (repo, _) = sandbox.fixture();
    // Nothing listens on port 9: a call would fail, an estimate does not.
    std::fs::write(
        sandbox.path("home/llm.json"),
        r#"{"model": "local/m", "providers": {"local": {"package": "aisdk:@ai-sdk/openai-compatible",
            "settings": {"baseURL": "http://127.0.0.1:9/v1"}, "models": {"m": {}, "other": {}}}}}"#,
    )
    .unwrap();
    let output = sandbox.run(&["storyarc", repo.to_str().unwrap(), "--dry-run"]);
    let text = stderr(&output);
    assert!(output.status.success(), "{text}");
    assert!(text.contains("llm: local/m (local)"), "{text}");
    assert!(text.contains("65 commits"), "{text}");
    assert!(
        text.contains("LLM call(s)") && text.contains("input"),
        "{text}"
    );
    assert!(text.contains("dry run"), "{text}");
    assert!(!sandbox.path("storyarc.md").exists());

    // --llm picks another model of the same server; an unknown one lists what exists.
    let other = sandbox.run(&[
        "storyarc",
        repo.to_str().unwrap(),
        "--dry-run",
        "--llm",
        "local/other",
    ]);
    assert!(
        stderr(&other).contains("llm: local/other"),
        "{}",
        stderr(&other)
    );
    let unknown = sandbox.run(&[
        "storyarc",
        repo.to_str().unwrap(),
        "--dry-run",
        "--model",
        "local/nope",
    ]);
    assert!(!unknown.status.success());
    assert!(
        stderr(&unknown).contains("local/m, local/other"),
        "{}",
        stderr(&unknown)
    );

    // Without --dry-run the unreachable server is a clear failure, and nothing is written.
    let real = sandbox.run(&["storyarc", repo.to_str().unwrap()]);
    assert!(!real.status.success());
    assert!(
        stderr(&real).contains("http://127.0.0.1:9/v1/chat/completions"),
        "{}",
        stderr(&real)
    );
    assert!(!sandbox.path("storyarc.md").exists());
}

#[test]
fn an_empty_repository_is_a_clear_error() {
    let sandbox = Sandbox::new();
    let empty = sandbox.path("empty");
    std::fs::create_dir_all(&empty).unwrap();
    assert!(
        Command::new("git")
            .arg("-C")
            .arg(&empty)
            .args(["init", "--quiet"])
            .status()
            .unwrap()
            .success()
    );
    std::fs::write(
        sandbox.path("home/llm.json"),
        r#"{"model": "c/m", "providers": {"c": {"package": "claude-cli", "models": {"m": {}}}}}"#,
    )
    .unwrap();
    let output = sandbox.run(&["storyarc", empty.to_str().unwrap(), "--dry-run"]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("has no commits"),
        "{}",
        stderr(&output)
    );
    let missing = sandbox.run(&["storyarc", "no-such-dir", "--dry-run"]);
    assert!(
        stderr(&missing).contains("does not exist"),
        "{}",
        stderr(&missing)
    );
}

fn visual(id: &str, kind: &str, params: Value, sync_to: Option<&str>) -> Visual {
    Visual {
        id: id.into(),
        kind: kind.into(),
        params,
        sync_to: sync_to.map(str::to_string),
        start: None,
        duration: None,
    }
}

/// A two-scene storyboard and script for the fixture, written as a person
/// (or the earlier stages) would leave them.
fn write_film_inputs(sandbox: &Sandbox) -> (PathBuf, PathBuf) {
    let (repo, commits) = sandbox.fixture();
    let sha = |start: &str| {
        commits
            .iter()
            .find(|c| c.subject.starts_with(start))
            .unwrap()
            .sha[..7]
            .to_string()
    };
    let binary = sha("perf(index)");
    let scene = |id: &str, title: &str, visuals: Vec<Visual>| Scene {
        id: id.into(),
        title: title.into(),
        act: "ACT1".into(),
        phase: "P1".into(),
        importance: 3,
        target_duration_s: 6.0,
        narrative_purpose: "p".into(),
        narration_hint: "h".into(),
        evidence: vec![format!("[{binary}]")],
        visuals,
    };
    let board = Storyboard {
        version: 1,
        repo: repo.to_str().unwrap().into(),
        range: RangeSpec::default(),
        to_sha: commits.last().unwrap().sha.clone(),
        exclude: vec![],
        redact: false,
        storyarc_hash: String::new(),
        generated_at: String::new(),
        tool_version: String::new(),
        model: String::new(),
        target_length_s: 12.0,
        style: Style::default(),
        scenes: vec![
            scene(
                "s01",
                "What wordbook is",
                vec![
                    visual(
                        "v1",
                        "title_card",
                        json!({"title": "wordbook", "subtitle": "a word index"}),
                        None,
                    ),
                    visual(
                        "v2",
                        "timeline",
                        json!({"markers": [{"date": "2024-05-06", "label": "server"}]}),
                        Some("cue:v2"),
                    ),
                ],
            ),
            scene(
                "s02",
                "A faster search",
                vec![
                    visual(
                        "v1",
                        "diff_view",
                        json!({"to": binary, "path": "src/index/search.rs"}),
                        None,
                    ),
                    visual("x", "transition", json!({"style": "wipe"}), None),
                    visual(
                        "v2",
                        "algorithm_explainer",
                        json!({"commit": binary, "path": "src/index/search.rs", "lines": [4, 15], "steps": [{"text": "Halve the range.", "lines": [6, 12]}]}),
                        None,
                    ),
                ],
            ),
        ],
    };
    let board_path = sandbox.path("storyboard.yaml");
    let board_text = board.to_yaml().unwrap();
    std::fs::write(&board_path, &board_text).unwrap();
    let segment = |id: &str, title: &str, text: String| Segment {
        id: id.into(),
        title: title.into(),
        voice: String::new(),
        text,
        line: 0,
    };
    let script = Script {
        front: Front {
            storyboard_hash: git_movie_core::hash_str(&board_text),
            tone: "documentary".into(),
            wpm: 150,
            generated_at: String::new(),
            tool_version: String::new(),
            model: String::new(),
            tts: String::new(),
            voice: String::new(),
        },
        lexicon: vec![("wordbook".into(), "word book".into())],
        segments: vec![
            segment(
                "s01",
                "What wordbook is",
                format!(
                    "This is wordbook, a small word index [{binary}]. [[cue: v2]] Here is its history, week by week."
                ),
            ),
            segment(
                "s02",
                "A faster search",
                "The search was rewritten. It now halves the range at every step.".into(),
            ),
        ],
    };
    let script_path = sandbox.path("script.md");
    std::fs::write(&script_path, script.render(&BTreeMap::new()).unwrap()).unwrap();
    (board_path, script_path)
}

fn probe(path: &Path, entries: &str) -> String {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            entries,
            "-of",
            "default=noprint_wrappers=1",
        ])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn the_script_names_the_speech_provider_and_the_flag_overrides_it() {
    let sandbox = Sandbox::new();
    let (board, script) = write_film_inputs(&sandbox);
    let text = std::fs::read_to_string(&script).unwrap();
    assert!(text.contains("\ntts: ''\n"), "{text}");
    std::fs::write(&script, text.replace("\ntts: ''\n", "\ntts: gramophone\n")).unwrap();
    let film = ["film", board.to_str().unwrap(), script.to_str().unwrap()];
    let from_script = stderr(&sandbox.run(&film));
    assert!(
        from_script.contains("unknown TTS provider \"gramophone\""),
        "{from_script}"
    );
    // --voice replaces the script's default voice, and is checked.
    if have("npx") {
        let voice =
            stderr(&sandbox.run(&[&film[..], &["--tts", "kokoro", "--voice", "nobody"]].concat()));
        assert!(voice.contains("kokoro has no voice \"nobody\""), "{voice}");
    }
    let from_flag = stderr(&sandbox.run(&[&film[..], &["--tts", "abacus"]].concat()));
    assert!(
        from_flag.contains("unknown TTS provider \"abacus\""),
        "{from_flag}"
    );
}

#[test]
fn smoke_render_a_short_silent_video() {
    if !have("ffmpeg") || !have("ffprobe") {
        eprintln!("skipped: ffmpeg and ffprobe are needed for the render smoke test");
        return;
    }
    let sandbox = Sandbox::new();
    let (board, script) = write_film_inputs(&sandbox);
    let args = [
        "film",
        board.to_str().unwrap(),
        script.to_str().unwrap(),
        "--no-audio",
        "--preview",
        "--subtitles",
        "--out",
        "out/movie.mp4",
    ];
    let output = sandbox.run(&args);
    let text = stderr(&output);
    assert!(output.status.success(), "{text}");
    assert!(text.contains("2 of 2 scene(s) rendered"), "{text}");

    let movie = sandbox.path("out/movie.mp4");
    assert!(std::fs::metadata(&movie).unwrap().len() > 10_000);
    let video = probe(
        &movie,
        "stream=codec_name,width,height,pix_fmt:format=duration",
    );
    assert!(video.contains("codec_name=h264"), "{video}");
    assert!(
        video.contains("width=640") && video.contains("height=360"),
        "{video}"
    );
    assert!(video.contains("pix_fmt=yuv420p"), "{video}");
    assert!(!video.contains("aac"), "--no-audio: {video}");
    let duration: f64 = video
        .lines()
        .find_map(|l| l.strip_prefix("duration="))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    // 16 words and 12 words at 150 wpm, plus lead and tail per scene.
    assert!((12.0..16.0).contains(&duration), "{duration}");

    let srt = std::fs::read_to_string(sandbox.path("out/movie.srt")).unwrap();
    assert!(srt.starts_with("1\n00:00:00,400 --> "), "{srt}");
    assert!(
        srt.contains("This is wordbook, a small word index."),
        "refs and cues are stripped: {srt}"
    );
    assert!(!srt.contains("[[cue") && !srt.contains('['), "{srt}");

    // Nothing changed: every clip comes from the cache.
    let again = sandbox.run(&args);
    assert!(
        stderr(&again).contains("0 of 2 scene(s) rendered, 2 from cache"),
        "{}",
        stderr(&again)
    );

    // Editing one segment re-renders only its scene.
    let edited = std::fs::read_to_string(&script).unwrap().replace(
        "It now halves the range at every step.",
        "It now halves the range at every step, which is far faster on a large index.",
    );
    std::fs::write(&script, edited).unwrap();
    let after_edit = sandbox.run(&args);
    assert!(
        stderr(&after_edit).contains("1 of 2 scene(s) rendered, 1 from cache"),
        "{}",
        stderr(&after_edit)
    );

    // One scene on its own.
    let one = sandbox.run(&[
        "film",
        board.to_str().unwrap(),
        script.to_str().unwrap(),
        "--no-audio",
        "--preview",
        "--scene",
        "s02",
        "--out",
        "out/s02.mp4",
    ]);
    assert!(one.status.success(), "{}", stderr(&one));
    assert!(sandbox.path("out/s02.mp4").exists());

    // The repository was only read.
    let status = Command::new("git")
        .arg("-C")
        .arg(sandbox.path("wordbook"))
        .args(["status", "--porcelain"])
        .output()
        .unwrap();
    assert!(
        status.stdout.is_empty(),
        "the target repository is untouched"
    );
}

#[test]
fn film_refuses_a_script_that_does_not_match_the_storyboard() {
    let sandbox = Sandbox::new();
    let (board, script) = write_film_inputs(&sandbox);
    let text = std::fs::read_to_string(&script).unwrap();

    std::fs::write(&script, text.replace("[[cue: v2]]", "[[cue: v9]]")).unwrap();
    let output = sandbox.run(&[
        "film",
        board.to_str().unwrap(),
        script.to_str().unwrap(),
        "--no-audio",
        "--dry-run",
    ]);
    assert!(!output.status.success());
    let line = text.lines().position(|l| l.starts_with("## s01")).unwrap() + 1;
    let message = stderr(&output);
    assert!(
        message.contains(&format!(
            "script.md:{line}: segment s01: [[cue: v9]] names no visual"
        )),
        "{message}"
    );

    std::fs::write(
        &script,
        text.replace("## s02: A faster search", "## s07: A faster search"),
    )
    .unwrap();
    let output = sandbox.run(&[
        "film",
        board.to_str().unwrap(),
        script.to_str().unwrap(),
        "--no-audio",
        "--dry-run",
    ]);
    assert!(
        stderr(&output).contains("segment s07 has no scene"),
        "{}",
        stderr(&output)
    );

    // A dry run of valid inputs reports the length and writes nothing.
    std::fs::write(&script, &text).unwrap();
    let output = sandbox.run(&[
        "film",
        board.to_str().unwrap(),
        script.to_str().unwrap(),
        "--dry-run",
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stderr(&output).contains("dry run"), "{}", stderr(&output));
    assert!(!sandbox.path("movie.mp4").exists());
}

#[test]
fn render_with_speech_where_say_exists() {
    let has_say = Command::new("say")
        .args(["-v", "?"])
        .output()
        .is_ok_and(|o| o.status.success());
    if !has_say || !have("ffmpeg") || !have("ffprobe") {
        eprintln!("skipped: speech needs macOS `say`, ffmpeg and ffprobe");
        return;
    }
    let sandbox = Sandbox::new();
    let (board, script) = write_film_inputs(&sandbox);
    let args = [
        "film",
        board.to_str().unwrap(),
        script.to_str().unwrap(),
        "--preview",
        "--out",
        "spoken.mp4",
    ];
    let output = sandbox.run(&args);
    assert!(output.status.success(), "{}", stderr(&output));

    let movie = sandbox.path("spoken.mp4");
    let streams = probe(&movie, "stream=codec_name,codec_type,duration");
    assert!(
        streams.contains("codec_name=h264") && streams.contains("codec_name=aac"),
        "{streams}"
    );
    // Video and audio are the same length, to within a frame or two.
    let durations: Vec<f64> = streams
        .lines()
        .filter_map(|l| l.strip_prefix("duration=")?.trim().parse().ok())
        .collect();
    assert_eq!(durations.len(), 2, "{streams}");
    assert!((durations[0] - durations[1]).abs() < 0.2, "{durations:?}");

    // The timeline is cued by speech: its subtitle starts when the first sentence ends.
    let srt = std::fs::read_to_string(sandbox.path("spoken.srt")).unwrap();
    assert!(srt.contains("Here is its history, week by week."), "{srt}");

    // Speech is cached: a second run synthesizes nothing new and renders nothing.
    let spoken = std::fs::read_dir(sandbox.path(".git-movie/cache/tts"))
        .unwrap()
        .count();
    let again = sandbox.run(&args);
    assert!(
        stderr(&again).contains("0 of 2 scene(s) rendered"),
        "{}",
        stderr(&again)
    );
    assert_eq!(
        std::fs::read_dir(sandbox.path(".git-movie/cache/tts"))
            .unwrap()
            .count(),
        spoken
    );
}

#[test]
fn fixture_creates_a_demo_repository_and_refuses_a_used_directory() {
    let sandbox = Sandbox::new();
    let output = sandbox.run(&["fixture", "demo"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let log = Command::new("git")
        .arg("-C")
        .arg(sandbox.path("demo"))
        .args(["rev-list", "--count", "HEAD"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&log.stdout).trim(), "65");
    let again = sandbox.run(&["fixture", "demo"]);
    assert!(!again.status.success());
    assert!(
        stderr(&again).contains("is not empty"),
        "{}",
        stderr(&again)
    );
}
