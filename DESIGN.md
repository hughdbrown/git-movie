# git-movie: design

Spec: `docs/git-movie-prompt.md`. The decisions agreed with the owner are in
`docs/spec-issues.md`, with these overrides:

- Every stage that interprets uses an LLM. There is no rule-based fallback.
  Tests use a scripted fake LLM.
- `storyboard` is written by an LLM from `storyarc.md`. The program then
  validates it (schema + refs) and rescales the durations.
- LLM config is channel-atlas's `llm.json` (opencode v2 `model` + `providers`),
  read with the same parser, the `llm-config-files` crate. A model is named
  `provider/model`, where the provider is a server (Ollama, an
  OpenAI-compatible endpoint) or a subscription (`claude-cli`).
- TTS is local, behind a `TtsProvider` trait: macOS `say`, and Kokoro
  through `npx hyperframes tts`. script.md records the provider and voice
  (`tts`, `voice` in its front matter), so a film can be re-recorded by
  editing one line.
- TTS and other non-LLM settings live in `config.json` beside `llm.json`.
- `just deploy` copies the release binary to a directory on `PATH`
  (default `~/.local/bin`).

## 1. Architecture

```
git-movie storyarc   <repo>                      -> storyarc.md      (git analysis + LLM map/reduce)
git-movie storyboard storyarc.md                 -> storyboard.yaml  (LLM, schema + ref validation)
git-movie script     storyboard.yaml             -> script.md        (LLM, one call per scene)
git-movie film       storyboard.yaml script.md   -> movie.mp4 + .srt (tiny-skia frames -> ffmpeg; say)
git-movie all <repo> --out DIR                   (the chain)
git-movie config                                 (asks: voice, film length, model; writes config.json)
git-movie doctor                                 (git, ffmpeg+libx264, say, kokoro, config, model)
```

The workspace has three crates, so the slow-to-build renderer rarely
recompiles:

| crate | contents |
|---|---|
| `git-movie-core` | git access, analysis, filters, refs, LLM, prompts, the three text formats, stages 1-3 |
| `git-movie-render` | canvas + fonts, visual registry, TTS, ffmpeg, film stage |
| `git-movie` | clap CLI, `doctor`, integration tests |

### Repo access
Read-only `git` subprocesses: `log --numstat -M`, `show REV:PATH`, `diff`,
`ls-tree`, `grep -c`, `rev-parse`, `cat-file`. None of these writes to a
repository. A URL is cloned once with `git clone --bare` into
`WORKDIR/repos/<sha256(url)>.git` and fetched on later runs. The repo and the
resolved range go into the `storyarc.md` front matter. Later stages read them
from there, and `--repo` overrides.

### Workdir (`--workdir`, default `./.git-movie`)
```
cache/git/<key>.json      analysis results, key = sha256(repo HEAD-of-range, options)
cache/llm/<key>.json      LLM replies, key = sha256(template name+version, model, system, user, schema)
cache/tts/<key>.wav       per text chunk, key = sha256(voice, rate, text)
cache/clips/<key>.mp4     per scene, video only, key = sha256(scene yaml, segment, timing, style, tool version)
state/outputs.json        edit-safety hashes: {abs path: {file: hash, segments: {id: hash}}}
repos/                    bare clones of URL repos
```

### Edit-safety
After every write, the output's hash is recorded, plus one hash per segment for
`script.md`. Before overwriting, the program compares the file on disk with
that hash. If the file was hand-edited, it writes `<file>.new` with a warning,
or overwrites when `--force` is given. `script --scene s07` replaces only
segment `s07`: other segments are copied byte for byte, and the check looks
only at `s07`'s hash. If no hash was recorded for an existing file, the program
treats it as edited.

