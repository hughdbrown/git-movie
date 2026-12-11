# Task: Build `git-movie`, a CLI suite that turns a git repository's history into an explanatory MP4

You are a senior engineer. Build a production-quality, well-tested command-line application suite called `git-movie`. Before writing code, read this whole spec. Then write a short DESIGN.md that lists your decisions, open questions, and assumptions. Then implement.

## 1. Purpose

Given a git repository and a selected range of its history, `git-movie` produces a narrated video that explains:

1. The product's **purpose**: what it is and who it is for.
2. Its **features**, as implemented through commits: when each appeared, grew, changed, or was removed.
3. The **direction of development** over the selected period. This covers:
   - shifts in focus or pivots
   - new or novel focuses that emerge
   - features that become more prominent or central
   - features that intensify over a short burst
   - long-term trends and themes (for example refactoring phases, stabilization, performance work, a testing push, a migration)
4. **Important algorithms and methods** in the code, explained in plain language and shown on screen.

## 2. Architecture: a four-stage pipeline of human-editable text files

The stages run in order. Each stage reads the previous stage's file (and the repo where needed) and writes one text file. **The files are the contract between stages.** A human must be able to open, edit, and re-run any later stage on the edited file.

```
git-movie storyarc     <repo>            -> storyarc.md
git-movie storyboard   storyarc.md       -> storyboard.yaml
git-movie script       storyboard.yaml   -> script.md
git-movie film         storyboard.yaml + script.md -> movie.mp4
```

Also provide `git-movie all <repo>` to run the full chain. Provide `git-movie --help` and per-subcommand help.

### Common requirements
- Common flags: `--repo PATH|URL`, `--from REV`, `--to REV`, `--since DATE`, `--until DATE`, `--branch`, `--out FILE`, `--workdir DIR` (cache and intermediates), `--model`, `--dry-run`, `--verbose`, `--force`.
- The commit range defaults to the full history of the default branch. For very large repos, sample or cluster intelligently and say so in the output.
- **Edit-safety:** if the user edited an output file, do not overwrite it silently. Detect this with a stored hash and require `--force`, or write a `.new` file beside it.
- **Provenance:** every claim in the narrative files must reference evidence, such as commit SHAs, file paths, and line ranges. Use short refs like `[a1b2c3d]` and `[src/x.py:40-88@a1b2c3d]`. Validate that the refs exist, and warn on dangling refs after a human edit.
- **Determinism and caching:** cache git analysis and LLM calls by content hash in `--workdir`. Re-runs must be cheap and must give the same results for the same inputs where possible.
- Each stage validates its input file with a clear error message that includes the line number.
- Write progress and cost estimates (tokens, time) to stderr.
- Never modify the target repo. Operate read-only, using a temp clone or worktree if you need a checkout.

## 3. Stage 1: `storyarc`

**Goal:** discover purpose, themes, trends, and changes of direction. This is analysis and interpretation, not video.

### 3a. Deterministic analysis (no LLM)
Compute these from git, using `git log --numstat`, rename detection, and `git blame` where needed:
- Commit timeline: counts per day, week, and month. Authors and their activity over time.
- File and directory churn heatmap over time. Birth, growth, rename, and death of files and modules.
- Language and file-type mix over time.
- **Topic and feature signals:** commit-message vocabulary (TF-IDF or similar), conventional-commit types, issue and PR references, and path clusters.
- **Change-point detection** on these time series: the commit rate, the share of each module in total churn, and the vocabulary distribution. Use a simple, explainable method such as a sliding-window divergence or PELT, and document it.
- **Burst detection:** short periods where one module or feature gets unusually intense work.
- **Trend detection:** monotonic rise or fall in a module's share of the work (growing centrality or fading interest).
- Churn hotspots, large deletions or rewrites, dependency changes (manifest diffs), and public API surface changes where detectable.
- Read the README, docs, and manifests at the start and the end of the range to infer the purpose, and note how the stated purpose changed.

