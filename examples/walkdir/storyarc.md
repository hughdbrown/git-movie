---
repo: https://github.com/BurntSushi/walkdir
range: {}
first_sha: 688f267f75ee705429065e5d55e565b925e2e6c5
to_sha: bb6dbca7b471660a19899fb28f391ac8dbc686f5
bucket: month
exclude: []
redact: false
sampled: false
generated_at: 2026-12-11T22:39:54Z
tool_version: 0.1.0
input_hash: 68d1837a7f63c9b8919f920c71da9e44b8d9c80feaf31d3aeeba6dd6e3554358
model: claude-code/claude-haiku-5-5
---
<!--
git-movie storyarc. This file is the input of `git-movie storyboard`.

Safe to edit:
  - any text: the purpose, names, themes, summaries, reasons
  - add, remove or reorder `### ID: Title` items within a section
  - the `(date)` or `(start → end)` in an item heading
  - `- key: value` lines; a key may repeat (several `- changed:` lines)
Keep:
  - the front matter, and the `## Section` headings and their order
  - ids unique within the file (P1, F1, T1, B1, R1, A1, ACT1)
  - refs in the forms [sha] and [path:10-40@sha]; they are checked
    against the repository, and a ref that no longer exists is reported
`## Metrics` is generated from git. Editing it changes nothing.
-->

## Purpose

walkdir is a Rust library crate that recursively walks a directory tree and yields its entries through an iterator (WalkDir::new(path).into_iter()). Its README describes it as a cross-platform library for walking directories efficiently, with support for following symbolic links, controlling the number of open file descriptors, pruning entries efficiently, and robustness against TOCTOU errors. It is aimed at Rust developers who need directory traversal in their programs. The repository also ships walkdir-list, a workspace CLI that lists directory trees with selectable backends and is used for benchmarks against find, nftw, fts and Python's os.walk. The manifest describes the crate as 'Recursively walk a directory', with keywords directory, recursive, walk and iterator, and category filesystem.

### Sources
- evidence: [README.md@bb6dbca] [Cargo.toml@bb6dbca] [README.md@688f267]
- shift: At the start (2015) the README called it 'A Rust library for efficiently walking a directory recursively' and said it was 'a work in progress and (hopefully) destined for std::fs'. At the end it is a finished cross-platform crate with feature descriptions, a minimum-Rust-version policy, a benchmark section and a CLI. The std::fs aspiration no longer appears in the README.

## Phases

### P1: Prototype and first releases (2015-09-17 → 2016-10-31)
- theme: A prototype becomes a small library: recursive walk, depth limits, a custom DirEntry type, sorting and Windows support via winapi, with a large polish pass in late September 2015.
- modules: src, (root), examples
- features: F1, F2, F3, F4, F5, F6, F7, F20
- evidence: [688f267] [eaf24e4] [daf1ee1] [da8c02d]

### P2: Documentation, Windows fixes and API cleanup (2016-11-24 → 2018-02-21)
- theme: Doc cross-linking and Errors sections, Windows bug fixes, contents_first and io_error, renamed iterator types, removal of WalkDirIterator, and the switch to the same-file crate.
- modules: src, (root), examples
- features: F4, F5, F6, F7, F10, F11, F12, F20
- evidence: [c40025c] [26dc0f5] [fb40eaf] [88566c4]

### P3: Maintenance, the 2019 rewrite and the CI move (2018-04-09 → 2020-01-11)
- theme: Symlink and same-file-system fixes, then a breaking rewrite of the whole crate in May 2019 with rewritten tests, a new walkdir-list binary, a .github directory, and the move to the Rust 2018 edition.
- modules: src/tests, src, src/os
- features: F1, F3, F7, F8, F9, F12, F13, F14, F15, F16
- evidence: [73eb575] [85a9d66] [bab4066] [ed87b1e]

### P4: Quiet maintenance and small API additions (2020-05-07 → 2024-12-31)
- theme: Sparse activity: sorting helpers, a follow_root_links option, a FusedIterator implementation, CI upkeep, README doctests and version bumps from 2.3.2 to 2.5.0.
- modules: src, src/tests, .github
- features: F1, F5, F8, F15
- evidence: [0b3ff12] [6fd031c] [dcc527d] [3be5734]

### P5: Cursor API, Linux statx and the 3.x release (2026-11-21 → 2026-12-09)
- theme: After a long gap, a symlink-loop fix, Android and 32-bit Linux builds, Linux statx metadata, a new shallow directory cursor API, and release commits from 2.5.1 to 3.0.0 and 3.1.0.
- modules: src/cursor, src/os, (root)
- features: F8, F15, F16, F17, F18, F19
- evidence: [efd1012] [10863c9] [a2b43cf] [5afe4c8] [bb6dbca]

## Features

### F1: Recursive directory walk
- description: Walks a directory tree recursively and yields its entries through the WalkDir builder and its iterator.
- introduced: 2015-09-20 [eaf24e4]
- changed: 2019-05-07 [85a9d66]: full crate rewrite under a feat! commit
- changed: 2019-05-25 [e09ce1c]: internals re-arranged
- changed: 2024 (per P4 summary): FusedIterator implemented [3be5734]
- evidence: [eaf24e4] [85a9d66] [e09ce1c] [3be5734]

### F2: Min and max depth limits
- description: Limits how deep a walk goes, through min and max depth settings.
- introduced: Within P1 (2015-09-17 to 2016-10-31); exact date not in material [76e3ffd]
- changed: Within P1: tweak to when max-depth pruning happens, plus depth tests [4918e08]
- evidence: [76e3ffd] [0964a44] [4918e08]