### Provenance refs
`[a1b2c3d]` (7-40 hex) and `[path:40-88@a1b2c3d]` (or `[path@sha]`). Each
stage extracts every ref from its input and checks it: the commit exists, the
path exists at that commit, and the line range is within the file. A dangling
ref is a warning after a human edit. In LLM output it is an error that
triggers a retry. `film` strips refs and `[[cue: ...]]` markers before TTS and
subtitles.

### Determinism, cost and safety
- LLM requests use temperature 0 and are cached, so a rerun with the same
  inputs costs nothing and gives the same file.
- Before any call, stderr gets the plan: the number of calls and the estimated
  tokens (chars/4) in and out, with cache hits subtracted. `--dry-run` stops
  there.
- Tokens are capped per call (per-stage `max_tokens`, overridden by `llm.json`
  `body.max_tokens`). Inputs are capped by truncating the commit lists per
  map chunk.
- Nothing from a file that matches the secret patterns (`.env*`, `*.pem`,
  `*.key`, `id_rsa*`, `*credentials*`, `*secret*`, `.npmrc`, `.pypirc`, ...)
  or `--exclude` is ever sent. Vendored and generated paths (`vendor/`,
  `node_modules/`, `third_party/`, `dist/`, lock files, `*.min.*`) are
  dropped from the churn analysis. `--redact` masks emails, URLs with
  credentials, and token-shaped strings in every prompt.

## 2. Stage 1: storyarc

### 2a. Deterministic analysis (`analysis/`)
1. **Commits:** `git log --no-merges --numstat -M --format=<sep>%H%x00%P%x00%an%x00%ae%x00%at%x00%s%x00%b`
   over the range (`--from/--to`, `--since/--until`, `--path`). The merge count
   is collected separately. Binary files (`-\t-`) are counted, not measured.
   Shallow repos produce a warning. An empty range is an error.
2. **Buckets:** day if the span is under 60 days, week if under 3 years,
   otherwise month. Series: commits/bucket, authors/bucket, churn per
   module/bucket, churn per extension/bucket.
3. **Module:** the first path component, or the first two when the first is a
   container (`src`, `crates`, `packages`, `apps`, `cmd`, `internal`, `lib`,
   `pkg`, `services`). Root files are `(root)`.
4. **Change points:** a sliding-window Jensen-Shannon divergence between the
   module-share distribution of the `w` buckets before and after each
   boundary (`w = max(2, n/10)`). A Poisson log-rate ratio does the same for
   the commit rate, and a vocabulary JSD for the message terms. Each score is
   normalized by its median, which is never taken below a floor (0.05 for a
   JSD, 0.25 for the log rate ratio) so that a nearly flat series does not
   turn its own noise into change points. A boundary is a change point when
   it is a local maximum, at least `w` from the previous one, and its
   strongest normalized signal is ≥ 3. This is explainable: every point reports which signal
   drove it, and the top modules or terms before and after it.
5. **Bursts:** for each module, a robust z-score of churn per bucket,
   `(x - median) / (1.4826·MAD)`. A burst is a run of buckets with z ≥ 3.5 and
   share ≥ 15%, merged across gaps of one bucket. Runs longer than
   `max(3, n/8)` buckets (a phase, not a burst) and runs under 2% of all
   changed lines are dropped.
6. **Trends:** a Mann-Kendall test on each module's share series (|Z| ≥ 1.96,
   at least 6 buckets), with Sen's slope as the size: "rising" or "fading".
7. **Vocabulary:** Unicode-aware tokens with English stopwords removed. Each
   phase's TF-IDF top terms come from treating each phase as a document. Also
   counted: conventional-commit type counts, `#123` / `GH-123` / `JIRA-12`
   refs, and "Merge pull request #n".
8. **Lifecycle:** the birth, death and renames of each file, rolled up to
   modules.
