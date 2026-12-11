//! Stages 1-3 end to end on the fixture repository, with a scripted model.
//!
//! The fixture's commits have fixed dates and authors, so its shas, and
//! therefore the generated files, are the same on every machine.
//! Regenerate the golden file with `UPDATE_GOLDEN=1 cargo test`.

use std::path::{Path, PathBuf};

use git_movie_core::config::Config;
use git_movie_core::git::{Commit, RangeSpec, Repo};
use git_movie_core::llm::{FakeLlm, Request};
use git_movie_core::script::{self, Script};
use git_movie_core::stage::Ctx;
use git_movie_core::storyarc::{self, StoryArc};
use git_movie_core::storyboard::{self, Storyboard};
use git_movie_core::workdir::{Workdir, Written};
use git_movie_core::{fixture, refs};
use serde_json::json;

struct World {
    _tmp: tempfile::TempDir,
    repo_dir: PathBuf,
    out: PathBuf,
    workdir: Workdir,
    home: PathBuf,
    config: Config,
    commits: Vec<Commit>,
}

fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let repo_dir = tmp.path().join("wordbook");
    std::fs::create_dir_all(&repo_dir).unwrap();
    fixture::build(&repo_dir).unwrap();
    let workdir = Workdir::new(tmp.path().join("work"));
    let repo = Repo::open(repo_dir.to_str().unwrap(), &workdir.clones_dir()).unwrap();
    let commits = repo.log(&RangeSpec::default()).unwrap();
    World {
        out: tmp.path().join("out"),
        home: tmp.path().join("home"),
        repo_dir,
        workdir,
        config: Config::default(),
        commits,
        _tmp: tmp,
    }
}

impl World {
    fn sha(&self, subject_start: &str) -> String {
        let commit = self
            .commits
            .iter()
            .find(|c| c.subject.starts_with(subject_start))
            .unwrap_or_else(|| panic!("no commit starting {subject_start:?}"));
        commit.sha[..7].to_string()
    }

    fn repo(&self) -> Repo {
        Repo::open(self.repo_dir.to_str().unwrap(), &self.workdir.clones_dir()).unwrap()
    }

    fn ctx<'a>(&'a self, llm: &'a dyn git_movie_core::llm::Llm) -> Ctx<'a> {
        Ctx {
            workdir: &self.workdir,
            home: &self.home,
            config: &self.config,
            llm,
            dry_run: false,
            force: false,
            generated_at: "2024-09-01T00:00:00Z".to_string(),
        }
    }

