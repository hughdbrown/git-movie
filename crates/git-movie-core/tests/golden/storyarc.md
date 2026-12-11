---
repo: <repo>
range: {}
first_sha: 2d788003f2109440dc4950dc4464510216e24071
to_sha: 1f8b6370c6a811d2470916a32d228296c5b28d36
bucket: week
exclude: []
redact: false
sampled: false
generated_at: 2024-09-01T00:00:00Z
tool_version: 0.1.0
input_hash: 137e0ac042f93f2d8ab01bdf05e53af592877b3f349603a80a63f6f6a1d0bb5c
model: fake/model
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

wordbook keeps an index of words and serves lookups over HTTP.

### Sources
- evidence: [README.md@42993ba]
- shift: From a library to a server.

## Phases

### P1: The index (2024-01-01 → 2024-04-25)
- theme: Build the index and a CLI.
- modules: src/index, src/cli
- features: Word index
- evidence: [2d78800]

### P2: The server (2024-05-06 → 2024-08-14)
- theme: Serve the index over HTTP.
- modules: src/server
- features: HTTP server
- evidence: [ae7c246]

## Features

### F1: Search
- description: Find a word in the index.
- introduced: 2024-01-01 [2d78800]
- changed: 2024-04-22 [f0fc367] linear search replaced by binary search
- evidence: [2d78800] [f0fc367]

### F2: CLI
- description: Index commands.
- introduced: 2024-01-10 [2d78800]
- removed: 2024-08-12 [42993ba]
- evidence: [42993ba]

## Turning Points

### T1: From library to server (2024-05-06)
- before: A library with a CLI.
- after: (inference) The server appears to become the product.
- kind: inference
- evidence: [ae7c246] [42993ba]

## Bursts and Trends

### B1: Documentation push (2024-07-15)
- why: (inference) Likely preparing the server for users.
- evidence: [ae7c246]

### R1: Server work
- direction: rising
- why: The server takes over the churn.
- evidence: [ae7c246]

## Algorithms

### A1: Binary search over the sorted index
- location: [src/index/search.rs:4-15@1f8b637]
- reason: It is the lookup every query goes through.
- summary: It halves the sorted index until the word is found or the range is empty.
- history: [2d78800] [f0fc367]

## Narrative Arc

### ACT1: A word index
- phases: P1
- summary: A small library takes shape.

### ACT2: A server
- phases: P2
- summary: The project turns into a service.

## Confidence and Caveats

### Facts (from git)
- 65 commits by 4 authors.

### Inferences
- (inference) The CLI was removed because the server replaced it.

### Caveats
- A short history.

## Metrics

### Overview

| Metric | Value |
|---|---|
| Range | 2024-01-01 to 2024-08-14 ([2d78800] to [1f8b637]) |
| Commits | 65 |
| Merge commits (not analysed) | 0 |
| Authors | 4 |
| Lines | +2047 / -62 |
| Binary file changes | 0 |
| Time bucket | week |
| Shallow clone | no |
| Low-information commit messages | 2% |
| Conventional-commit types | build 1, docs 2, feat 59, perf 1, refactor 1 |
| Issue/PR references in messages | 15 |
| Public definitions | 1 at [2d78800] → 2 at the end |

Commits per week, from 2024-01-01: 1 2 2 2 2 2 2 2 2 2 2 2 2 2 2 2 2 0 2 2 2 2 2 2 2 2 2 2 4 2 2 2 2

### Measured phases

| Id | Start | End | Commits | Top modules | Distinctive terms | First | Last |
|---|---|---|---|---|---|---|---|
| P1 | 2024-01-01 | 2024-04-25 | 33 | src/index, src/cli, (root) | index, feat, command, grow, step, store | [2d78800] | [417ee8d] |
| P2 | 2024-05-06 | 2024-06-25 | 16 | src/server | group, feat, server, handle, requests, route | [ae7c246] | [7700f3d] |
| P3 | 2024-07-01 | 2024-07-23 | 10 | docs, src/server | group, server, feat, handle, requests, route | [c366d56] | [2503fcc] |
| P4 | 2024-07-29 | 2024-08-14 | 6 | src/server, src/cli, (root) | server, group, feat, handle, requests, route | [6427a11] | [1f8b637] |

