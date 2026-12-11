---
storyboard_hash: 745cdbba95c13218fae17238031bfdaccb6a49149fb697f33ac9091b9447f19f
tone: documentary
wpm: 150
generated_at: 2026-12-11T22:39:54Z
tool_version: 0.1.0
model: claude-code/claude-haiku-5-5
---
<!--
git-movie script. Input of `git-movie film`, with storyboard.yaml.

Safe to edit:
  - the narration text of any segment
  - `[[cue: v2]]` markers: the visual with that id appears when the voice
    reaches the marker. The id must be a visual of the segment's scene.
  - refs like [sha] or [path:10-40@sha]: kept as evidence, never spoken
  - the Lexicon: `- term: how to say it`
Keep:
  - one `## scene-id: Title` heading per storyboard scene
The comment line under each heading is regenerated; only its voice is
read. Regenerate one segment with
`git-movie script storyboard.yaml --scene ID`; the others are left alone.
-->

## Lexicon
- walkdir: walk dir
- POSIX: poh six

## s01: What walkdir is, and where it began
<!-- voice: narrator | target: 17s | estimate: 19s (47 words) -->
walkdir is a Rust library for walking a directory tree, entry by entry, for Rust developers [README.md@bb6dbca]. [[cue: v2]] Its first README, in twenty fifteen, called it a work in progress, destined for the standard file module [README.md@688f267]. [[cue: v3]] Recursion arrived three days later [eaf24e4]. A custom entry type followed within the week [a25285e].

## s02: Docs, Windows fixes and the turn to a rewrite
<!-- voice: narrator | target: 17s | estimate: 18s (46 words) -->
From late twenty sixteen, the work turned to documentation and Windows. The commit rate rose from about one and a half a month to nearly five [da8c02d] [c40025c]. [[cue: v2]] The Windows libraries were moved under a section that applies only to Windows builds [7fc4ba5]. After February twenty eighteen, activity slowed [26dc0f5] [73eb575].

## s03: The 2019 rewrite
<!-- voice: narrator | target: 28s | estimate: 29s (73 words) -->
In May twenty nineteen, one commit, titled feat, exclamation mark, rewrite the entire crate, rebuilt the library. [85a9d66] [[cue: v2]] It added about seventeen thousand lines and removed nearly three thousand. [85a9d66] Git dates it the seventh of May, though its manifest looks newer, so that date deserves caution. [[cue: v3]] The new Windows code opens a directory without following links. [src/os/windows/dir.rs:116-133@bb6dbca] It then checks the open handle rather than the path, and rejects anything that is not a directory. [src/os/windows/dir.rs:116-133@bb6dbca]

## s04: Safe handles on Windows and Unix
<!-- voice: narrator | target: 23s | estimate: 26s (65 words) -->
On Windows, a file is deleted through its open handle, not its path. The code marks that handle for deletion. If access is denied, as with read-only files, it retries with POSIX rules that ignore the read-only flag. [src/os/windows/dir.rs:152-184@bb6dbca] [[cue: v2]] On Unix, a directory descriptor becomes a C directory stream. That stream takes ownership of the descriptor, and a wrapper stops Rust closing it a second time. [src/os/unix/dir.rs:237-251@bb6dbca]

## s05: Quiet years, then a gap
<!-- voice: narrator | target: 12s | estimate: 14s (34 words) -->
After the January twenty twenty release, commits nearly stopped [00df609]. [[cue: v2]] Fourteen followed in four and a half years, mostly small additions and upkeep [0b3ff12]. Then almost two years passed [6fd031c], until work resumed in November twenty twenty-six [efd1012].

## s06: The return: a cursor, a major version, and where it stands
<!-- voice: narrator | target: 23s | estimate: 29s (73 words) -->
The version moved from two point five point one to three point oh [5afe4c8]. The commit messages give no reason for the jump. [[cue: v2]] The build step sets a floor of two open handles when links are followed, and one otherwise [src/cursor/traversal.rs:99-121@bb6dbca]. A kept parent handle gives up one slot. The limit is then raised to that floor, so the walk can always open the next directory. [[cue: v3]] In all, one hundred ninety-six commits by forty-two authors [bb6dbca].