### F3: Skipping the current directory
- description: Lets a caller skip the directory currently being visited (skip_current_dir).
- introduced: Within P1; exact date not in material [4918e08]
- changed: Within P1: applies only when the entry is a directory [188c06d]
- changed: 2018-04 to 2020-01 (P3): skip_current_dir fix [7e0754a]
- evidence: [4918e08] [188c06d] [7e0754a]

### F4: Custom DirEntry type
- description: Entries come back as a crate-defined DirEntry rather than a raw filesystem entry.
- introduced: 2015-09-23 [a25285e]
- changed: Within P1: stopped storing the underlying fs::DirEntry [7b73fde]
- changed: 2018-04-09 [73eb575]: DirEntry::into_path added
- evidence: [a25285e] [7b73fde] [73eb575]

### F5: Sorting walked entries
- description: Lets callers sort the entries a walk produces.
- introduced: Within P1; exact date not in material [28c1fc7]
- intensified: 2021 (per P4 summary): convenience sort routines on WalkDir [461f4a8]
- changed: Within P1: sort_by bug fixed [3fa7b1b]
- changed: Within P2 (2016-11-24 to 2018-02-21): sorter callback receives whole DirEntry values [71ceae7]
- evidence: [28c1fc7] [3fa7b1b] [71ceae7] [461f4a8]

### F6: Same-file check (is_same_file)
- description: A helper that tests whether two paths refer to the same file; first exposed publicly, later moved to the same-file crate.
- introduced: Within P1; exact date not in material [737af4f]
- changed: Within P2: internal same-file code replaced by the same-file crate [88566c4]
- changed: 2019-05-07 [85a9d66]: same-file 1.0.6 listed as a dependency
- removed: Within P2: is_same_file re-export and deprecated function removed [f4de7b9] [86238d6]
- evidence: [737af4f] [88566c4] [f4de7b9] [86238d6] [85a9d66]

### F7: Windows support
- description: Windows-specific code paths and their dependencies, which changed several times.
- introduced: 2015-11-05 [bdd4893] (winapi replaces libc)
- intensified: Within P2: Windows cleanups, symlink-check optimisation and OneDrive traversal fix [0f4441f]
- changed: 2015-11-08 [b110cd8]: kernel32-sys bumped to 0.2
- changed: 2016-06-14 [7fc4ba5]: Windows dependencies moved under a cfg(windows) target
- changed: Within P2: winapi and kernel32 dependencies removed [a9f4140]
- changed: Within P3: hand-written FFI replaced by winapi-util [8b72d93]
- changed: 2023-03-16 [21be522]: winapi target dependency removed
- changed: End state: windows-sys target dependency with a list of Win32 features [Cargo.toml@bb6dbca]
- changed: End state: directory-handle opening without following links, in src/os/windows/dir.rs [src/os/windows/dir.rs:116-133@bb6dbca]
- evidence: [bdd4893] [b110cd8] [7fc4ba5] [0f4441f] [a9f4140] [8b72d93] [21be522] [Cargo.toml@bb6dbca] [src/os/windows/dir.rs:116-133@bb6dbca]

### F8: Symbolic link handling
- description: Detection of symlinks, following them (including at the root), and loop detection.
- introduced: Not dated in the material; the first symlink-related fix shown is in P3 [6f72fce]
- intensified: 2023 (P4): follow_root_links option added [dcc527d]
- changed: Within P3 (2018-04-09 to 2020-01-11): false positive in path_is_symlink fixed [6f72fce]
- changed: Within P3: symlink at the traversal root fixed [83b7a24]
- changed: 2026-11-21 (P5): loop detection extended to symlinks that point above the root [efd1012]
- evidence: [6f72fce] [83b7a24] [7e0754a] [dcc527d] [efd1012]

### F9: Same-file-system option
- description: Keeps a traversal on the file system where it started.
- introduced: Within P3 (2018-04-09 to 2020-01-11); exact date not in material [9a29218]
- changed: End state: the benchmark command in the README passes --same-file-system to walkdir-list [README.md@bb6dbca]
- evidence: [9a29218] [README.md@bb6dbca]

### F10: contents_first ordering
- description: Yields a directory's contents before the directory itself.
- introduced: Within P2 (2016-11-24 to 2018-02-21); exact date not in material [c43a71f]
- intensified: Later in P2: example added [4e4c9c4]
- evidence: [c43a71f] [4e4c9c4]

### F11: io::Error inspection (io_error)
- description: Lets callers inspect the underlying io::Error of a walk error.
- introduced: Within P2; exact date not in material [64e50c8]
- changed: Within P2: conversion to io::Error keeps more context [b03670e]
- evidence: [64e50c8] [b03670e]

### F12: Minimum Rust version and edition
- description: The minimum supported rustc version, the CI toolchain and the language edition.
- introduced: Within P2: minimum Rust version raised to 1.16.0 [dbc7827]
- changed: Within P2: CI bumped to 1.17 [8a18c8a]
- changed: Within P3: minimum raised from 1.23 to 1.34.0, and an MSRV policy documented in the README [19f24b8] [580acab] [8e757b1]
- changed: 2020-01-11 [ed87b1e]: switched to the Rust 2018 edition
- changed: 2019-05-07 [85a9d66]: manifest reads edition 2024 and rust-version 1.85 (date anomaly, see caveats)
- changed: End state: README states edition 2024 and minimum rustc 1.85.0 [README.md@bb6dbca]
- evidence: [dbc7827] [8a18c8a] [19f24b8] [580acab] [8e757b1] [ed87b1e] [85a9d66] [README.md@bb6dbca]

### F13: Quickcheck property tests
- description: Property-based tests built on quickcheck and rand.
- introduced: 2015-09-21 [ec511ef] (rand 0.3) and 2015-09-23 [a25285e] (quickcheck 0.2)
- removed: Inside the May 2019 burst window; exact date not in material [5d16163]
- evidence: [ec511ef] [a25285e] [5d16163]

