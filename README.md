# git-movie

Turn a git repository's history into a short, narrated video that explains
the project: what it is, how it evolved, where it changed direction, and how
its most important algorithms work.

`git-movie` runs four stages. Each one writes a text file that you can read,
edit and feed to the next stage:

```
git-movie storyarc   <repo>                    -> storyarc.md      what happened, with evidence
git-movie storyboard storyarc.md               -> storyboard.yaml  the scene-by-scene visual plan
git-movie script     storyboard.yaml           -> script.md        the narration
git-movie film       storyboard.yaml script.md -> movie.mp4        the video, plus movie.srt
```

`git-movie all <repo>` runs the chain. The repository is only ever read.

## Video

A 39-second tour: one command on a public repository, the four files it
writes, and clips from the film it made. Click the poster to play it in the
browser.

[<img src="brag-output/brag.jpg" width="640" alt="Play: git-movie in 39 seconds">](https://hughdbrown.github.io/git-movie/brag-output/brag.mp4)

The clips are from the film that the worked example below produced (its
text files are in [`examples/walkdir/`](examples/walkdir/)). The video's
source is in [`brag-output/`](brag-output/). Music: Sascha Ende, ende.app
([CC BY 4.0](https://ende.app/en/standard-license)); sound effects are CC0.

## Requirements

| Need | For | Notes |
|---|---|---|
| Rust 1.100 | building | `rust-toolchain.toml` pins it |
| `git` | every stage | |
| `ffmpeg` with libx264 and aac | `film` | macOS: `brew install ffmpeg` |
| macOS `say` | narration (default voice) | `film --no-audio` works anywhere |
| Node.js `npx`, Python with `kokoro-onnx` and `soundfile` | narration with the Kokoro voice (optional) | see [Voices](#voices) |
| An LLM | `storyarc`, `storyboard`, `script` | any OpenAI-compatible server (Ollama, LM Studio, vLLM, OpenRouter), OpenAI, or a Claude subscription through the `claude` CLI |

## Quick start

```sh
just deploy                  # tests, release build, copy to ~/.local/bin
git-movie doctor --init      # write ~/.git-movie/config.json and llm.json, then check everything
git-movie config             # choose the voice, the film length and the model
$EDITOR ~/.git-movie/llm.json   # point it at your model (see "Models")
git-movie doctor --probe     # also ask the selected model for one word

cd some/repo
git-movie all . --out movie/ --target-length 3m
open movie/movie.mp4
```

Every stage prints what it will cost before it calls a model, and what it
used afterwards. `--dry-run` stops after the estimate.

## A worked example

This is a real run on [walkdir](https://github.com/BurntSushi/walkdir), a
small public Rust crate (196 commits, 2015 to 2026), with a Claude
subscription through the `claude` CLI. The files it wrote are in
[`examples/walkdir/`](examples/walkdir/).

```console
$ git-movie all https://github.com/BurntSushi/walkdir --out walkdir --target-length 2m
llm: claude-code/claude-haiku-5-5 (subscription)
analysis: reading git history...
analysis: 196 commits, 2015-09-17 to 2026-12-09, 136 months, 5 phases, 4 change points, 5 bursts, 4 trends
storyarc: 7 LLM call(s), 0 cached; estimate ~37742 input + ~10500 output tokens, roughly 3m14s with claude-code/claude-haiku-5-5
storyarc: 7 LLM call(s) (0 retried), 0 cached; 209733 input + 74310 output tokens; 4m20s
storyarc: wrote walkdir/storyarc.md
storyboard: wrote walkdir/storyboard.yaml (6 scenes, 2m00s planned)
script: wrote walkdir/script.md (6 segments, about 2m15s spoken; the film is planned for 2m00s)
film: 6 scene(s) at 1920x1080 30 fps
film: 2m06s of video, 3770 frames
film: wrote walkdir/movie.mp4 (2m06s, 6 of 6 scene(s) rendered, 0 from cache) and walkdir/movie.srt in 31s
```

The whole run took about seven minutes, most of it the model. (The token
counts for the `claude` CLI include its own context, so they are larger than
the estimate.)

`storyarc.md` found five phases, six turning points and four code passages.
One phase, as written:

```markdown
### P3: Maintenance, the 2019 rewrite and the CI move (2018-04-09 → 2020-01-11)
- theme: Symlink and same-file-system fixes, then a breaking rewrite of the whole crate in May 2019 with rewritten tests, a new walkdir-list binary, a .github directory, and the move to the Rust 2018 edition.
- modules: src/tests, src, src/os
- evidence: [73eb575] [85a9d66] [bab4066] [ed87b1e]
```

`storyboard.yaml` planned six scenes: a title and a feature lifeline, a
timeline with the phases, the rewrite commit quoted with its line counts,
two scenes that explain algorithms step by step, and a close. `script.md`
has the narration for each, with its evidence and cues:

```markdown
## s03: The 2019 rewrite
<!-- voice: narrator | target: 28s | estimate: 29s (73 words) -->
In May twenty nineteen, one commit, titled feat, exclamation mark, rewrite the
entire crate, rebuilt the library. [85a9d66] [[cue: v2]] It added about
seventeen thousand lines and removed nearly three thousand. [85a9d66] ...
```

That first sentence reads a commit title too literally. This is the kind of
thing the files are for: change the line in `script.md`, then run
`git-movie film walkdir/storyboard.yaml walkdir/script.md`. Only scene `s03`
is spoken and rendered again.

To try the pipeline without sending a real project to a model, make the demo
repository the tests use: `git-movie fixture wordbook`, then
`git-movie all wordbook --out movie --target-length 75s`.

**Local models.** A local server gets one request at a time, so a run is slow
but steady. Reasoning models can spend the whole reply budget thinking: for
those, turn reasoning down or off on the provider or model in `llm.json`. On
a 434-commit repository, `qwen4:35b-a3b` on Ollama finished all four stages
with `"body": {"reasoning_effort": "none", "max_tokens": 32000}`, and not
with reasoning on. If a reply is cut off at the token cap, the stage stops and says
so instead of retrying.

## Editing by hand and running again

The files are the contract between the stages, and they are meant to be
edited. A typical loop:

1. Run `git-movie storyarc . `, then read `storyarc.md`. Correct the purpose,
   rename a phase, delete a turning point you disagree with, or add one with
   its evidence.
2. Run `git-movie storyboard storyarc.md`. Open `storyboard.yaml`: reorder
   scenes, change a `diff_view` to a `code_morph`, raise a scene's
   `target_duration_s`.
3. Run `git-movie script storyboard.yaml`. Rewrite any narration in
   `script.md`. Move a `[[cue: v2]]` marker to change when a visual appears.
4. Run `git-movie film storyboard.yaml script.md --preview` to look at the
   first three scenes quickly, then without `--preview` for the full render.

What protects your edits:

- **No silent overwrite.** A stage remembers the hash of what it wrote. If the
  file on disk is different, the stage writes `FILE.new` beside it and warns.
  `--force` overwrites. A file git-movie did not write counts as edited.
- **One segment at a time.** `git-movie script storyboard.yaml --scene s07`
  asks the model for a new take on `s07` only. Every other segment is kept
  byte for byte, and only an edit to `s07` itself diverts the result to
  `script.md.new`.
- **Refs are checked.** Every `[sha]` and `[path:10-40@sha]` is checked against
  the repository each time a file is read. A ref that no longer holds is a
  warning in `storyarc.md` and `script.md`, and an error in `storyboard.yaml`
  (with the scene id and line), because the film cannot draw code that is not
  there.
- **Cheap reruns.** Git analysis, model replies, speech and rendered scenes
  are cached in the workdir (`./.git-movie` by default) by a hash of their
  inputs. Running a stage again with nothing changed calls no model and
  renders nothing. Changing one scene re-renders one scene.

## Commands

Common flags, on every command:

| Flag | Meaning |
|---|---|
| `--workdir DIR` | caches and intermediates (default `.git-movie`) |
| `--llm PROVIDER/MODEL` (alias `--model`) | the model for this run |
| `--dry-run` | print the plan and estimates; call nothing, write nothing |
| `--verbose`, `-v` | more progress on stderr |
| `--force` | overwrite hand-edited outputs; in `film`, render every scene again |
| `--out`, `-o` | the output file (a directory for `all`) |

`storyarc` and `all` choose the history:

| Flag | Meaning |
|---|---|
| `<repo>` or `--repo PATH\|URL` | a path, or a URL (cloned bare into the workdir) |
| `--from REV`, `--to REV` | after `--from`, up to and including `--to` |
| `--since DATE`, `--until DATE` | by date; combined with `--from`/`--to` |
| `--branch NAME` | default: the checked-out branch |
| `--path PATH` | only commits touching this path (repeatable; for monorepos) |
| `--exclude GLOB` | leave these paths out, and never send them to the model (repeatable) |
| `--redact` | mask emails, credentials and token-shaped strings in every prompt |

Later stages read the repository and range from the file they are given;
`--repo` overrides the location.

| Command | Its own flags |
|---|---|
| `storyboard [storyarc.md]` | `--target-length 5m` (also `90s`, `2m30s`; default from `config.json`) |
| `script [storyboard.yaml]` | `--tone documentary\|technical\|casual`, `--scene ID`, `--storyarc FILE` |
| `film [storyboard.yaml] [script.md]` | `--preview`, `--preview-scenes N`, `--scene ID`, `--no-audio`, `--subtitles`, `--tts NAME`, `--voice NAME` |
| `config` | asks about the voice, the film length and the model, and saves the answers |
| `doctor` | `--init` writes starter config files, `--probe` asks the model for one word |
| `fixture DIR` | creates the 65-commit demo repository the tests use |

## Models

The models live in `~/.git-movie/llm.json` (or `$GIT_MOVIE_HOME/llm.json`), in
the same format as channel-atlas: opencode's v2 `model` and `providers`, read
with the same parser ([`llm-config-files`](https://crates.io/crates/llm-config-files)).
A provider is a server or a subscription, and each has models. A provider
block can be pasted from `opencode.json`.

```jsonc
{
  "model": "ollama/qwen3:latest",          // the model in use
  "providers": {
    "ollama": {                             // a server
      "package": "aisdk:@ai-sdk/openai-compatible",
      "settings": { "baseURL": "http://localhost:11434/v1", "timeout": 600000 },
      "models": { "qwen3:latest": {}, "gemma4:31b": { "body": { "max_tokens": 8000 } } }
    },
    "claude-code": {                        // a subscription, through the claude CLI
      "package": "claude-cli",
      "models": { "claude-sonnet-5": {} }
    },
    "openai": {                             // a metered API
      "package": "aisdk:@ai-sdk/openai",
      "env": ["OPENAI_API_KEY"],
      "models": { "gpt-5": {} }
    }
  }
}
```

The model for a run is `--llm PROVIDER/MODEL`, else `$GIT_MOVIE_LLM`, else
`model` in the file. A provider with a single model can be named alone
(`--llm claude-code`). `git-movie doctor` lists every model with how it is
reached (local, subscription, pay-as-you-go).

| Key | Meaning |
|---|---|
| `package` | `aisdk:@ai-sdk/openai-compatible`, `aisdk:@ai-sdk/openai`, or `claude-cli` |
| `env` | environment variables that may hold the key, tried in order |
| `settings.baseURL` | the endpoint; for `claude-cli`, the program to run |
| `settings.apiKey` | the key itself, or `{env:NAME}` |
| `settings.timeout` | milliseconds for a whole request (default 600000) |
| `body` | fields sent as they are with every request, the provider's overridden by the model's. `max_tokens` caps the reply (default: `max_tokens` in `config.json`); `reasoning_effort` (`none`, `low`, ...) is worth setting for local reasoning models |
| `modelID` | what to send as the model, when it differs from the key under `models` |

Anthropic and Google models are reached through `openai-compatible` and the
vendor's own OpenAI-compatible endpoint. An `openai-compatible` provider never
falls back to another provider's key: name the variable in `env`.

Every request asks for JSON that matches a schema, at temperature 0. A reply
that breaks the schema, cites a commit that does not exist, or names a line
range outside its file is sent back with the errors, up to two times. After
that the stage fails and says what was wrong.

**What is sent.** Commit subjects, file paths and line counts; the README and
manifests; the code of the most-worked-on source files and of the passages
shown in the film. Files whose names look like secrets (`.env*`, `*.pem`,
`*.key`, `id_rsa*`, `*credentials*`, `*secret*`, `.npmrc`, ...) and anything
matching `--exclude` are never sent. `--redact` also masks emails, URLs with
credentials, and token-shaped strings. With a local server, nothing leaves
your network.

### Prompts

The prompts are files, not strings in the code:
`crates/git-movie-core/prompts/*.md`. To tune one, copy it to
`~/.git-movie/prompts/` under the same name and edit it. Bump its `version`
so cached replies from the old text are not reused. A `{{placeholder}}` the
program does not fill is an error, not a silent blank.

## Settings

Run `git-movie config` to set these by answering questions. It shows what
each setting can be (the two narration technologies, the voices of the one
you pick, the models in `llm.json`); Enter keeps the current value:

```text
$ git-movie config
Narration technology:
  say     macOS speech. Nothing to install; sounds synthetic unless ...
  kokoro  a neural voice that runs on this machine. Sounds natural; ...
   1. say
   2. kokoro
Technology [say]: 2

Voice of the narration (kokoro):
   1. default
   2. af_heart
   ...
   9. bm_george
Voice [default]: 9

Length of a film when --target-length is not given, e.g. 5m, 90s, 2m30s.
Length [5m]:

Model: writes the story, the storyboard and the narration.
   1. claude-code/claude-sonnet-5
   2. ollama/qwen3:latest
Model [claude-code/claude-sonnet-5]:

Wrote /Users/you/.git-movie/config.json.
```

It rewrites `config.json` with the standard comments (comments you added
yourself are not kept) and changes only the `"model"` line of `llm.json`.

The file it writes is `~/.git-movie/config.json` (or
`$GIT_MOVIE_HOME/config.json`). It can also be edited by hand: comments
are allowed, a missing file means the defaults, an unknown key is an error:

```jsonc
{
  "tts": {
    "provider": "say",   // "say" (macOS) or "kokoro" (local neural voice)
    "voice": "",         // "" is the provider's default; else a name from
                         // say -v '?'  or  npx hyperframes tts --list
    "rate": 175          // words per minute (say only)
  },
  "wpm": 150,            // used to estimate narration length
  "lead_s": 0.4,         // silence before each scene's narration
  "tail_s": 0.8,         // silence after it
  "max_tokens": 16000,   // cap on reply tokens per model call
  "max_commits": 20000,  // longer histories are sampled evenly
  "target_length": "5m"  // film length when --target-length is not given
}
```

## Voices

Two providers speak the narration, both on this machine:

| `tts` | What | Voices |
|---|---|---|
| `say` | macOS `say`. Always there, sounds synthetic. | `say -v '?'` |
| `kokoro` | Kokoro, a neural voice, run through `npx hyperframes tts`. | `npx hyperframes tts --list` (default `af_heart`) |

Kokoro needs Node.js (`npx`) and a Python that can import `kokoro_onnx`
and `soundfile`. git-movie uses the virtual environment
`~/.git-movie/kokoro` when it exists, which avoids a system Python too new
for the packages:

```sh
uv venv --python 3.12 ~/.git-movie/kokoro
uv pip install --python ~/.git-movie/kokoro/bin/python kokoro-onnx soundfile
git-movie doctor     # "text to speech (kokoro)" should say ok
```

The first use downloads the model (about 340 MB). Set `HYPERFRAMES_PYTHON`
to use another Python.

`git-movie script` writes the provider and voice from `config.json` into
the front matter of `script.md`, and `film` reads them from there:

```yaml
tts: kokoro
voice: bm_george
```

To re-record a film with another voice, change those two lines and run
`git-movie film` again. No model is called, and speech already made is
reused from the cache. A `script.md` without the two lines uses
`config.json`.

There are three places to choose a voice. The first one that says
something wins:

1. **The command line**, for one run, leaving the files alone:

   ```sh
   git-movie film --tts kokoro --voice am_michael --out movie-michael.mp4
   ```

2. **`script.md`**, for one film: `tts` and `voice` in the front matter,
   as above. One segment can have its own voice in the comment under its
   heading (`<!-- voice: bf_emma | ... -->`); that beats `--voice` and the
   front matter, so a second speaker stays a second speaker.

3. **`~/.git-movie/config.json`**, for every film you make from now on.
   `git-movie config` sets it by asking, and lists the voices to pick from.
   `git-movie script` copies this into each new `script.md`:

   ```jsonc
   "tts": { "provider": "kokoro", "voice": "af_heart" }
   ```

   The starter file selects `say` with the system voice, because that
   works on any Mac with nothing installed. `say` sounds much better with
   one of Apple's Enhanced or Premium voices, a free download in System
   Settings → Accessibility → Spoken Content → System Voice → Manage
   Voices; name it in `voice`.

## File formats

### `storyarc.md`

YAML front matter, a comment that says what is safe to edit, then nine
sections in a fixed order. Items are `### ID: Title` headings followed by
`- key: value` lines; a key may repeat.

```markdown
---
repo: /path/to/repo
range: {}
first_sha: 2d78800...
to_sha: 1f8b637...
bucket: week
generated_at: 2024-09-01T00:00:00Z
tool_version: 0.1.0
input_hash: 137e0ac0...
model: ollama/qwen3:latest
---
## Purpose
A paragraph, with refs.
### Sources
- evidence: [README.md@42993ba]
- shift: how the stated purpose changed, if it did

## Phases
### P1: The index (2024-01-01 → 2024-04-25)
- theme: Build the index and a CLI.
- modules: src/index, src/cli
- features: Word index
- evidence: [2d78800]

## Features
### F1: Search
- description: Find a word in the index.
- introduced: 2024-01-01 [2d78800]
- changed: 2024-04-22 [f0fc367] linear search replaced by binary search
- removed: (only if it was)
- evidence: [2d78800] [f0fc367]

## Turning Points
### T1: From library to server (2024-05-06)
- before: A library with a CLI.
- after: (inference) The server appears to become the product.
- kind: inference
- evidence: [ae7c246] [42993ba]

## Bursts and Trends
### B1: Documentation push (2024-07-15)
- why: (inference) Likely preparing the server for users.
- evidence: [06150c9]
### R1: Server work
- direction: rising
- why: ...
- evidence: [ae7c246]

## Algorithms
### A1: Binary search over the sorted index
- location: [src/index/search.rs:4-15@1f8b637]
- reason: It is the lookup every query goes through.
- summary: It halves the sorted index until the word is found.
- history: [2d78800] [f0fc367]

## Narrative Arc
### ACT1: A word index
- phases: P1
- summary: A small library takes shape.

## Confidence and Caveats
### Facts (from git)
- 65 commits by 4 authors.
### Inferences
- (inference) The CLI was removed because the server replaced it.
### Caveats
- A short history.

## Metrics
(tables generated from git; editing them changes nothing)
```

| Section | Item ids | Keys |
|---|---|---|
| Purpose | none | a paragraph; `evidence`, `shift` under `### Sources` |
| Phases | `P1`... | `(start → end)` in the heading; `theme`, `modules`, `features`, `evidence` |
| Features | `F1`... | `description`, `introduced`, `intensified`*, `changed`*, `removed`, `evidence` |
| Turning Points | `T1`... | `(date)` in the heading; `before`, `after`, `kind` (`fact` or `inference`), `evidence` |
| Bursts and Trends | `B1`..., `R1`... | bursts: `(when)`, `why`, `evidence`; trends: `direction`, `why`, `evidence` |
| Algorithms | `A1`... | `location` (a ref with lines), `reason`, `summary`, `history` |
| Narrative Arc | `ACT1`... | `phases`, `summary` |
| Confidence and Caveats | none | bullet lists under `Facts`, `Inferences`, `Caveats` |
| Metrics | none | generated |

\* may repeat. Inferences are written with "(inference)" and hedged words, so
that what git shows and what was concluded stay apart.

**Refs.** `[a1b2c3d]` is a commit (7 to 40 hex digits). `[path@a1b2c3d]` is a
file at a commit. `[path:40-88@a1b2c3d]` adds a line range, 1-based and
inclusive.

### `storyboard.yaml`

The JSON Schema is `crates/git-movie-core/schemas/storyboard.schema.json`.
Errors name the file, the line, and the scene.

```yaml
version: 1
repo: /path/to/repo
to_sha: 1f8b637...
target_length_s: 300.0
style:
  theme: dark                 # or light
  resolution: 1920x1080
  fps: 30
  code_max_lines: 18          # most lines of code on screen at once
  syntax_theme: base16-ocean.dark
  colors: {bg: '#0f1419', panel: '#1a2028', fg: '#e6e6e6', muted: '#8a94a3',
           accent: '#f2b84b', add: '#5fbf77', del: '#e0626b'}
scenes:
- id: s02
  title: A faster search
  act: ACT1
  phase: P1
  importance: 4               # 1-5: its share of the film, when first generated
  target_duration_s: 40.0     # what the script aims for; edit freely
  narrative_purpose: See the search change.
  narration_hint: Explain the binary search.
  evidence: ['[src/index/search.rs:4-15@f0fc367]']
  visuals:
  - id: v1
    kind: diff_view
    params: {to: f0fc367, path: src/index/search.rs}
  - id: v2
    kind: algorithm_explainer
    params:
      commit: f0fc367
      path: src/index/search.rs
      lines: [4, 15]
      steps:
      - {text: Keep a low and a high bound., lines: [5, 5]}
      - {text: Halve the range each time., lines: [6, 12]}
    sync_to: cue:v2           # appears when the narration reaches [[cue: v2]]
```

**Timing.** A visual starts at its `sync_to` cue if the script has that cue,
else at its `start` (seconds into the scene). Visuals with neither share the
time between their neighbours evenly. Each visual stays until the next one
starts. Screen time is allotted by `importance`, not by commit count.

**Visual kinds.**

Every visual is `{id, kind, params}` plus optional timing (`sync_to: "cue:<visual id>"`, or `start` and `duration` in seconds from the start of the scene). `commit` values are shas as they appear in refs. `lines` are `[first, last]`, 1-based, inclusive. Dates are `YYYY-MM-DD`.

| kind | params | shows |
|---|---|---|
| `title_card` | `title`, `subtitle?` | A full-screen title. |
| `text_card` | `heading?`, `lines` (1-6 short strings) | A heading and bullet lines that appear one by one. |
| `timeline` | `markers?`: `[{date, label}]`, `phases?`: `[{start, end, label}]` | Commits over time as bars, phases as bands, markers at turning points. |
| `code_view` | `commit`, `path`, `lines?`, `highlight?`: `[[first, last], ...]`, `annotations?`: `[{line, text}]` | Syntax-highlighted code at one commit; scrolls when long. |
| `diff_view` | `to`, `path`, `from?` (default: the parent of `to`), `focus_lines?` (in the new file) | An animated before/after diff: deletions fade, additions arrive. |
| `code_morph` | `path`, `steps`: 2-6 of `{commit, lines?, label?}`, `symbol?` (a function or type name to follow when a step has no `lines`) | One piece of code changing shape across several commits. |
| `algorithm_explainer` | `commit`, `path`, `lines`, `steps`: 1-6 of `{text, lines?}` | Code on the left, numbered plain-language steps on the right; each step lights up its lines. |
| `feature_lifeline` | `features`: 1-8 of `{name, start, end?, intensified?: [date]}` | Swim lanes: when each feature lived, with marks where it intensified. |
| `stats_counter` | `stats`: 1-4 of `{label, value}` or `{label, metric}`; `metric` is one of `commits`, `authors`, `lines_added`, `lines_deleted`, `modules`, `days` | Numbers counting up. |
| `quote_commit_message` | `commit` | A commit message as a quotation, with author and date. |
| `transition` | `style`: `cut`, `fade` or `wipe` | How the next visual enters. |
| `churn_heatmap` | `top?` (number of modules) | Modules against time, coloured by lines changed. (placeholder card for now) |
| `treemap_evolution` | none | The file tree growing over time. (placeholder card for now) |
| `architecture_diagram` | `commit?`, `compare_to?` | Modules and dependencies at a commit. (placeholder card for now) |
| `author_activity` | none | Who worked when. (placeholder card for now) |

Syntax themes: `base16-ocean.dark`, `base16-eighties.dark`,
`base16-mocha.dark`, `base16-ocean.light`, `InspiredGitHub`,
`Solarized (dark)`, `Solarized (light)`.

To add a kind: add its parameters to `Params` in
`crates/git-movie-core/src/storyboard/model.rs`, a row to
`prompts/visual-reference.md` and the schema, and a renderer in
`crates/git-movie-render/src/visuals/`.

### `script.md`

```markdown
---
storyboard_hash: 4be1...
tone: documentary
wpm: 150
generated_at: 2024-09-01T00:00:00Z
tool_version: 0.1.0
model: ollama/qwen3:latest
tts: say
voice: ''
---
## Lexicon
- wordbook: word book
- kubectl: cube control

## s01: What wordbook is
<!-- voice: narrator | target: 20s | estimate: 19s (48 words) -->
This is wordbook, a small word index [2d78800]. [[cue: v2]] Here is its
history, week by week.

## s02: A faster search
<!-- voice: Daniel (English (UK)) | target: 40s | estimate: 37s (93 words) -->
In April, the search was rewritten [f0fc367]. ...
```

- One `## scene-id: Title` segment per scene. The id must be a scene's id.
- `[[cue: ID]]` marks where the visual with that id appears. Refs and cues
  are never spoken and never appear in subtitles.
- The comment under each heading is regenerated. Only its `voice` is read:
  `narrator` is the default voice, any other value is a voice of the
  provider for that segment.
- `tts` and `voice` in the front matter say who speaks the film; see
  [Voices](#voices).
- **Lexicon**: `- term: how to say it`. Whole-word matches are replaced in
  what is spoken, not in the subtitles.
- When a segment's estimated length is more than 30% from its scene's
  `target_duration_s`, `script` says how many words to trim or add.

## How the analysis works

`storyarc` first measures, without any model (`crates/git-movie-core/src/analysis/`):

- **Buckets.** Days for histories under 60 days, weeks under 3 years, months
  beyond. A module is the first path component, or the first two under a
  container directory (`src/parser`, `crates/core`).
- **Change points.** For each boundary between buckets, compare the `w`
  buckets before with the `w` after (`w = max(2, n/10)`) on three signals: the
  Jensen-Shannon divergence of the module mix, the same for the
  commit-message vocabulary, and the log ratio of the commit rate. Each is
  divided by its own median over the history (never below a floor: 0.05 for a
  divergence, 0.25 for the rate). A boundary is a change point when its
  strongest signal is a local peak and at least 3. The report names the signal
  and the top modules before and after.
- **Bursts.** For each module, the robust z-score of its lines changed per
  bucket, `(x - median) / (1.4826 · MAD)`. A burst is a run with z ≥ 3.5 that
  holds at least 15% of that bucket's changes, at most `max(3, n/8)` buckets
  long, and at least 2% of all changed lines.
- **Trends.** A Mann-Kendall test on each module's share of the changes
  (|Z| ≥ 1.96 over at least 6 buckets), with Sen's slope.
- **Also:** TF-IDF terms per phase, conventional-commit types, issue
  references, the birth and death of modules, renames, hotspots, large
  deletions, manifest changes, counts of public definitions at the start and
  the end, and the README and manifests at both ends.

Then the model interprets, by map-reduce: one summary per chunk of each
measured phase, one choice of the two to five code passages worth
explaining, and one reduce into the story arc. The model never sees the raw
history, only these compact summaries.

Edge cases: an empty repository or range is an error. A shallow clone is
analysed with a warning. Merge commits are counted but not analysed. Binary
files are counted, never shown. Vendored and generated paths (`vendor/`,
`node_modules/`, lock files, `*.min.js`, ...) are left out. Histories over
`max_commits` are sampled evenly, and the file says so. Commits whose
messages say nothing (`wip`, `fix`) are described to the model by their
files instead. Commit messages in any language are tokenized; no stemming is
applied.

## Development

```sh
just test      # 105 tests; the render smoke test needs ffmpeg and ffprobe
just lint      # cargo fmt --check, clippy -D warnings
just stills    # draw every visual kind to target/stills/*.png
just golden    # regenerate the golden storyarc.md after an intended change
just deploy    # ci, release build, copy to ~/.local/bin (or: just deploy /some/bin)
```

| Crate | Contents |
|---|---|
| `git-movie-core` | git access, analysis, filters, refs, LLM layer, prompts, the three file formats, stages 1-3 |
| `git-movie-render` | canvas and fonts, visuals, text to speech, ffmpeg, the film stage |
| `git-movie` | the command line, `doctor`, integration tests |

The tests build a small repository with fixed dates and authors
(`git_movie_core::fixture`), so its commit shas, and the golden file, are
the same on every machine. The model in tests is a scripted fake.

`DESIGN.md` records the decisions and `docs/` holds the original spec.

## Limitations

- Narration is macOS `say` or Kokoro, both on this machine. There is no
  cloud voice.
- `churn_heatmap`, `treemap_evolution`, `architecture_diagram` and
  `author_activity` are accepted and validated, but drawn as a labelled
  placeholder card.
- Public API changes are a count of definition lines by pattern, not a
  parse.
- Fonts are the bundled DejaVu Sans and DejaVu Sans Mono; `style.font_ui`
  and `style.font_code` are recorded but not yet used to load other fonts.
- Text is laid out left to right with one font, so scripts that need shaping
  or fallback fonts (Arabic, CJK) will not draw correctly in visuals.

## License

MIT OR Apache-2.0. The bundled DejaVu fonts have their own license:
`crates/git-movie-render/assets/fonts/LICENSE-DejaVu.txt`.