### 3b. LLM interpretation
Feed the LLM compact, structured summaries (never the raw full history). Use map-reduce summarization over commit clusters and phases. Produce:

- **Purpose** (1 paragraph), with evidence.
- **Phases/Eras**: ordered, each with a date range, a name, a one-line theme, and its dominant modules and features.
- **Features ledger**: each feature with its introduced, intensified, changed, and removed points.
- **Turning points**: each change in direction, with before and after, and the evidence for it.
- **Bursts and trends**: what, when, and why it probably happened.
- **Candidate "important algorithms/methods"**: the code locations that deserve on-screen explanation, each with a reason it was selected.
- **Narrative arc**: a suggested 3-act or similar story structure for the movie.
- **Confidence and caveats**: separate what is fact (from git) from what is inference. Mark inferences clearly.

### Output format (`storyarc.md`)
Markdown with YAML front matter (repo, range, generated-at, tool version, input hash). Use fixed, parseable section headings. Tables are fine for the metrics. A human edits this file to correct the purpose, rename phases, add or remove turning points, or shift emphasis. Include a short comment block at the top that explains what is safe to edit.

## 4. Stage 2: `storyboard`

**Goal:** turn the story arc into a scene-by-scene visual plan.

Output `storyboard.yaml` with a documented schema, and ship a JSON Schema for validation. Each scene has:
- `id`, `title`, `act/phase`, `target_duration_s`
- `narrative_purpose`: what the viewer should understand after this scene
- `evidence`: commit and file refs
- `visuals`: an ordered list of visual elements, each of a typed kind

Support these visual kinds (extensible, with a registry):
- `title_card` and `text_card`
- `timeline` (commit rate, phases, markers for turning points)
- `churn_heatmap` or `treemap_evolution` (the file tree growing over time)
- `code_view`: a file or snippet at a commit, with syntax highlighting and line ranges
- `diff_view`: a before-and-after diff, animated, with additions and deletions
- `code_morph`: a function's evolution across several commits (emerges, intensifies, changes shape, gets deleted, algorithm swapped)
- `feature_lifeline`: a swim-lane chart of features over time
- `architecture_diagram`: modules and their dependencies at a point in time, with changes between two points
- `algorithm_explainer`: annotated code, plus optional step-through of the idea (callouts, a flow, or a small pseudo-animation)
- `author_activity`, `stats_counter`, `quote_commit_message`
- `transition` (cut, fade, wipe)

Each visual has parameters, such as the commit ref(s), path, lines, highlight ranges, and annotation text. It also has timing hints (`start`, `duration`, or `sync_to: script_segment_id`). Each scene has a `narration_hint`, a short plain-language note on what the voice-over should cover. The script stage expands that note.

Rules:
- The overall length is configurable (`--target-length 5m`). Allocate scene time in proportion to narrative importance, not to commit count.
- Show **change over time**. Prefer visuals where code emerges, intensifies, changes shape, or is deleted, over static screenshots.
- Keep code on screen readable: limit lines per frame, auto-select the relevant hunks, and auto-scroll or zoom.
- Validate that every referenced commit, path, and line range exists. Fail loudly with the scene id if not.
- Include a `style` block (theme, fonts, resolution, fps, colors) that is overridable.

## 5. Stage 3: `script`

**Goal:** write the spoken narration, matched to the storyboard.

Output `script.md`: one segment per scene, in storyboard order. Each segment has:
- the segment id (equal to the scene id), with its speaker or voice, if multiple
- the narration text, written for the ear: short sentences, no code symbols read aloud awkwardly, and numbers and dates phrased naturally
- optional cue markers tied to visual ids, such as `[[cue: diff_view#2]]`, so the film stage can sync visuals to words
- an optional pronunciation hint block (a lexicon for identifiers, such as how to say `kubectl`)
- an estimated spoken duration, computed from word count and a configurable WPM