### F14: Test suite in src/tests
- description: The test directory that replaced the single src/tests.rs file.
- introduced: 2019-05-05 [011973f] (src/tests.rs moved to src/tests/old.rs; the src/tests module is born)
- intensified: 2019-05-05 [4235b63]: tests rewritten (+1247 / -787 lines)
- changed: 2019-05-07 [85a9d66]: src/tests/recursive.rs is the largest file changed in the crate rewrite
- removed: src/tests/old.rs was later deleted; date not in material [011973f]
- evidence: [011973f] [4235b63] [85a9d66]

### F15: CI and build targets
- description: Continuous integration configuration and the set of supported build targets.
- introduced: 2018-08-25 [80a0804] (ci/ directory)
- intensified: 2019-05-07 [85a9d66]: .github directory appears
- intensified: 2020-05 to 2024 (P4): CI updated to latest OS versions [61a185f]
- changed: Within P3: CI moved to GitHub Actions [901cada]; exact date not in material
- changed: 2024 (P4): repair commit with message 'ci: fix it' [b0d16b7]
- changed: Dated 2026-11 to 2026-12 (P5): i686-linux-android and armv7-linux-androideabi builds, with .github touched [e84e2e7]
- removed: The ci/ module's last change is dated 2020-01-11; the commit that removed it is not identified in the material
- evidence: [80a0804] [901cada] [85a9d66] [61a185f] [b0d16b7] [6fd031c] [e84e2e7]

### F16: walkdir-list command-line binary
- description: A workspace CLI that lists directory trees with selectable traversal backends; used for benchmarks.
- introduced: 2019-05-01 [526d70b]
- changed: 2019-05-07 [85a9d66]: manifest rewritten; description changed from a playing-with-walkdir tool to a tool that lists directory contents with different backends
- changed: 2026-11-21 [3247c3a]: warning cleanup; homepage added to walkdir-list/Cargo.toml
- changed: End state: README benchmark runs walkdir-list recursive --backend cursor [README.md@bb6dbca]
- evidence: [526d70b] [85a9d66] [3247c3a] [README.md@bb6dbca]

### F17: Cursor API (shallow directory listing)
- description: A cursor that lists one directory level at a time, and a traversal backend built on it (src/cursor).
- introduced: Within P5 (2026-11-21 to 2026-12-09); exact date not in material [10863c9]
- changed: 2026-12-09 [bb6dbca]: 3.1.0 release follows the cursor API and updates CHANGELOG.md (per P5 summary)
- evidence: [10863c9] [src/cursor/traversal.rs:99-121@bb6dbca] [src/os/unix/dir.rs:237-251@bb6dbca] [bb6dbca]

