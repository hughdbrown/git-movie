# Hyperframes Composition Brief: git-movie

## Objective
Create a short launch-style brag video for git-movie.

## Output
- Composition directory: `brag-output/composition/`
- Rendered video: `brag-output/brag.mp4`
- Format: landscape, 1920x1080, 30 fps
- Duration: 38.75 seconds (user asked for 30 to 40)

## Source Material
- Project root: the git-movie repository
- Primary files read: `README.md`, `crates/git-movie-render/src/visuals/mod.rs` (theme),
  `examples/walkdir/` (storyarc.md, storyboard.yaml, script.md, walkdir.mp4, walkdir.srt)
- Product name: git-movie
- Tagline: "Turn a git repository's history into a short, narrated video"
- Key visual to show: real footage from `examples/walkdir/walkdir.mp4`, cut to
  `assets/footage/walkdir-cuts.mp4` (five clips: 13.2s, 19.4s, 35.6s, 44.9s, 55.0s in the source)
- Copy that must appear verbatim (trimmed where marked with an ellipsis):
  - `git-movie all https://github.com/BurntSushi/walkdir --out walkdir`
  - `storyarc: wrote walkdir/storyarc.md`
  - `storyboard: wrote walkdir/storyboard.yaml (6 scenes, 2m00s planned)`
  - "what happened, with evidence", "the scene-by-scene visual plan", "the narration", "the video, plus movie.srt"
  - "Only scene s03 is spoken and rendered again."
  - "The repository is only ever read."

## Creative Direction
- Tone preset: polished
- Creative direction: a quiet product film in the tool's own visual language
- Angle: nobody reads a git log; git-movie reads it and returns a film, with an editable text file at every step
- Hook: "196 commits. Eleven years." then "Nobody reads a git log."
- Outro: "The repository is only ever read."
- Avoid: generic SaaS language, abstract filler, any redesign away from the renderer's theme

## Visual Identity
- Background #0F1419, panel #1A2028, text #E6E6E6, muted #9AA3AD, accent #F2B84B, add #5FBF77, delete #E0626B
- Fonts: DejaVu Sans (400, 700) and DejaVu Sans Mono, shipped in `assets/fonts/` from the renderer's own assets
- LOOK: flat dark ground, one amber accent, panels with 2px #2B3440 borders, no gradients except one amber radial glow at the bottom edge
- BANNED: Inter, purple or blue gradients, floating or pulsing loops on titles, click rings

## Storyboard
Use the storyboard in `brag-output/brag-plan.md` as the creative contract.
1. Hook, 4.39s: two lines over a wall of commit hashes
2. Reveal, 4.35s: wordmark, underline, tagline
3. One command, four files, 8.73s: typed command, real output, four file cards
4. The film, 10.90s: five real clips with labels
5. Edit and run again, 6.55s: script.md segment, film command, the one-scene re-render line
6. Outro, 3.83s: wordmark, read-only line, URL

## Audio
- Music: `assets/music/bed.mp3` (happy-beats-business-moves-vol-12), volume 0.15 under the Kokoro narration (`assets/voice/vo1..6.wav`, voice af_heart), 1.5s fade out
- Cue source: bundled preset `happy-beats-business-moves-vol-12-by-ende-dot-app.music-cues.json`
- Beat-locked: 8.74, 17.47, 35.47. Beat grid: cards at 12.02 / 13.11 / 14.20 / 15.29; footage cuts at 19.66 / 21.84 / 24.02 / 26.20
- Audio-reactive: the bottom glow's opacity follows smoothed RMS extracted with the media-use helper at 10 samples a second
- SFX: sparse, chosen from the low high-frequency-risk files in `sfx-analysis.md`

## Hyperframes Instructions
Single-file composition (`index.html`), one timed section per scene, the footage and
audio as root-level clips. `npx hyperframes check` is the gate before render.