    /// A model that answers every template from the fixture's real shas.
    fn model(&self) -> FakeLlm<impl Fn(&Request, &str) -> String + Send + Sync + use<>> {
        let first = self.sha("feat(index): add the word index");
        let binary = self.sha("perf(index): replace the linear search");
        let server = self.sha("feat(server): add route group 1");
        let removal = self.sha("refactor!: remove the CLI");
        FakeLlm::new(move |request, user| {
            let name = request.template.split('@').next().unwrap();
            match name {
                "storyarc-map" => {
                    // Cite the first commit of the chunk it was shown.
                    let sha = user
                        .lines()
                        .find_map(|l| l.split(' ').next().filter(|w| w.len() == 7 && w.chars().all(|c| c.is_ascii_hexdigit())))
                        .expect("a commit line");
                    json!({
                        "summary": "Work on the word index and its tools.",
                        "themes": ["index"],
                        "features": [{"name": "Word index", "change": "introduced", "note": "first version", "evidence": [format!("[{sha}]")]}],
                        "notable_commits": [{"ref": format!("[{sha}]"), "why": "opens the slice"}]
                    })
                }
                "storyarc-algorithms" => json!({"algorithms": [{
                    "title": "Binary search over the sorted index",
                    "path": "src/index/search.rs", "start_line": 4, "end_line": 15,
                    "reason": "It is the lookup every query goes through.",
                    "summary": "It halves the sorted index until the word is found or the range is empty."
                }]}),
                "storyarc-reduce" => json!({
                    "purpose": {"text": "wordbook keeps an index of words and serves lookups over HTTP.", "evidence": [format!("[README.md@{removal}]")], "shift": "From a library to a server."},
                    "phases": [
                        {"id": "P1", "name": "The index", "start": "2024-01-01", "end": "2024-04-25", "theme": "Build the index and a CLI.", "modules": ["src/index", "src/cli"], "features": ["Word index"], "evidence": [format!("[{first}]")]},
                        {"id": "P2", "name": "The server", "start": "2024-05-06", "end": "2024-08-14", "theme": "Serve the index over HTTP.", "modules": ["src/server"], "features": ["HTTP server"], "evidence": [format!("[{server}]")]}
                    ],
                    "features": [
                        {"id": "F1", "name": "Search", "description": "Find a word in the index.", "introduced": format!("2024-01-01 [{first}]"), "intensified": [], "changed": [format!("2024-04-22 [{binary}] linear search replaced by binary search")], "removed": "", "evidence": [format!("[{first}]"), format!("[{binary}]")]},
                        {"id": "F2", "name": "CLI", "description": "Index commands.", "introduced": format!("2024-01-10 [{first}]"), "intensified": [], "changed": [], "removed": format!("2024-08-12 [{removal}]"), "evidence": [format!("[{removal}]")]}
                    ],
                    "turning_points": [{"id": "T1", "title": "From library to server", "date": "2024-05-06", "before": "A library with a CLI.", "after": "(inference) The server appears to become the product.", "inference": true, "evidence": [format!("[{server}]"), format!("[{removal}]")]}],
                    "bursts": [{"id": "B1", "what": "Documentation push", "when": "2024-07-15", "why": "(inference) Likely preparing the server for users.", "evidence": [format!("[{server}]")]}],
                    "trends": [{"id": "R1", "what": "Server work", "direction": "rising", "why": "The server takes over the churn.", "evidence": [format!("[{server}]")]}],
                    "narrative_arc": [
                        {"id": "ACT1", "title": "A word index", "phases": ["P1"], "summary": "A small library takes shape."},
                        {"id": "ACT2", "title": "A server", "phases": ["P2"], "summary": "The project turns into a service."}
                    ],
                    "facts": ["65 commits by 4 authors."],
                    "inferences": ["(inference) The CLI was removed because the server replaced it."],
                    "caveats": ["A short history."]
                }),
                "storyboard" => json!({"scenes": [
                    {"id": "s01", "title": "What wordbook is", "act": "ACT1", "phase": "P1", "importance": 2,
                     "narrative_purpose": "Know what the project is.", "narration_hint": "Introduce wordbook.",
                     "evidence": [format!("[{first}]")],
                     "visuals": [
                        {"id": "v1", "kind": "title_card", "params": {"title": "wordbook", "subtitle": "a word index"}},
                        {"id": "v2", "kind": "timeline", "params": {"markers": [{"date": "2024-05-06", "label": "server"}]}, "sync_to": "cue:v2"}
                     ]},
                    {"id": "s02", "title": "A faster search", "act": "ACT1", "phase": "P1", "importance": 4,
                     "narrative_purpose": "See the search change.", "narration_hint": "Explain the binary search.",
                     "evidence": [format!("[src/index/search.rs:4-15@{binary}]")],
                     "visuals": [
                        {"id": "v1", "kind": "diff_view", "params": {"to": binary, "path": "src/index/search.rs"}},
                        {"id": "v2", "kind": "algorithm_explainer", "params": {"commit": binary, "path": "src/index/search.rs", "lines": [4, 15],
                            "steps": [{"text": "Keep a low and a high bound.", "lines": [5, 5]}, {"text": "Halve the range each time.", "lines": [6, 12]}]}, "sync_to": "cue:v2"},
                        {"id": "v3", "kind": "code_morph", "params": {"path": "src/index/search.rs", "symbol": "find", "steps": [{"commit": first, "label": "linear"}, {"commit": binary, "label": "binary"}]}}
                     ]},
                    {"id": "s03", "title": "The server takes over", "act": "ACT2", "phase": "P2", "importance": 3,
                     "narrative_purpose": "See the pivot.", "narration_hint": "The CLI goes, the server stays.",
                     "evidence": [format!("[{removal}]")],
                     "visuals": [
                        {"id": "v1", "kind": "feature_lifeline", "params": {"features": [{"name": "CLI", "start": "2024-01-10", "end": "2024-08-12"}, {"name": "Server", "start": "2024-05-06", "intensified": ["2024-07-15"]}]}},
                        {"id": "v2", "kind": "quote_commit_message", "params": {"commit": removal}},
                        {"id": "v3", "kind": "stats_counter", "params": {"stats": [{"label": "commits", "metric": "commits"}, {"label": "authors", "metric": "authors"}]}}
                     ]}
                ]}),
                "script-scene" => {
                    // Write as many words as the prompt asks for, with the cues it requires.
                    let number_after = |marker: &str| -> usize {
                        let rest = &request.system[request.system.find(marker).unwrap() + marker.len()..];
                        rest.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap()
                    };
                    let words = number_after("Aim for about ");
                    let cues = request.system.split("Required cues: ").nth(1).unwrap().split('.').next().unwrap();
                    // Start with the scene id so that no two narrations overlap.
                    let id = user.lines().find_map(|l| l.strip_prefix("id: ")).expect("scene id");
                    let mut narration = format!("{id} {}", "word ".repeat(words / 2 - 1));
                    narration.push_str(&format!("[{first}]. "));
                    if cues != "none" {
                        for cue in cues.split(", ") {
                            narration.push_str(&format!("[[cue: {cue}]] "));
                        }
                    }
                    narration.push_str(&"more ".repeat(words - words / 2));
                    json!({"narration": narration.trim(), "lexicon": [{"term": "wordbook", "say": "word book"}]})
                }
                other => panic!("unexpected template {other}"),
            }
            .to_string()
        })
    }
}