9. **Hotspots:** the top files by churn and by commit count. **Rewrites:**
   commits that delete ≥ 300 lines, or more than 60% of a file.
   **Dependencies:** commits that touch manifests (`Cargo.toml`,
   `package.json`, `go.mod`, `pyproject.toml`, `requirements*.txt`, `Gemfile`,
   `pom.xml`, `build.gradle*`), with the added and removed dependency-looking
   lines from `git show`. **API surface:** `git grep -c` of public-definition
   patterns at the start and end revs.
10. **Purpose sources:** the README, the top docs and the manifest
    description at the `from` and `to` revs, each truncated to 6k chars.
11. **Phases:** the segments between change points (at most 8; the
    weakest points are merged first).
12. **Large repos:** above `--max-commits` (default 20000), commits are evenly
    sampled. The output says so in the front matter and the caveats.

### 2b. LLM interpretation (map-reduce)
- **map**, at most 4 calls per phase (150 to 600 commits each; a larger
  phase is sampled evenly and the caveats say so): the subjects, shas,
  touched modules, and diffstat. Commits with poor messages (message has
  fewer than 3 informative tokens) get their file list and numstat instead,
  which is the diff-based fallback. Output: themes, features touched
  (`introduced|intensified|changed|removed`), notable commits, and the
  inference flags.
- **algorithms**, one call: outlines (definition lines with line numbers) of
  the top 12 non-test source files at `to`. The model picks 2-5 ranges, each
  with a reason.
- **reduce**, one call: the metrics digest, the map outputs, the purpose
  sources and the algorithm picks. Output: purpose, phases, features ledger,
  turning points, bursts and trends (why), algorithms, narrative arc, and the
  facts and inferences.
- Each output is validated against its JSON Schema, then its refs are
  checked. Errors are fed back for up to two retries.

### `storyarc.md` format
YAML front matter (`repo, range{from,to,since,until,paths}, bucket,
generated_at, tool_version, input_hash, model, sampled`), an HTML comment that
says what is safe to edit, then fixed `##` sections in this order: `Purpose`,
`Phases`, `Features`, `Turning Points`, `Bursts and Trends`, `Algorithms`,
`Narrative Arc`, `Confidence and Caveats`, `Metrics`. Items are `### ID: Title`
headings followed by `- key: value` lines. IDs: `P1`, `F1`, `T1`, `B1`,
`R1` (trend), `A1`, `ACT1`. Inferences are prefixed with `(inference)`.
`Metrics` is generated tables, and editing it has no effect. The parser
checks the front matter, the required headings and the item IDs, with line
numbers.

## 3. Stage 2: storyboard

The input is the `storyarc.md` text (minus Metrics), the visual-kind registry
(names, params, descriptions), the code for each algorithm ref, and for each
referenced commit the files it touched. One LLM call (with retries) returns
`{style?, scenes[]}`. The program then:
1. validates against `storyboard.schema.json` (shipped in
   `crates/git-movie-core/schemas/`);
2. validates refs: every commit, path and range, in `evidence` and in visual
   params. Errors name the scene id and the line;
3. scales `target_duration_s` to `--target-length` in proportion to each
   scene's `importance` (1-5), not its commit count;
4. writes YAML with the default `style` merged in.

```yaml
version: 1
storyarc_hash: ...
target_length_s: 300
style: {theme: dark, resolution: 1920x1080, fps: 30, font_ui: DejaVu Sans, font_code: DejaVu Sans Mono,
        code_max_lines: 18, syntax_theme: base16-ocean.dark, colors: {bg, fg, muted, accent, add, del}}
scenes:
  - id: s01
    title: ...
    act: ACT1
    phase: P1
    importance: 3
    target_duration_s: 20
    narrative_purpose: ...
    narration_hint: ...
    evidence: ["[a1b2c3d]", "[src/x.rs:10-40@a1b2c3d]"]
    visuals:
      - id: v1
        kind: code_view
        params: {commit: a1b2c3d, path: src/x.rs, lines: [10, 40], highlight: [[12, 15]], annotations: [{line: 12, text: ...}]}
        sync_to: cue:v1      # or start: 2.0 / duration: 5.0
```