Rules:
- Narration must match the storyboard's scene intent and total target length. If a segment's estimated duration is far off from the scene, flag it and suggest trimming or expanding either the text or the scene.
- Every factual claim must be consistent with the evidence refs. Do not invent features, motives, or dates. Mark inference with hedged language ("appears to", "likely").
- The tone is configurable (`--tone documentary|technical|casual`). The default is a clear, engaging documentary voice.
- Keep it re-runnable per scene (`git-movie script --scene s07`) so the user can regenerate one part without losing hand edits to the others.

## 6. Stage 4: `film`

**Goal:** render the final MP4 from the storyboard and script.

- Text-to-speech: define a pluggable `TTSProvider` interface. Implement at least one offline or local option and one cloud option, selected by `--tts`. The default must work with minimal setup. Cache audio per segment by text hash.
- Rendering: render each scene to frames or clips programmatically. Assemble with ffmpeg. The output is H.264 MP4 with AAC audio, at 1080p and 30 fps by default.
- Timing: take each scene's duration from the actual TTS audio length plus padding. Drive visual timing from the cue markers and `sync_to` fields. Animations must ease smoothly.
- Add optional subtitles (`--subtitles` burns them in, and an `.srt` file is always written).
- Support `--preview` (low-res, fast, first N scenes or one scene via `--scene`) and a full render. Support `--no-audio` for silent previews.
- Render incrementally. Cache scene clips by a hash of their inputs so edits re-render only the changed scenes.
- Fail gracefully with clear messages when ffmpeg or TTS prerequisites are missing. Provide a `git-movie doctor` command that checks the environment.

## 7. LLM integration

- Use a config file for LLM specification. It should be separate from other config. This file should be used like in `~/workspace/hughdbrown/rust/channel-atlas`. 
- Format should be opencode.json as in other projects under ~/workspace/hughdbrown/rust/. Request structured output (JSON validated against schemas) and retry on invalid output.
- Keep prompts in versioned template files, not hard-coded, so they are easy to tune. Ship sensible default prompts for each stage.
- Control cost: summarize hierarchically, cap tokens per call, show estimates before running, and support `--dry-run`.
- Never send secrets. Skip files that match common secret patterns, honor `.gitignore`, and add a `--redact` option and an exclude-globs option.

## 8. Engineering requirements

- Language: Rust 1.100
- Use well-maintained libraries. Keep dependencies modest.
- Handle edge cases: empty repos, shallow clones, merge-heavy history, rewritten history, binary files, huge files, vendored directories, monorepos (support `--path` filters), non-English commit messages, and repos with poor commit messages (fall back to diff-based inference).
- Tests: unit tests for the analysis (change-point, burst, and trend detection, with synthetic histories), schema validation tests, a golden-file test using a small fixture repo that the test suite builds programmatically, and a smoke test that renders a short video with `--no-audio`.
- Include a README with a quick start, a worked example on a small public repo, the file-format reference for all three text files, and a section on how to hand-edit and re-run.
- Include a `justfile` or task runner with `test`, `lint`, `build`, `deploy` targets.

## 9. Process I want you to follow

1. Write DESIGN.md: architecture, schemas, key algorithms, library choices, risks. Ask me up to 5 critical questions only if truly blocking. Otherwise, state your assumptions and proceed.
2. Build in vertical slices: first the whole pipeline on a tiny fixture repo with simple visuals, then deepen each stage.
3. Show the file tree, then implement file by file. Keep each module focused and documented.
4. After each stage works, run its tests and show me the results.
5. Finish with a summary: what works, what is stubbed, known limitations, and the three most valuable next improvements.

## Quality bar
The final video should feel like a short documentary. It should state what the project is, show it evolving, point out the turning points, and explain the two to five most important algorithms clearly. A viewer who has never seen the repo should understand it afterward. Prioritize **accuracy, grounded in the evidence**, over flashiness.