fn written(result: Option<Written>) -> PathBuf {
    match result.expect("not a dry run") {
        Written::InPlace(path) => path,
        Written::Beside(path) => panic!("unexpectedly diverted to {}", path.display()),
    }
}

fn golden(name: &str, actual: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "{} is missing: run UPDATE_GOLDEN=1 cargo test",
            path.display()
        )
    });
    assert!(
        expected == actual,
        "{name} differs from the golden file. Run UPDATE_GOLDEN=1 cargo test and review the diff.\n--- actual ---\n{actual}"
    );
}

#[test]
fn storyarc_storyboard_script_on_the_fixture() {
    let w = world();
    let llm = w.model();
    let ctx = w.ctx(&llm);
    let repo = w.repo();
    let arc_path = w.out.join("storyarc.md");
    let board_path = w.out.join("storyboard.yaml");
    let script_path = w.out.join("script.md");

    // Stage 1.
    let arc_out =
        written(storyarc::run(&ctx, &repo, &storyarc::Options::default(), &arc_path).unwrap());
    let arc_text = std::fs::read_to_string(&arc_out).unwrap();
    let arc = StoryArc::parse(&arc_text, "storyarc.md").unwrap();
    assert_eq!(arc.items("Phases").len(), 2);
    assert_eq!(arc.algorithms().len(), 1);
    assert!(arc_text.contains("- kind: inference"));
    assert_eq!(
        refs::check_text(&repo, &arc_text).unwrap(),
        Vec::<String>::new(),
        "every ref holds"
    );
    golden(
        "storyarc.md",
        &arc_text.replace(w.repo_dir.to_str().unwrap(), "<repo>"),
    );

    // A second run asks the model nothing and writes the same bytes.
    let calls = llm.call_count();
    written(storyarc::run(&ctx, &repo, &storyarc::Options::default(), &arc_path).unwrap());
    assert_eq!(llm.call_count(), calls, "every reply came from the cache");
    assert_eq!(std::fs::read_to_string(&arc_path).unwrap(), arc_text);

    // Stage 2.
    let options = storyboard::Options {
        target_length_s: 90.0,
    };
    let board_out = written(storyboard::run(&ctx, &arc_path, None, &options, &board_path).unwrap());
    let board_text = std::fs::read_to_string(&board_out).unwrap();
    let board = Storyboard::parse(&board_text, "storyboard.yaml", Some(&repo)).unwrap();
    assert_eq!(board.scenes.len(), 3);
    // Time follows importance (2 : 4 : 3 of 90 s), not commit counts.
    let seconds: Vec<f64> = board.scenes.iter().map(|s| s.target_duration_s).collect();
    assert_eq!(seconds, vec![20.0, 40.0, 30.0]);
    assert_eq!(board.style.resolution, "1920x1080");

    // Stage 3.
    let options = script::Options {
        tone: "documentary".into(),
        scene: None,
        storyarc: None,
    };
    let script_out = written(script::run(&ctx, &board_path, None, &options, &script_path).unwrap());
    let script_text = std::fs::read_to_string(&script_out).unwrap();
    let parsed = Script::parse(&script_text, "script.md").unwrap();
    assert_eq!(
        parsed
            .segments
            .iter()
            .map(|s| s.id.as_str())
            .collect::<Vec<_>>(),
        vec!["s01", "s02", "s03"]
    );
    assert!(parsed.segments[0].text.contains("[[cue: v2]]"));
    assert_eq!(
        parsed.lexicon,
        vec![("wordbook".to_string(), "word book".to_string())]
    );
    // 20 s at 150 wpm is 50 words.
    assert_eq!(script::word_count(&parsed.segments[0].text), 50);
}