Visual registry (`git-movie-render::visuals`): the kind, its params
validator, and its renderer. Fully rendered: `title_card`, `text_card`,
`timeline`, `code_view`, `diff_view`, `code_morph`, `algorithm_explainer`,
`quote_commit_message`, `stats_counter`, `feature_lifeline`, `transition`.
Registered but drawn as a labelled placeholder card: `churn_heatmap`,
`treemap_evolution`, `architecture_diagram`, `author_activity`.

## 4. Stage 3: script

There is one LLM call per scene. The input is the scene, its storyarc context,
the code text for its code visuals, the tone, and a word budget
(`target_duration_s × wpm / 60`). Output: narration with inline
`[[cue: v2]]` markers and refs, plus any lexicon entries. The program
validates the cue ids against the scene's visuals and checks the refs.

```markdown
---
storyboard_hash: ...
tone: documentary
wpm: 150
tool_version: 0.1.0
---
<!-- what is safe to edit -->
## Lexicon
- kubectl: cube control

## s01: Title
<!-- voice: narrator | target: 20s | estimate: 19s -->
Narration sentence one. [[cue: v2]] Sentence two [a1b2c3d].
```

The estimate is recomputed on every read. When it is off from the target by
more than 30%, the program warns and says how many words to trim or add.
`--scene ID` regenerates one segment.

## 5. Stage 4: film

1. Parse and validate both files. Check that every scene has a segment and
   every cue exists.
2. **TTS** (`TtsProvider`; `MacSay` = `say -v VOICE -r RATE -o x.wav
   --data-format=LEI16@22050`): split each segment at its cues, synthesize each
   chunk (cached), and apply the lexicon as whole-word substitutions. A cue's
   time is the summed length of the chunks before it.
3. **Timing:** scene duration = audio + 0.4 s lead + 0.8 s tail. With
   `--no-audio`, the WPM estimate replaces the audio length. A visual starts
   at its `sync_to` cue, else at its `start`, else when the previous visual
   ends. It ends when the next one starts. Entries use easeInOutCubic.
   `transition` sets how the next visual enters (`cut|fade|wipe`).
4. **Frames:** a tiny-skia pixmap per frame, with text from ab_glyph (bundled
   DejaVu fonts) through a per-thread glyph-coverage cache, and syntect for
   highlighting. Frames are rendered in parallel batches (rayon) and written
   in order as raw RGBA into `ffmpeg -f rawvideo ... -c:v libx264 -pix_fmt
   yuv420p`, giving one video-only clip per scene, cached by input hash.
5. **Audio:** the scene WAVs plus silence padding are joined into one WAV
   (hound). The final step is `ffmpeg -f concat clips + wav -> -c:v copy -c:a
   aac movie.mp4`.
6. **Subtitles:** one cue per sentence, timed in proportion to its words
   within its chunk. `movie.srt` is always written. `--subtitles` draws them
   into the frames.
7. **Preview:** `--preview` renders 640×360 at 15 fps, the first 3 scenes or
   `--scene`. `--no-audio` skips TTS.

## 6. LLM integration (`git-movie-core::llm`)
- **Config dir:** `$GIT_MOVIE_HOME`, or `~/.git-movie/`. `llm.json` holds
  the models; `config.json` holds `tts{voice,rate}`, `wpm`,
  `padding`, `max_tokens`.
- **Model selection:** `--llm PROVIDER/MODEL` (alias `--model`), then
  `$GIT_MOVIE_LLM`, then `model` in `llm.json`. `doctor` lists every
  `provider/model` with its access (local, subscription, pay-as-you-go).
- **Packages:** `openai-compatible` and `openai` go to `POST
  {baseURL}/chat/completions` with `response_format: json_schema` and
  temperature 0, through ureq. `claude-cli` runs `claude -p --output-format
  json --model M --append-system-prompt S --strict-mcp-config --json-schema
  SCHEMA` with `ANTHROPIC_API_KEY` and `ANTHROPIC_AUTH_TOKEN` removed, and
  reads `structured_output`. Any other package is refused with the list of
  supported ones.
