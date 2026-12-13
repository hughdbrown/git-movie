# Brag Plan: git-movie

## What is this app?
git-movie turns a git repository's history into a short, narrated video that
explains the project: what it is, how it evolved, where it changed direction,
and how its most important algorithms work.

## The angle
Nobody reads a git log. git-movie reads it for you and hands back a film, and
every step on the way is a plain text file you can edit. The video shows a real
run on a public repository (BurntSushi/walkdir, 196 commits) and then plays the
film that run produced. The centrepiece is the tool's real output, not a mockup.

## Hook (first 4 seconds)
"196 commits. Eleven years." lands over a wall of real walkdir commit hashes,
then "Nobody reads a git log." in amber.

## Key moments (the middle)
- The one command: `git-movie all https://github.com/BurntSushi/walkdir --out walkdir`,
  with the real output lines from the README's worked example.
- Four files arriving one by one as each stage finishes: storyarc.md,
  storyboard.yaml, script.md, movie.mp4.
- Five real clips from `examples/walkdir/walkdir.mp4`: feature lifelines, the
  commits-per-month timeline, the quoted rewrite commit, the line counters, and
  a step-by-step code walkthrough.
- The edit loop: a line of `script.md` with its `[85a9d66]` evidence ref, the
  `film` command, and "Only scene s03 is spoken and rendered again."

## Outro / punchline
The wordmark, then "The repository is only ever read." and the repo URL.

## User flow worth showing
Run one command on a repository → four text files appear, one per stage → watch
the film → edit one line of the script and render only that scene again.

## Tone
- Preset: polished
- Creative direction: a quiet product film in the tool's own visual language
- Interpretation: steady pace, few words per scene, long enough holds to read;
  the footage does the showing. No jokes that the project does not make.

## Format: landscape, 1920x1080
## Duration: 38.75 seconds (the user asked for 30 to 40, which overrides the 15-25 default)

## Visual identity (from the project)
Taken from the renderer's default theme in `crates/git-movie-render/src/visuals/mod.rs`
and its bundled fonts.
- Background: #0F1419
- Panel: #1A2028
- Accent: #F2B84B
- Text: #E6E6E6 (muted text #9AA3AD, lighter than the renderer's #808080 so small type passes contrast)
- Add / delete: #5FBF77 / #E0626B
- Display font: DejaVu Sans Bold
- Body font: DejaVu Sans; code in DejaVu Sans Mono
- Strongest visual element: the title card (white title, amber underline, grey subtitle) and the film itself

## Share copy (draft)
git-movie turns a repository's git history into a short narrated video. One
command, four text files you can edit, one film.

## Audio direction
- Role: steady, clean bed with sparse accents
- Music: happy-beats-business-moves-vol-12 (109.96 BPM), volume 0.15 (ducked under the narration for the whole video), fades out over the last 1.5s
- Music cue guidance: bundled preset read. Strong cues used: 8.74 (terminal scene opens),
  17.47 (film starts), 35.47 (wordmark lands). Beat grid: file cards at 12.02, 13.11,
  14.20, 15.29 (every other beat, so each is readable); footage cuts at 19.66, 21.84, 24.02, 26.20.
- Audio-reactive treatment: subtle; the amber glow at the bottom of the frame follows the music's loudness.
- SFX posture: sparse. Soft thuds on the hook line, the wordmark and the film start; a few
  keypresses while commands type; soft drops as files arrive; one bell on the final wordmark.
- Restraint rule: no sound on footage cuts; nothing louder than the music bed's peaks.

## Storyboard

### Scene 1 — Hook — 4.39s (0 to 4.39)
A dim wall of real walkdir commit hashes drifts upward. "196 commits. Eleven years."
arrives word by word; "Nobody reads a git log." follows in amber at 1.64 and holds.
Sequential/interaction: two lines, one after the other.
Audio intent: quiet opening, one soft thud on the second line.
Transition mood: soft → Scene 2

### Scene 2 — Reveal — 4.35s (4.39 to 8.74)
"git-movie" wordmark, amber underline drawing out, and the README's first sentence:
"Turn a git repository's history into a short, narrated video."
Sequential/interaction: none.
Audio intent: thud as the wordmark lands.
Transition mood: clean → Scene 3

### Scene 3 — One command, four files — 8.73s (8.74 to 17.47)
A terminal types the real command. The real output lines appear, and as each
stage reports, its file card arrives on the right: storyarc.md ("what happened,
with evidence"), storyboard.yaml ("the scene-by-scene visual plan"), script.md
("the narration"), movie.mp4 ("the video, plus movie.srt").
Sequential/interaction: typed command; four cards one by one, each held until the scene ends.
Audio-coupled idea: keypresses while typing, a click on enter, a soft drop per card.
Transition mood: clean → Scene 4

### Scene 4 — The film — 10.90s (17.47 to 28.37)
Real footage from the walkdir film in a framed player, five clips of about 2.2s,
each with a short label: "Feature lifelines", "Commits per month, with turning
points", "The commit that changed direction", "Numbers counted from git",
"Algorithms, step by step".
Sequential/interaction: five clips cut on the beat; one label per clip.
Audio intent: thud when the film starts, then let the music carry the cuts.
Transition mood: clean → Scene 5

### Scene 5 — Edit and run again — 6.55s (28.37 to 34.92)
The script.md segment for scene s03 with its `[85a9d66]` ref. The over-literal
phrase is marked. "Edit the line.", the `film` command types, then "Only scene
s03 is spoken and rendered again."
Sequential/interaction: phrase marked, command typed.
Audio-coupled idea: keypresses on the command.
Transition mood: soft → Scene 6

### Scene 6 — Outro — 3.83s (34.92 to 38.75)
"git-movie" lands at 35.47 with a bell. "The repository is only ever read." and
github.com/hughdbrown/git-movie hold to the end.
Audio intent: bell on the wordmark, music fades.

**Music mood for this video:** steady, clean
**Audio summary:** a steady bed from start to finish, soft accents on the three big landings, typing and file-drop sounds where the screen shows them, and a fade under the final line.

## Voiceover script
Kokoro, voice `af_heart`, made with `npx hyperframes tts`. One clip per scene in
`composition/assets/voice/`, so a line can be re-recorded without retiming the rest.

| Clip | Starts | Line |
|---|---|---|
| vo1 | 0.5 | Years of decisions, buried in commit messages. |
| vo2 | 4.9 | git-movie digs them out, and tells the story. |
| vo3 | 10.6 | One command. Every stage leaves behind a plain text file you can open and change. |
| vo4 | 18.0 | And this is what comes out. Charts, quotes and code, drawn from the real commits. |
| vo5 | 28.9 | Don't like how a sentence sounds? Change it. The rest of the film stays put. |
| vo6 | 36.0 | Your history, finally watchable. |