### Change points

A boundary where the mix of modules, the commit rate or the vocabulary of commit messages differs sharply between the periods before and after it. Score is in multiples of a typical boundary.

| Date | Score | Signals | Modules before | Modules after | Commits/bucket before → after |
|---|---|---|---|---|---|
| 2024-04-29 | 20.0 | module mix, vocabulary | src/index, src/cli, (root) | src/server | 2.0 → 1.3 |
| 2024-07-01 | 15.0 | module mix | src/server | docs, src/server | 2.0 → 2.7 |
| 2024-07-29 | 15.5 | module mix, vocabulary | docs, src/server | src/server, src/cli, (root) | 2.7 → 2.0 |

### Bursts

Short periods where one module took far more work than is normal for it (robust z-score ≥ 3.5 and ≥ 15% of all changed lines).

| Module | Start | End | Lines | Peak share | Peak z | Largest commits |
|---|---|---|---|---|---|---|
| docs | 2024-07-15 | 2024-07-21 | 1100 | 96% | 20.0 | [06150c9] [12430ee] |
| src/cli | 2024-08-12 | 2024-08-18 | 55 | 54% | 20.0 | [42993ba] |

### Trends

Modules whose share of all changed lines rises or falls steadily (Mann-Kendall, |Z| ≥ 1.96).

| Module | Direction | Share early → late | Z |
|---|---|---|---|
| src/server | rising | 0% → 85% | 4.33 |
| src/index | fading | 77% → 0% | -4.28 |
| src/cli | fading | 19% → 5% | -3.52 |

### Modules

| Module | Born | First commit | Died | Files alive / seen | Lines changed |
|---|---|---|---|---|---|
| (root) | 2024-01-01 | [2d78800] | - | 2 / 2 | 16 |
| src/index | 2024-01-01 | [2d78800] | - | 2 / 2 | 229 |
| src/cli | 2024-01-10 | [0ccd43a] | 2024-08-12 | 0 / 1 | 110 |
| src/server | 2024-05-06 | [ae7c246] | - | 2 / 2 | 654 |
| docs | 2024-07-18 | [06150c9] | - | 2 / 2 | 1100 |

### Hotspots

| File | Lines changed | Commits | At the end |
|---|---|---|---|
| docs/guide.md | 600 | 1 | present |
| docs/api.md | 500 | 1 | present |
| src/server/routes.rs | 400 | 15 | present |
| src/server/handlers.rs | 254 | 14 | present |
| src/index/store.rs | 200 | 15 | present |
| src/cli/main.rs | 110 | 16 | deleted |
| src/index/search.rs | 29 | 2 | present |
| Cargo.toml | 11 | 2 | present |
| README.md | 5 | 2 | present |

### Large deletions and rewrites

(none)

### Manifest changes

| Commit | Date | Manifest | Added | Removed |
|---|---|---|---|---|
| [2d78800] | 2024-01-01 | Cargo.toml | [package]; name = "wordbook"; version = "0.1.0"; description = "A word index library"; [dependencies] |  |
| [417ee8d] | 2024-04-25 | Cargo.toml | version = "0.2.0"; description = "A word index library and server"; tiny_http = "0.12" | version = "0.1.0"; description = "A word index library" |

### Renames

(none)

### Public API surface

| File | Public definitions at the start | At the end |
|---|---|---|
| src/index/search.rs | 1 | 2 |

### File types

| Extension | Lines changed | First half | Second half |
|---|---|---|---|
| md | 1105 | 3 | 1102 |
| rs | 993 | 266 | 727 |
| toml | 11 | 6 | 5 |

### Authors

| Author | Commits | First | Last |
|---|---|---|---|
| Bob | 31 | 2024-01-10 | 2024-08-12 |
| Ann | 17 | 2024-01-01 | 2024-04-22 |
| Cy | 16 | 2024-05-07 | 2024-08-06 |
| wip | 1 | 2024-08-14 | 2024-08-14 |

