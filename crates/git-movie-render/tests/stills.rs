//! Draw every visual kind against the fixture repository and check that
//! each one puts something on screen. Set `GIT_MOVIE_STILLS=DIR` to keep
//! the frames as PNGs for a look.

use std::collections::HashSet;

use git_movie_core::analysis;
use git_movie_core::filter::Filter;
use git_movie_core::fixture;
use git_movie_core::git::{RangeSpec, Repo};
use git_movie_core::storyboard::{Scene, Storyboard, Style, Visual};
use git_movie_core::workdir::Workdir;
use git_movie_render::film;
use serde_json::{Value, json};

fn scene(id: &str, kind: &str, params: Value) -> Scene {
    Scene {
        id: id.into(),
        title: format!("{kind} in the fixture"),
        act: "ACT1".into(),
        phase: String::new(),
        importance: 3,
        target_duration_s: 10.0,
        narrative_purpose: "p".into(),
        narration_hint: "h".into(),
        evidence: vec![],
        visuals: vec![Visual {
            id: "v1".into(),
            kind: kind.into(),
            params,
            sync_to: None,
            start: None,
            duration: None,
        }],
    }
}

#[test]
fn every_visual_kind_draws() {
    let tmp = tempfile::tempdir().unwrap();
    let repo_dir = tmp.path().join("wordbook");
    std::fs::create_dir_all(&repo_dir).unwrap();
    fixture::build(&repo_dir).unwrap();
    let workdir = Workdir::new(tmp.path().join("work"));
    let repo = Repo::open(repo_dir.to_str().unwrap(), &workdir.clones_dir()).unwrap();
    let commits = repo.log(&RangeSpec::default()).unwrap();
    let sha = |start: &str| {
        commits
            .iter()
            .find(|c| c.subject.starts_with(start))
            .unwrap()
            .sha[..7]
            .to_string()
    };
    let (first, binary, removal) = (
        sha("feat(index): add the word index"),
        sha("perf(index)"),
        sha("refactor!"),
    );
    let filter = Filter::new(&[], false).unwrap();
    let a = analysis::analyze(&repo, &RangeSpec::default(), &filter, 20_000, &workdir).unwrap();

    let scenes = vec![
        scene(
            "s01",
            "title_card",
            json!({"title": "wordbook", "subtitle": "How a word index became a server"}),
        ),
        scene(
            "s02",
            "text_card",
            json!({"heading": "Three things changed", "lines": ["The search became a binary search", "A server arrived", "The CLI was removed"]}),
        ),
        scene(
            "s03",
            "timeline",
            json!({
                "markers": [{"date": "2024-04-22", "label": "binary search"}, {"date": "2024-08-12", "label": "CLI removed"}],
                "phases": [{"start": "2024-01-01", "end": "2024-04-25", "label": "The index"}, {"start": "2024-05-06", "end": "2024-08-14", "label": "The server"}]
            }),
        ),
        scene(
            "s04",
            "code_view",
            json!({"commit": binary, "path": "src/index/search.rs", "lines": [1, 21], "highlight": [[6, 12]],
            "annotations": [{"line": 7, "text": "The midpoint, written to avoid overflow."}, {"line": 19, "text": "Insertion keeps the index sorted."}]}),
        ),
        scene(
            "s05",
            "diff_view",
            json!({"to": binary, "path": "src/index/search.rs"}),
        ),
        scene(
            "s06",
            "code_morph",
            json!({"path": "src/index/search.rs", "symbol": "find", "steps": [{"commit": first, "label": "linear scan"}, {"commit": binary, "label": "binary search"}]}),
        ),
        scene(
            "s07",
            "algorithm_explainer",
            json!({"commit": binary, "path": "src/index/search.rs", "lines": [4, 15], "steps": [
                {"text": "Start with the whole index as the range.", "lines": [5, 5]},
                {"text": "Look at the middle entry and compare it with the word.", "lines": [7, 8]},
                {"text": "Keep only the half that can still hold the word.", "lines": [9, 11]}
            ]}),
        ),
        scene(
            "s08",
            "feature_lifeline",
            json!({"features": [
                {"name": "Word index", "start": "2024-01-01", "intensified": ["2024-04-22"]},
                {"name": "CLI", "start": "2024-01-10", "end": "2024-08-12"},
                {"name": "HTTP server", "start": "2024-05-06", "intensified": ["2024-07-15"]}
            ]}),
        ),
        scene(
            "s09",
            "stats_counter",
            json!({"stats": [{"label": "commits", "metric": "commits"}, {"label": "authors", "metric": "authors"}, {"label": "lines added", "metric": "lines_added"}, {"label": "first release", "value": "0.1.0"}]}),
        ),
        scene("s10", "quote_commit_message", json!({"commit": removal})),
        scene("s11", "churn_heatmap", json!({"top": 5})),
        scene(
            "s12",
            "code_morph",
            json!({"path": "src/cli/main.rs", "steps": [{"commit": sha("feat(cli): add index command 3 "), "label": "a small CLI"}, {"commit": sha("feat(cli): add index command 12"), "label": "it grows"}, {"commit": removal, "label": "removed"}]}),
        ),
    ];
    let board = Storyboard {
        version: 1,
        repo: repo_dir.to_str().unwrap().into(),
        range: RangeSpec::default(),
        to_sha: a.to_sha.clone(),
        exclude: vec![],
        redact: false,
        storyarc_hash: String::new(),
        generated_at: String::new(),
        tool_version: String::new(),
        model: String::new(),
        target_length_s: 100.0,
        style: Style::default(),
        scenes,
    };
    // The storyboard this test draws is itself valid.
    Storyboard::parse(&board.to_yaml().unwrap(), "stills.yaml", Some(&repo)).unwrap();

    let keep = std::env::var_os("GIT_MOVIE_STILLS").map(std::path::PathBuf::from);
    if let Some(dir) = &keep {
        std::fs::create_dir_all(dir).unwrap();
    }
    for scene in &board.scenes {
        let mut frames = Vec::new();
        for (name, t) in [("start", 0.0), ("mid", 5.0), ("end", 9.9)] {
            let canvas = film::still(scene, &repo, &a, &board, (960, 540), 10.0, t).unwrap();
            if let Some(dir) = &keep {
                canvas
                    .save_png(
                        &dir.join(format!("{}-{}-{name}.png", scene.id, scene.visuals[0].kind)),
                    )
                    .unwrap();
            }
            frames.push(canvas);
        }
        // A settled frame uses several colours over a real area.
        let end = frames.last().unwrap();
        let background = &end.data()[..4];
        let inked = end.data().chunks(4).filter(|p| *p != background).count();
        let colors: HashSet<&[u8]> = end.data().chunks(4).collect();
        assert!(inked > 4_000, "{}: only {inked} pixels drawn", scene.id);
        assert!(colors.len() >= 3, "{}: {} colours", scene.id, colors.len());
        // Animation: the first frame differs from the settled one.
        assert!(
            frames[0].data() != end.data(),
            "{}: nothing animates",
            scene.id
        );
    }
}
