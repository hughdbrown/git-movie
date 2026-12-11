# git-movie spec: inconsistencies to resolve before starting

Source: `docs/git-movie-prompt.md`. Each item has a proposed default (**Proposal**). Mark ✅ or write the alternative.

## A. Contradictions inside the spec

1. **`sync_to: script_segment_id` is circular.** The storyboard is written *before* the script, and a segment id equals its scene id, so a visual syncing to "its" segment says nothing. The script's cues (`[[cue: diff_view#2]]`) also point at visual ids that the scene schema never defines.
   **Proposal:** every visual gets an `id` (unique within its scene). The script places `[[cue: <visual_id>]]` markers. `sync_to` names a cue (`sync_to: cue:<visual_id>`), and `start`/`duration` is the fallback.

2. **Per-scene regeneration vs. whole-file edit-safety.** `script --scene s07` must keep hand edits to the other scenes, but a single stored hash per file would flag the whole file as edited and block the run.
   **Proposal:** store a hash per segment (and per scene in the storyboard) in `--workdir`. `--scene` rewrites only that segment. It refuses only if *that* segment was hand-edited, unless you pass `--force`.

3. **Edit-safety says "require `--force`, *or* write a `.new` file".**
   **Proposal:** by default, write `<file>.new` and print a warning (exit 0). `--force` overwrites.

4. **Provenance refs in a spoken script.** "Every claim must reference evidence" also covers `script.md`, but `[a1b2c3d]` must not be read aloud.
   **Proposal:** refs stay inline in `script.md` for review. The film stage strips `[...]` refs and `[[cue]]` markers before TTS and subtitles.

5. **Scene duration has three sources.** These are `target_duration_s` (storyboard), the estimated duration (script, from WPM), and the real TTS length (film). With `--no-audio` there is no TTS length.
   **Proposal:** film uses the TTS length plus padding. With `--no-audio` it uses the WPM estimate. `target_duration_s` is used only for planning and for "far off" warnings (±30%).

6. **Positional `<repo>` vs. the common flag `--repo PATH|URL`, and later stages need the repo again** (to validate refs and to render `code_view`/`diff_view`).
   **Proposal:** `storyarc` takes either form. `storyarc.md` front matter records the repo and range. Later stages read it from there, and `--repo` overrides it. A URL is cloned once (bare) into `--workdir`.

7. **`--out FILE` for `git-movie all`** has four outputs.
   **Proposal:** for `all`, `--out` names a directory (default `.`).

## B. Under-specified: needs your decision

8. **Is an LLM required to run end to end?** The golden-file test and the "default must work with minimal setup" rule need a deterministic path.
   **Proposal:** a built-in `template` backend (no network) writes plain, evidence-only prose from the deterministic analysis. It is used by the tests and selectable with `--model template`. The real LLM path is opt-in through `llm.json`.

9. **Is `storyboard` LLM-driven or rule-based?** The spec doesn't say.
   **Proposal:** a rule-based skeleton (scenes from phases, turning points and algorithms, with time allotted by importance). An LLM pass refines titles, hints and the choice of visuals, and the result is validated against the JSON Schema.

10. **LLM config location and reuse.** channel-atlas keeps `~/.atlas/llm.json` (opencode v2 `model` + `providers`). It supports `openai-compatible`, `openai` and `claude-cli` only, and its parser lives in `atlas-core` (not published).
    **Proposal:** `~/.git-movie/llm.json`, the same format and the same three packages. `--model provider/model` overrides `model` (atlas spells this flag `--llm`; the spec says `--model`). Copy the minimal parser rather than depend on atlas-core. Use the `llm-config-files` crate only if you also want `config import`.

11. **TTS providers.** The offline candidates are macOS `say` (present) and piper/espeak-ng (not installed). The cloud provider is not named. TTS settings also have no home, because `llm.json` is LLM-only.
    **Proposal:** the default is `say` on macOS and `espeak-ng` elsewhere. The cloud provider is OpenAI `/v1/audio/speech`. TTS settings go in `~/.git-movie/config.json`.

12. **Scope of the visual registry.** There are 14 visual kinds, all animated, and all rendered in Rust (tiny-skia + syntect + a bundled font, with raw frames piped to ffmpeg). That is most of the work.
    **Proposal (first release):** fully implement `title_card`, `text_card`, `timeline`, `code_view`, `diff_view`, `code_morph`, `algorithm_explainer`, `quote_commit_message`, `stats_counter`, `feature_lifeline`, `transition`. The rest (`churn_heatmap`, `treemap_evolution`, `architecture_diagram`, `author_activity`) are registered and validated, but render a labelled placeholder card that you replace later. Tell me if you need any of those in the first release.

13. **The `deploy` target in the justfile.** Deploy to where?
    **Proposal:** `cargo install --path crates/git-movie-cli`.

14. **Git repo for this project.** `git-movie/` is not a git repo. Your CLAUDE.md asks for one commit per logical unit.
    **Proposal:** `git init` here, then commit each slice separately.

## C. Minor (I'll follow the proposal unless you object)

15. **"Honor `.gitignore`"** is mostly moot for history analysis, because ignored files are rarely tracked. The secret filter (names like `.env`, `*.pem`, `id_rsa`, `credentials*`, plus content regexes) and `--exclude GLOB` do the real work. `--redact` masks emails, keys and tokens in anything sent to the LLM.
16. **`--path` (monorepos), `--exclude`, `--target-length`, `--tone`, `--scene`, `--tts`, `--subtitles`, `--preview`, `--no-audio` and `--redact`** appear in later sections but not in the list of common flags. I'll make `--path` and `--exclude` common and keep the rest per subcommand.
17. **Precedence of `--from/--to` vs. `--since/--until`.** They combine as an intersection. `--branch` sets the default `--to`.
18. **"Show estimates before running."** Estimates go to stderr with no interactive prompt. `--dry-run` stops after the estimate.
19. **Version and determinism.** Requests use temperature 0. The cache key is the hash of (prompt template version + model + input). The tool version is in each front matter.
20. **Your global CLAUDE.md items 1–21** (build_global, the O(n²) path lookup, duplicate files) belong to a different project, so I'm ignoring them here.