### F18: Linux statx metadata
- description: Reads file metadata on Linux through the statx system call.
- introduced: 2026-12-08 [a2b43cf] (PR #228 per P5 summary; 222 lines added)
- changed: 2026-12-08 [1c7788f]: metadata split into metadata/common.rs, and linux.rs renamed to statx.rs
- evidence: [a2b43cf] [1c7788f]

### F19: Changelog generation (inferred)
- description: (inference) Release notes appear to be generated from git history by a cliff.toml configuration; the messages do not say so.
- introduced: 2026-12-08 [5afe4c8] (cliff.toml added; inferred)
- changed: 2026-12-09 [bb6dbca]: CHANGELOG.md updated
- evidence: [5afe4c8] [bb6dbca]

### F20: Documentation and README
- description: Doc comments and the README. Docs gained cross-links and Errors sections, and the README was rewritten.
- introduced: 2015-09-27 [daf1ee1] (docs in the polish pass: 'Lots of polish. Docs. Refactoring. Simplifying.')
- intensified: Within P2 (2016-11-24 to 2018-02-21): cross-linked doc comments, Errors sections and docs.rs links [c40025c] [378cb07]
- changed: End state: README rewritten to describe symlinks, fd limits, pruning and TOCTOU robustness; date of the rewrite not in material [README.md@bb6dbca]
- evidence: [daf1ee1] [c40025c] [378cb07] [README.md@bb6dbca]

## Turning Points

### T1: Documentation and Windows push begins (2016-11-01)
- before: P1: prototype and 0.1.x polish, about 1.6 commits per month
- after: P2: doc cross-linking, Windows fixes and API renames, about 4.9 commits per month; first P2 commit c40025c on 2016-11-24
- kind: fact
- evidence: [da8c02d] [c40025c]

### T2: Activity drops to maintenance level (2018-03-01)
- before: P2: docs, API churn and Windows fixes, about 5.1 commits per month, ending with 26dc0f5 on 2018-02-21
- after: P3 opens on 2018-04-09 with 73eb575 and runs at about 1.6 commits per month, with symlink and same-file-system fixes
- kind: inference
- evidence: [26dc0f5] [73eb575]

### T3: Full crate rewrite (2019-05-07)
- before: P3 maintenance: a single src/tests.rs file, no walkdir-list, no .github directory
- after: A rewritten crate with src/tests/, src/os, src/cursor, .github and the walkdir-list workspace member; commit 85a9d66 is titled 'feat!: rewrite the entire crate'
- kind: fact
- evidence: [85a9d66] [526d70b] [011973f] [4235b63]

### T4: Last change of the 2019 era, then years of sparse commits (2020-01-11)
- before: P3: the 2019 rewrite and its follow-up tests and internals, about 2.2 commits per month
- after: P4: 14 commits in roughly 4.5 years, about 0.2 per month, with small API additions and CI upkeep
- kind: inference
- evidence: [ed87b1e] [00df609] [bab4066] [0b3ff12]

### T5: Return after a gap of almost 23 months (2026-11-21)
- before: P4: sparse maintenance; last commit 6fd031c on 2024-12-31
- after: P5: symlink-loop fix (efd1012), then cursor API, statx and target work, 10 commits in about 18 days
- kind: inference
- evidence: [6fd031c] [efd1012] [10863c9]

### T6: Major version bump from 2.5.1 to 3.0.0 (2026-12-08)
- before: Version 2.5.1 (c00aa73, 2026-11-21), whose only content is the version bump
- after: Version 3.0.0 with cliff.toml (5afe4c8), then 3.1.0 on 2026-12-09 (bb6dbca); the messages give no reason for the major bump
- kind: fact
- evidence: [c00aa73] [5afe4c8] [bb6dbca]

## Bursts and Trends

### B1: September 2015: src took 3280 changed lines (77% of the month) and the root took 742 lines, the peak of the early bursts. (2015-09-01 to 2015-09-30)
- why: The commit daf1ee1 message reads 'Lots of polish. Docs. Refactoring. Simplifying.' (+1121 / -617 in src/lib.rs). (inference) The month appears to cover the prototype and its first big polish pass, since the first commit 688f267 precedes the recursive walker added in eaf24e4.
- evidence: [daf1ee1] [688f267] [eaf24e4]

### B2: May 2019: src/tests took 8536 changed lines (36% of the month), src 6018 (25%) and src/os 5411 (23%). (2019-05-01 to 2019-05-31)
- why: The commits are titled 'feat!: rewrite the entire crate' (85a9d66), 'tests: rewrite them' (4235b63) and 'internals: re-arrange implementation' (e09ce1c). (inference) The burst is the rewrite and its immediate follow-up; the messages do not say why the rewrite was needed.
- evidence: [85a9d66] [4235b63] [e09ce1c]

### R1: src's share of changed lines fell from 83% early to 35% late; the crate's own source is a shrinking fraction of the work.
- direction: fading
- why: The 2019 rewrite spread changes over src/tests, src/os, src/cursor and .github, and the later phases have few commits, so src's share falls (Mann-Kendall Z = -2.92).
- evidence: [eaf24e4] [85a9d66] [10863c9]

### R2: src/tests rose from 0% to 16% of changed lines; testing work became a larger share over time.
- direction: rising
- why: The tests were moved into a directory (011973f) and rewritten (4235b63, 85a9d66). Mann-Kendall Z = 2.93. The share is measured on small late-period samples, so the magnitude is uncertain.
- evidence: [011973f] [4235b63] [85a9d66]

### R3: .github rose from 0% to 27% of changed lines, the largest late-period movement in the measured set.
- direction: rising
- why: The CI directory was born in the 2019 rewrite (85a9d66), and later CI upkeep (61a185f, b0d16b7, 6fd031c) and the Android build work (e84e2e7) touched it. Mann-Kendall Z = 3.32. The share rests on a few commits, so it is noisy.
- evidence: [85a9d66] [61a185f] [e84e2e7] [6fd031c]

### R4: The examples directory fell from 3% to 0% of changed lines and was dead by 2019-05-01.
- direction: fading
- why: The examples were part of the 2015 layout (eaf24e4); the module table records its last activity at 2019-05-01, the month of the rewrite.
- evidence: [eaf24e4]

## Algorithms

### A1: Iterative open of a directory handle without following links
- location: [src/os/windows/dir.rs:116-133@bb6dbca]
- reason: Shows how walkdir avoids TOCTOU races. It opens the target with a flag that stops it from following a reparse point (a symlink or junction), then checks the object it actually opened, not the path it was given.
- summary: open_nofollow opens a directory relative to an optional parent handle, using a flag that opens a symbolic link itself rather than its target. It then asks the open handle for its own metadata and rejects the handle unless it is a directory. Checking the opened object rather than the path means the check cannot be fooled by a path swap made after the open.
- history: [85a9d66]

### A2: Deleting a file with a POSIX-semantics fallback
- location: [src/os/windows/dir.rs:152-184@bb6dbca]
- reason: This is the core of how a file is removed relative to an open directory handle on Windows. It includes a fallback for read-only files that the ordinary delete path rejects.
- summary: remove_file opens the entry with delete access and without following links, then marks it for deletion. If that fails with access denied, as happens for read-only files, it retries with POSIX delete semantics that ignore the read-only attribute. If the retry is not supported, it returns the original error.
- history: [85a9d66]

### A3: Turning a descriptor into a directory stream without double close
- location: [src/os/unix/dir.rs:237-251@bb6dbca]
- reason: Shows how walkdir hands a directory file descriptor to the C library's directory-stream API. The ownership handling is the part that makes the design safe.
- summary: into_cursor converts an open directory descriptor into a directory stream with fdopendir, which takes ownership of the descriptor. The descriptor is wrapped in ManuallyDrop so Rust does not close it a second time. The descriptor stays usable for relative operations while the stream is alive.
- history: [85a9d66]

### A4: Clamping the open-descriptor budget to a safe minimum
- location: [src/cursor/traversal.rs:99-121@bb6dbca]
- reason: This is where the user-set limit on open file descriptors becomes the real working limit. It explains why the walker can always make progress even with a very small limit.
- summary: build_inner sets the minimum number of open handles, which is 2 when links are followed and 1 otherwise. When a parent handle is kept, it reduces the budget by one if the platform supports relative operations. It then raises the configured limit to at least that minimum, so the traversal can always open the next directory.
- history: [85a9d66] [10863c9]

## Narrative Arc

### ACT1: A prototype becomes a documented library
- phases: P1, P2
- summary: In its first 16 months the crate went from a 2015 prototype with a single large polish pass to a documented library with a custom DirEntry type, sorting, depth limits, Windows support and a series of API cleanups. In late 2016 and 2017 most of the work was documentation, Windows fixes and renaming, and about 80 commits landed in P2, with contributors beyond the maintainer appearing mainly in 2017. The viewer should take away that the library's shape was largely set by 2018.

### ACT2: A quiet maintainer, then a rewrite
- phases: P3, P4
- summary: Activity fell to about 1.6 commits a month in 2018, then, after symlink and same-file fixes, the maintainer rewrote the whole crate in May 2019 with new tests, a CLI and a .github directory. From 2020 the project went almost silent: 14 commits in about four and a half years, mostly sorting helpers, a follow_root_links option, a FusedIterator and CI upkeep. The viewer should take away that the 2019 rewrite is the project's dividing line and that the next four years were maintenance.

### ACT3: A return with a cursor API and a major version
- phases: P5
- summary: After almost 23 months with no commits in the measured history, work resumed in November 2026 with a symlink-loop fix, Android and 32-bit Linux build support, Linux statx metadata and a shallow directory cursor API. The release commits moved the crate from 2.5.1 to 3.0.0 and then 3.1.0 within three days. The viewer should take away that the history ends in a burst of activity whose cause the commits do not state.

## Confidence and Caveats

### Facts (from git)
- The history has 196 commits from 2015-09-17 [688f267] to 2026-12-09 [bb6dbca], by 42 authors; Andrew Gallant authored 137 of them, and the next most active author has 5 (Michal Budzynski, 2017).
- Measured phases: P1 42 commits, P2 80, P3 50, P4 14, P5 10; 7 merge commits are excluded from the analysis.
- No commit appears in the measured phases between 2024-12-31 [6fd031c] and 2026-11-21 [efd1012], a gap of almost 23 months.
- The busiest month is the first one, 2015-09, with 21 commits; the monthly histogram has long runs of zero months after 2020.
- The most-changed file is src/lib.rs: 6466 lines across 97 commits, present at the end.
- The largest single commit is 85a9d66 (2019-05-07): +16933 / -2863 lines, subject 'feat!: rewrite the entire crate'.
- The largest 2015 commit is daf1ee1 (2015-09-27): +1121 / -617 in src/lib.rs, subject 'Lots of polish. Docs. Refactoring. Simplifying.'
- Version series from manifests: 0.1.0 [688f267] (2015-09-17), 0.1.1 to 0.1.3 [8a8a892] [b5c643a] [457ed4e] (2015-09-27), 0.1.4 [6d98d0b] (2015-11-05), 0.1.5 [29d4ea9] (2015-11-08), 0.1.6 [585ef59] (2016-08-31), 0.1.7 [66e9c05] (2016-09-16), 2.3.1 [00df609] (2020-01-11), 2.3.2 [abf3a15] (2021-03-22), 2.3.3 [1547668] (2023-03-16), 2.4.0 [037c5e1] (2023-09-05), 2.5.0 [4f26be4] (2024-03-01), 2.5.1 [c00aa73] (2026-11-21), 3.0.0 [5afe4c8] (2026-12-08), 3.1.0 [bb6dbca] (2026-12-09).
- The manifest version table does not record the 1.x and 2.0–2.2 bumps that the phase summaries mention; the version chain between 0.1.7 and 2.3.1 is not verified from the manifest history.
- The license changed from MIT/Apache-2.0 [688f267] to Unlicense/MIT [daf1ee1] (2015-09-27), then to 'Unlicense OR MIT' in the 2019 rewrite [85a9d66].
- Modules born in the 2019 rewrite: walkdir-list (2019-05-01, [526d70b]), src/tests (2019-05-05, [011973f]), .github, src/cursor and src/os (2019-05-07, [85a9d66]). The examples module dies at 2019-05-01 [eaf24e4].
- Dependencies by era: libc replaced by winapi and kernel32-sys [bdd4893] (2015-11-05); quickcheck 0.2 [a25285e] (2015-09-23) and rand 0.3 [ec511ef] (2015-09-21), dropped in May 2019 [5d16163]; the same-file crate in P2 [88566c4]; same-file 1.0.6 in the 2019 manifest; windows-sys 0.101 and libc 0.2.190 in the final manifest [Cargo.toml@bb6dbca].
- The final manifest sets edition 2024, rust-version 1.85, a workspace with walkdir-list, and dev-dependencies anyhow, doc-comment, insta and tempfile [Cargo.toml@bb6dbca].
- Public definitions counted 0 at the start [688f267] and 196 at the end; the largest counts at the end are in src/cursor/dir.rs (41) and src/walk.rs (34).
- The README changed from one paragraph saying the crate was 'destined for std::fs' [README.md@688f267] to a full description with an MSRV policy, examples, a performance section and a benchmark of walkdir-list against find, nftw, fts and os.walk [README.md@bb6dbca].
- Renames in the final stretch: src/tests.rs became src/tests/old.rs [011973f]; src/os/unix/metadata.rs became metadata/common.rs and linux.rs became statx.rs [1c7788f], both dated 2026-12-08.
- Author counts: Jérémie Lawson 4, opilarium 4, Igor Gnatenko 3, Yufeng Wang 3, Guillaume Gomez 2 (2019–2020), and others with 2 or fewer commits.

### Inferences
- (inference) The project began as a crate skeleton with Cargo.toml and README at 688f267, and the recursive walker arrived at eaf24e4 three days later, so the 2015 burst is likely the prototype being shaped into a library.
- (inference) The 2016-11 surge in commit rate and its documentation focus suggest the library was being prepared for wider use, though the commits do not say so.
- (inference) The 2018 slowdown after P2 and the near-silence from 2020 look like the maintainer's attention moving elsewhere; the cause is not stated in any commit.
- (inference) The May 2019 rewrite is the crate's main architectural change: its messages say 'rewrite the entire crate' and 're-arrange implementation', and its follow-ups rewrite the tests.
- (inference) The 2026 cursor API and the walkdir-list --backend cursor benchmark suggest the cursor is a new traversal backend, not only a listing helper.
- (inference) The 2025-11-01 change point (module mix shifting from .github to src) falls inside the 23-month gap and is likely an artifact of very sparse data, not a real change in direction.
- (inference) The public-definition count of 0 at the start is likely a measurement artifact of the early layout rather than evidence that the API was absent; the first commit already has a public WalkDir in its prototype history.
- (inference) The Windows dependency history (winapi, then removed, then winapi-util, then removed again, then windows-sys) suggests repeated attempts to minimise FFI; no commit in the material adds windows-sys, so its origin is not established.
- (inference) The changelog tooling (cliff.toml) is inferred from the file name and the release commit 5afe4c8; no message names it.
- (inference) The 2019-05-07 commit's manifest (edition 2024, rust-version 1.85, anyhow 1.0.105) does not match a 2019 date, which suggests the date is an author or rebase date, or that the history was rewritten; which one is not determinable from the material.

### Caveats
- Date anomaly: 85a9d66 is dated 2019-05-07 but its manifest uses edition 2024, rust-version 1.85, same-file 1.0.6 and walkdir-list's anyhow 1.0.105. The 2019 timing of the rewrite and the edition and MSRV timeline cannot be trusted without checking the git dates.
- Gap: the measured phases show no commits between 2024-12-31 and 2026-11-21. Merge commits (7) were excluded from analysis and could sit in that gap; the history may also be incomplete (not shallow, but possibly filtered or rewritten).
- The 2025-11-01 change point and the 0.1 to 0.2 commit rate on either side of it are built from almost no commits and should not be read as a real turning point.
- Many features are dated only to their phase, because no date appears in the material for their introducing commit (for example 76e3ffd, 28c1fc7, 9a29218, 901cada, 5d16163, 10863c9). Those are marked 'exact date not in material'.
- Feature evidence and phase themes come from summaries written from commit messages and file lists, not from reading each diff. Commit messages are low-information for 27% of commits, and many messages are one or two words, such as 'ci: fix it'.
- Release versions in the phase summaries (1.0.0 on 2016-10-29, 1.0.2 to 2.1.4, 2.2.x) are not in the manifest table; they are unverified against the Cargo.toml history.
- 21be522 is described two ways: the manifest table shows the winapi target dependency removed, while the P4 summary calls it an internal refactor removing about 44 lines. Both are reported; the commit does both as far as the material shows.
- Trend shares for P4 (14 commits) and P5 (10 commits) rest on very few commits, so the rising .github share (27%) and the falling src share are noisy.
- The public-definition counts (0 at the start, 196 at the end) come from a crude per-file count and are not a reliable measure of API growth.
- The history ends 2026-12-09, two days before the analysis date of 2026-12-11; any later work is not covered.
- Contributor information is from a list of names and counts only; no contributor roles or intentions are asserted, and no contact details are included.

## Metrics

### Overview

| Metric | Value |
|---|---|
| Range | 2015-09-17 to 2026-12-09 ([688f267] to [bb6dbca]) |
| Commits | 196 |
| Merge commits (not analysed) | 7 |
| Authors | 42 |
| Lines | +25934 / -7473 |
| Binary file changes | 0 |
| Time bucket | month |
| Shallow clone | no |
| Low-information commit messages | 27% |
| Conventional-commit types | chore 6, ci 11, docs 1, feat 2, fix 3, style 4, test 4 |
| Issue/PR references in messages | 79 |
| Public definitions | 0 at [688f267] → 196 at the end |

Commits per month, from 2015-09-01: 21 0 4 0 0 0 0 0 0 2 0 4 4 7 2 2 10 0 1 0 1 14 11 3 4 16 0 1 3 12 0 1 1 1 0 13 0 2 3 0 0 0 0 2 9 5 3 0 0 0 0 0 10 0 0 0 1 0 0 0 0 0 0 1 0 0 2 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 2 0 1 0 0 0 2 1 0 0 0 0 2 0 0 0 0 0 1 0 0 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 3 7

### Measured phases

| Id | Start | End | Commits | Top modules | Distinctive terms | First | Last |
|---|---|---|---|---|---|---|---|
| P1 | 2015-09-17 | 2016-10-31 | 42 | src, (root), examples | update, bump, rust, tweak, depth, initial | [688f267] | [da8c02d] |
| P2 | 2016-11-24 | 2018-02-21 | 80 | src, (root), examples | docs, links, added, doc, walkdir, add | [c40025c] | [26dc0f5] |
| P3 | 2018-04-09 | 2020-01-11 | 50 | src/tests, src, src/os | ci, deps, update, msrv, quickcheck, switch | [73eb575] | [bab4066] |
| P4 | 2020-05-07 | 2024-12-31 | 14 | src, src/tests, .github | api, ci, cfg, add, testing, readme | [0b3ff12] | [6fd031c] |
| P5 | 2026-11-21 | 2026-12-09 | 10 | src/cursor, src/os, (root) | chore, linux, release, fix, above, android | [efd1012] | [bb6dbca] |

### Change points

A boundary where the mix of modules, the commit rate or the vocabulary of commit messages differs sharply between the periods before and after it. Score is in multiples of a typical boundary.

| Date | Score | Signals | Modules before | Modules after | Commits/bucket before → after |
|---|---|---|---|---|---|
| 2016-11-01 | 3.0 | commit rate | src, (root), examples | src, (root), examples | 1.6 → 4.9 |
| 2018-03-01 | 3.1 | commit rate | src, (root), examples | src, examples, (root) | 5.1 → 1.6 |
| 2020-02-01 | 3.8 | commit rate | src/tests, src, src/os | (root), src | 2.2 → 0.2 |
| 2025-11-01 | 4.0 | module mix | .github, (root) | src, src/tests, (root) | 0.1 → 0.2 |

### Bursts

Short periods where one module took far more work than is normal for it (robust z-score ≥ 3.5 and ≥ 15% of all changed lines).

| Module | Start | End | Lines | Peak share | Peak z | Largest commits |
|---|---|---|---|---|---|---|
| (root) | 2015-09-01 | 2015-09-30 | 742 | 17% | 20.0 | [daf1ee1] [688f267] [eaf24e4] |
| src | 2015-09-01 | 2015-09-30 | 3280 | 77% | 10.9 | [daf1ee1] [a25285e] [ec511ef] |
| src | 2019-05-01 | 2019-05-31 | 6018 | 25% | 20.0 | [85a9d66] [e09ce1c] [5d16163] |
| src/os | 2019-05-01 | 2019-05-31 | 5411 | 23% | 20.0 | [85a9d66] |
| src/tests | 2019-05-01 | 2019-05-31 | 8536 | 36% | 20.0 | [85a9d66] [4235b63] [e09ce1c] |

### Trends

Modules whose share of all changed lines rises or falls steadily (Mann-Kendall, |Z| ≥ 1.96).

| Module | Direction | Share early → late | Z |
|---|---|---|---|
| src | fading | 83% → 35% | -2.92 |
| src/tests | rising | 0% → 16% | 2.93 |
| examples | fading | 3% → 0% | -2.46 |
| .github | rising | 0% → 27% | 3.32 |

### Modules

| Module | Born | First commit | Died | Files alive / seen | Lines changed |
|---|---|---|---|---|---|
| (root) | 2015-09-17 | [688f267] | - | 10 / 17 | 1425 |
| examples | 2015-09-20 | [eaf24e4] | 2019-05-01 | 0 / 1 | 452 |
| src | 2015-09-20 | [eaf24e4] | - | 8 / 12 | 12616 |
| compare | 2015-09-27 | [daf1ee1] | - | 3 / 3 | 107 |
| ci | 2018-08-25 | [80a0804] | 2020-01-11 | 0 / 1 | 74 |
| walkdir-list | 2019-05-01 | [526d70b] | - | 2 / 3 | 1160 |
| src/tests | 2019-05-05 | [011973f] | - | 14 / 15 | 8891 |
| .github | 2019-05-07 | [85a9d66] | - | 3 / 3 | 370 |
| src/cursor | 2019-05-07 | [85a9d66] | - | 3 / 3 | 2619 |
| src/os | 2019-05-07 | [85a9d66] | - | 21 / 23 | 5693 |

### Hotspots

| File | Lines changed | Commits | At the end |
|---|---|---|---|
| src/lib.rs | 6466 | 97 | present |
| src/tests/recursive.rs | 4643 | 8 | present |
| src/cursor/traversal.rs | 1786 | 2 | present |
| src/tests.rs | 1348 | 20 | deleted |
| src/walk.rs | 1238 | 1 | present |
| src/oldlib.rs | 1126 | 1 | present |
| src/os/windows/dir.rs | 977 | 1 | present |
| src/tests/util.rs | 882 | 7 | present |
| src/cursor/dir.rs | 811 | 2 | present |
| src/tests/old.rs | 788 | 2 | deleted |
| walkdir-list/main.rs | 760 | 3 | deleted |
| src/same_file.rs | 688 | 7 | deleted |

### Large deletions and rewrites

| Commit | Date | Lines | Largest file | Subject |
|---|---|---|---|---|
| [daf1ee1] | 2015-09-27 | +1121 / -617 | src/lib.rs | Lots of polish. Docs. Refactoring. Simplifying. |
| [4235b63] | 2019-05-05 | +1247 / -787 | src/tests/recursive.rs | tests: rewrite them |
| [85a9d66] | 2019-05-07 | +16933 / -2863 | src/tests/recursive.rs | feat!: rewrite the entire crate |
| [e09ce1c] | 2019-05-25 | +689 / -633 | src/lib.rs | internals: re-arrange implementation |

### Manifest changes

| Commit | Date | Manifest | Added | Removed |
|---|---|---|---|---|
| [688f267] | 2015-09-17 | Cargo.toml | [package]; name = "walkdir"; version = "0.1.0"  #:version; authors = ["Andrew Gallant <jamslam@gmail.com>"]; description = "Recursively walk a directory."; documentation = "http://burntsushi.net/rustdoc/walkdir/" |  |
| [eaf24e4] | 2015-09-20 | Cargo.toml | [dependencies]; libc = "0.1"; [dev-dependencies]; docopt = "0.6"; rustc-serialize = "0.3" |  |
| [ec511ef] | 2015-09-21 | Cargo.toml | rand = "0.3" |  |
| [a25285e] | 2015-09-23 | Cargo.toml | quickcheck = "0.2" |  |
| [daf1ee1] | 2015-09-27 | Cargo.toml | license = "Unlicense/MIT" | license = "MIT/Apache-2.0" |
| [8a8a892] | 2015-09-27 | Cargo.toml | version = "0.1.1"  #:version | version = "0.1.0"  #:version |
| [b5c643a] | 2015-09-27 | Cargo.toml | version = "0.1.2"  #:version | version = "0.1.1"  #:version |
| [457ed4e] | 2015-09-27 | Cargo.toml | version = "0.1.3"  #:version | version = "0.1.2"  #:version |
| [bdd4893] | 2015-11-05 | Cargo.toml | kernel32-sys = "0.1"; winapi = "0.2" | libc = "0.1" |
| [6d98d0b] | 2015-11-05 | Cargo.toml | version = "0.1.4"  #:version | version = "0.1.3"  #:version |
| [b110cd8] | 2015-11-08 | Cargo.toml | kernel32-sys = "0.2" | kernel32-sys = "0.1" |
| [29d4ea9] | 2015-11-08 | Cargo.toml | version = "0.1.5"  #:version | version = "0.1.4"  #:version |
| [7fc4ba5] | 2016-06-14 | Cargo.toml | [target.'cfg(windows)'.dependencies] | [dependencies] |
| [585ef59] | 2016-08-31 | Cargo.toml | version = "0.1.6"  #:version | version = "0.1.5"  #:version |
| [66e9c05] | 2016-09-16 | Cargo.toml | version = "0.1.7"  #:version | version = "0.1.6"  #:version |
| [ed87b1e] | 2020-01-11 | Cargo.toml | edition = "2018" |  |
| [00df609] | 2020-01-11 | Cargo.toml | version = "2.3.1"  #:version | version = "2.3.0"  #:version |
| [abf3a15] | 2021-03-22 | Cargo.toml | version = "2.3.2"  #:version | version = "2.3.1"  #:version |
| [21be522] | 2023-03-16 | Cargo.toml |  | [target.'cfg(windows)'.dependencies.winapi]; version = "0.3"; features = ["std", "winnt"] |
| [1547668] | 2023-03-16 | Cargo.toml | version = "2.3.3"  #:version | version = "2.3.2"  #:version |
| [037c5e1] | 2023-09-05 | Cargo.toml | version = "2.4.0"  #:version | version = "2.3.3"  #:version |
| [4f26be4] | 2024-03-01 | Cargo.toml | version = "2.5.0"  #:version | version = "2.4.0"  #:version |
| [3247c3a] | 2026-11-21 | Cargo.toml |  | homepage = "https://github.com/BurntSushi/walkdir" |
| [3247c3a] | 2026-11-21 | walkdir-list/Cargo.toml |  | homepage = "https://github.com/BurntSushi/walkdir" |
| [c00aa73] | 2026-11-21 | Cargo.toml | version = "2.5.1"  #:version | version = "2.5.0"  #:version |
| [85a9d66] | 2019-05-07 | Cargo.toml | license = "Unlicense OR MIT"; edition = "2024"; rust-version = "1.85"; resolver = "3"; same-file = "1.0.6"; [target.'cfg(any(unix, all(target_os = "wasi", target_env = "p1")))'.dependencies.libc] | license = "Unlicense/MIT"; exclude = ["/ci/*", "/.travis.yml", "/appveyor.yml"]; edition = "2018"; [badges]; travis-ci = { repository = "BurntSushi/walkdir" }; appveyor = { repository = "BurntSushi/walkdir" } |
| [85a9d66] | 2019-05-07 | walkdir-list/Cargo.toml | version = "0.1.0"; publish = false; description = "List directory contents using different traversal backends"; edition = "2024"; rust-version = "1.85"; anyhow = "1.0.105" | publish = false; name = "walkdir-bin"; version = "0.0.0"; authors = ["Andrew Gallant <jamslam@gmail.com>"]; description = "A simple command line tool for playing with walkdir on the CLI."; documentation = "https://docs.rs/walkdir" |
| [5afe4c8] | 2026-12-08 | Cargo.toml | version = "3.0.0"  #:version | version = "2.5.1"  #:version |
| [a2b43cf] | 2026-12-08 | Cargo.toml | version = "0.2.190" | version = "0.2.182" |
| [bb6dbca] | 2026-12-09 | Cargo.toml | version = "3.1.0"  #:version | version = "3.0.0"  #:version |

### Renames

| Commit | Date | From | To |
|---|---|---|---|
| [011973f] | 2019-05-05 | src/tests.rs | src/tests/old.rs |
| [1c7788f] | 2026-12-08 | src/os/unix/metadata.rs | src/os/unix/metadata/common.rs |
| [1c7788f] | 2026-12-08 | src/os/unix/metadata/linux.rs | src/os/unix/metadata/statx.rs |

### Public API surface

| File | Public definitions at the start | At the end |
|---|---|---|
| src/cursor/dir.rs | 0 | 41 |
| src/walk.rs | 0 | 34 |
| src/metadata.rs | 0 | 29 |
| src/cursor/traversal.rs | 0 | 23 |
| src/tests/util.rs | 0 | 20 |
| src/oldlib.rs | 0 | 16 |
| src/dent.rs | 0 | 9 |
| src/error.rs | 0 | 6 |

### File types

| Extension | Lines changed | First half | Second half |
|---|---|---|---|
| rs | 31382 | 30402 | 980 |
| (none) | 556 | 539 | 17 |
| yml | 504 | 427 | 77 |
| toml | 394 | 273 | 121 |
| md | 348 | 325 | 23 |
| c | 102 | 102 | 0 |
| sh | 74 | 74 | 0 |
| rust | 22 | 22 | 0 |

### Authors

| Author | Commits | First | Last |
|---|---|---|---|
| Andrew Gallant | 137 | 2015-09-17 | 2026-12-09 |
| Michal Budzynski | 5 | 2017-06-14 | 2017-06-27 |
| Jérémie Lawson | 4 | 2017-06-22 | 2017-08-03 |
| opilarium | 4 | 2017-09-22 | 2017-09-24 |
| Igor Gnatenko | 3 | 2017-12-31 | 2019-06-09 |
| Yufeng Wang | 3 | 2017-06-29 | 2017-06-29 |
| Andy Gauge | 2 | 2017-07-03 | 2017-07-03 |
| Ashley | 2 | 2017-07-17 | 2017-07-17 |
| Guillaume Gomez | 2 | 2019-05-01 | 2020-05-07 |
| Thayne McCombs | 2 | 2017-06-25 | 2017-07-31 |