- **Validation:** extract JSON (code fences stripped), validate with
  `jsonschema`, then run the stage's own checks (refs and cue ids). On
  failure, retry up to 2 times with the errors appended.
- **Prompts:** `crates/git-movie-core/prompts/*.md`, each with front matter
  `name` and `version` and `{{var}}` placeholders, embedded at build time. A
  file of the same name in `$GIT_MOVIE_HOME/prompts/` overrides it, and the
  version goes into the cache key.
- **Test seam:** the `Llm` trait (`complete(&Request) -> Result<String>`).
  The tests use a scripted fake.

## 7. Library choices
clap 4 (derive), serde, serde_json, serde_yaml_ng (serde_yaml is
deprecated), jsonschema (no HTTP resolving), llm-config-files + jsonc-parser
(channel-atlas's parser), ureq 3, sha2, chrono, regex, globset, anyhow,
tiny-skia, ab_glyph, syntect (bundled themes), rayon, hound. tempfile is used
in tests only. Fonts: DejaVu Sans and DejaVu Sans Mono (Bitstream Vera
license, which allows redistribution).

## 8. Edge cases
| case | handling |
|---|---|
| empty repo / empty range | clear error naming the range |
| shallow clone | warning, analysis of what is present |
| merge-heavy | `--no-merges` for churn; merge count and PR refs kept |
| rewritten history | dangling refs are reported by every stage |
| binary / huge files | counted, never shown; `show` limited to 1 MB |
| vendored | default excludes (see §1) |
| monorepo | `--path` (repeatable) limits log, outlines and API counts |
| non-English | Unicode tokenizer; no stemming |
| poor messages | diff-based fallback in map prompts |

## 9. Risks
- **Render time at 1080p:** mitigated by the glyph cache, parallel frames and
  the per-scene clip cache. `--preview` is the inner loop.
- **LLM ref accuracy:** every ref is checked, with retries. Refs that are
  still bad fail the stage, with the scene or item named.
- **Small local models** may not follow the schemas. The retry loop reports
  the errors, and `doctor` says which model is selected.
- **`say` voices vary by machine:** `doctor` checks that the configured voice
  exists.

## 10. Build order (vertical slices)
1. The workspace, git wrapper, fixture-repo builder, analysis, and the
   storyarc format with a fake-LLM golden test.
2. The LLM layer (config, backends, cache, validation), prompts, and stage 1
   end to end.
3. Storyboard: model, schema, validation, LLM stage.
4. Script: format, per-scene regeneration, edit-safety.
5. Film: canvas, visuals, TTS, ffmpeg, the smoke test with `--no-audio`.
6. `all`, `doctor`, README, justfile.

## 11. Changes made after running against real models

- **Concurrency:** a backend says how many requests it takes at once: 1 for
  a local server (it queues the rest, and the wait counts against each
  request's timeout), 4 otherwise.
- **`body` passthrough:** every field of `body` in `llm.json` is sent with
  each request, so a reasoning model can be given `reasoning_effort`.
- **Cut-off replies:** a reply that stops at the token cap before it is
  complete JSON fails the stage at once. Retrying costs the same and ends
  the same way.
- **Schemas on the wire:** `$schema` and `$id` are removed before a schema
  is sent. The claude CLI refuses a schema that names a draft URL.
- **Default voice:** the system voice, not a named one. `say -v NAME` falls
  back without an error when the voice is not installed.
- **`--until`** moves the end of the range, so the "end state" is the state
  at that date.
- **`git-movie fixture DIR`** creates the demo repository the tests use.
- **Script length:** a narration is refused only when it is under 0.4× or
  over 1.8× its planned words. Nearer misses are written, with advice.