#[test]
fn one_scene_regeneration_keeps_hand_edits_elsewhere() {
    let w = world();
    let llm = w.model();
    let ctx = w.ctx(&llm);
    let repo = w.repo();
    let (arc, board, script_path) = (
        w.out.join("storyarc.md"),
        w.out.join("storyboard.yaml"),
        w.out.join("script.md"),
    );
    storyarc::run(&ctx, &repo, &storyarc::Options::default(), &arc).unwrap();
    storyboard::run(
        &ctx,
        &arc,
        None,
        &storyboard::Options {
            target_length_s: 90.0,
        },
        &board,
    )
    .unwrap();
    let full = script::Options {
        tone: "documentary".into(),
        scene: None,
        storyarc: None,
    };
    script::run(&ctx, &board, None, &full, &script_path).unwrap();

    // The stage's own check refuses unknown, missing and trailing cues.
    let board_now = Storyboard::parse(
        &std::fs::read_to_string(&board).unwrap(),
        "storyboard.yaml",
        Some(&repo),
    )
    .unwrap();
    let s01_scene = &board_now.scenes[0];
    let words = "word ".repeat(50);
    let check = |text: String| script::check_narration(&repo, s01_scene, &text, 150).join("\n");
    assert_eq!(check(format!("{words} [[cue: v2]] and more.")), "");
    assert!(check(format!("{words} and more.")).contains("must contain the marker [[cue: v2]]"));
    assert!(
        check(format!("{words} [[cue: v7]] [[cue: v2]] more."))
            .contains("[[cue: v7]] names no visual")
    );
    assert!(check(format!("{words} [[cue: v2]]")).contains("is at the very end"));
    assert!(
        check(format!("{words} [[cue: v2]] more [0000000]."))
            .contains("commit 0000000 does not exist")
    );
    assert!(check("Too short. [[cue: v2]] Really.".to_string()).contains("write about 50"));

    // A person rewrites s01.
    let original = std::fs::read_to_string(&script_path).unwrap();
    let s01 = Script::parse(&original, "script.md").unwrap().segments[0]
        .text
        .clone();
    let edited = original.replace(&s01, "My own opening line. [[cue: v2]] And the timeline.");
    std::fs::write(&script_path, &edited).unwrap();

    // Regenerating s02 goes in place and leaves the edit alone.
    let one = |id: &str| script::Options {
        tone: "documentary".into(),
        scene: Some(id.into()),
        storyarc: None,
    };
    let calls = llm.call_count();
    let out = script::run(&ctx, &board, None, &one("s02"), &script_path)
        .unwrap()
        .unwrap();
    assert_eq!(out, Written::InPlace(script_path.clone()));
    assert_eq!(
        llm.call_count(),
        calls + 1,
        "one scene, asked afresh despite the cache"
    );
    let after =
        Script::parse(&std::fs::read_to_string(&script_path).unwrap(), "script.md").unwrap();
    assert_eq!(
        after.segments[0].text,
        "My own opening line. [[cue: v2]] And the timeline."
    );

    // Regenerating the edited s01 is diverted to .new...
    let out = script::run(&ctx, &board, None, &one("s01"), &script_path)
        .unwrap()
        .unwrap();
    assert!(matches!(out, Written::Beside(_)), "{out:?}");
    let kept = Script::parse(&std::fs::read_to_string(&script_path).unwrap(), "script.md").unwrap();
    assert_eq!(
        kept.segments[0].text,
        "My own opening line. [[cue: v2]] And the timeline."
    );

    // ...and so is a full run, until --force.
    let out = script::run(&ctx, &board, None, &full, &script_path)
        .unwrap()
        .unwrap();
    assert!(matches!(out, Written::Beside(_)));
    let forced = Ctx {
        force: true,
        ..w.ctx(&llm)
    };
    let out = script::run(&forced, &board, None, &full, &script_path)
        .unwrap()
        .unwrap();
    assert_eq!(out, Written::InPlace(script_path.clone()));
    assert!(
        !std::fs::read_to_string(&script_path)
            .unwrap()
            .contains("My own opening line")
    );
}

#[test]
fn dry_run_calls_nothing_and_writes_nothing() {
    let w = world();
    let llm = w.model();
    let ctx = Ctx {
        dry_run: true,
        ..w.ctx(&llm)
    };
    let arc = w.out.join("storyarc.md");
    assert!(
        storyarc::run(&ctx, &w.repo(), &storyarc::Options::default(), &arc)
            .unwrap()
            .is_none()
    );
    assert_eq!(llm.call_count(), 0);
    assert!(!arc.exists());
}

#[test]
fn hand_edits_with_bad_refs_are_reported_with_lines() {
    let w = world();
    let llm = w.model();
    let ctx = w.ctx(&llm);
    let repo = w.repo();
    let (arc, board) = (w.out.join("storyarc.md"), w.out.join("storyboard.yaml"));
    storyarc::run(&ctx, &repo, &storyarc::Options::default(), &arc).unwrap();

    // A dangling ref in an edited storyarc is a warning, found with its line.
    let text = std::fs::read_to_string(&arc)
        .unwrap()
        .replace("## Phases\n", "## Phases\n\nSee [0000000].\n");
    let warnings = storyarc::dangling_refs(&repo, &text, "storyarc.md").unwrap();
    let line = text.lines().position(|l| l == "See [0000000].").unwrap() + 1;
    assert_eq!(
        warnings,
        vec![format!(
            "storyarc.md: line {line}: [0000000]: commit 0000000 does not exist"
        )]
    );

    // In a storyboard, a bad line range fails loudly, naming the scene and its line.
    storyboard::run(
        &ctx,
        &arc,
        None,
        &storyboard::Options {
            target_length_s: 90.0,
        },
        &board,
    )
    .unwrap();
    let good = std::fs::read_to_string(&board).unwrap();
    let broken = good.replace("- 4\n      - 15", "- 4\n      - 150");
    assert_ne!(
        good, broken,
        "the fixture storyboard has the explainer's line range"
    );
    let err = Storyboard::parse(&broken, "storyboard.yaml", Some(&repo))
        .unwrap_err()
        .to_string();
    let scene_line = broken
        .lines()
        .position(|l| l.trim() == "- id: s02")
        .unwrap()
        + 1;
    assert!(
        err.contains(&format!(
            "storyboard.yaml:{scene_line}: scene s02, visual v2"
        )),
        "{err}"
    );
    assert!(err.contains("lines 4-150 are outside"), "{err}");

    // A schema violation is located the same way.
    let broken = good.replace("kind: quote_commit_message", "kind: quote_commit");
    let err = Storyboard::parse(&broken, "storyboard.yaml", Some(&repo))
        .unwrap_err()
        .to_string();
    let scene_line = broken
        .lines()
        .position(|l| l.trim() == "- id: s03")
        .unwrap()
        + 1;
    assert!(
        err.contains(&format!("storyboard.yaml:{scene_line}: scene s03")),
        "{err}"
    );

    // YAML syntax errors carry the parser's line.
    let err = Storyboard::parse("version: 1\nscenes: [\n", "storyboard.yaml", None)
        .unwrap_err()
        .to_string();
    assert!(err.starts_with("storyboard.yaml:"), "{err}");
}

#[test]
fn a_model_that_cites_a_missing_commit_is_retried_then_refused() {
    let w = world();
    let good = w.model();
    let bad = FakeLlm::new(move |request, user| {
        if request.template.starts_with("storyarc-map") {
            json!({"summary": "s", "themes": [], "features": [], "notable_commits": [{"ref": "[1234567]", "why": "invented"}]}).to_string()
        } else {
            (good.answer)(request, user)
        }
    });
    let err = storyarc::run(
        &w.ctx(&bad),
        &w.repo(),
        &storyarc::Options::default(),
        &w.out.join("storyarc.md"),
    )
    .unwrap_err();
    let message = format!("{err:#}");
    assert!(
        message.contains("commit 1234567 does not exist"),
        "{message}"
    );
    assert!(!w.out.join("storyarc.md").exists());
}
