---
repo: /Users/hughbrown/workspace/kenn-io/docbank
range: {}
first_sha: e6644d92239b62a3ffe0a977b4b57994a9f32d5b
to_sha: bf3b7dba9f4ff4404d967ab8c9dd721a4e8fc7fa
bucket: day
exclude: []
redact: false
sampled: false
generated_at: 2026-12-12T02:50:30Z
tool_version: 0.1.0
input_hash: 34b14320e974643ce80d80bc91f15ae836dfcd54758cba65076508f683a30ee0
model: spark/qwen4:35b-a3b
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

Docbank is a local-first document archive for PDFs, scans, notes, spreadsheets, images, and other files. It stores immutable, deduplicated bytes by SHA-256 and provides a virtual directory tree that can be reorganized without moving content. It is designed for humans via CLI and for agents/external applications via an authenticated HTTP API. The daemon is the sole process that opens the vault, providing one authority for metadata, content, and maintenance. By the end of the period, it also offered an embeddable Go module for in-process vaults without a daemon.

### Sources
- evidence: [README.md@9271d20] [README.md@bf3b7db]
- shift: The stated purpose broadened from a local-first document archive with a CLI and HTTP API into a self-sovereign document system for both humans and agents, adding an embedded Go module path, audited history, content versioning, and cross-platform support. The tagline changed from 'Keep the documents. Change the filing system.' to 'Your documents. Your agents. One system.'

## Phases

### P1: Genesis (2026-07-06 → 2026-07-10)
- theme: From design specification through core implementation to daemon-first architecture and v0.1.0 release preparation.
- modules: docs, internal/store, cmd/docbank, internal/api, internal/client, internal/blob, internal/ingest, internal/config, internal/update, scripts
- features: F1, F2, F3, F4, F5
- evidence: [e6644d9] [2e1fd6e] [f64cc15] [5046ff7] [1588598] [2aa7e5b]

### P2: Expansion (2026-07-12 → 2026-07-20)
- theme: Packed storage, content versioning, audited history, backup lifecycle, embeddable vaults, tags, cross-platform support, and public identity.
- modules: internal/store, internal/api, internal/audit, internal/client, cmd/docbank, docs, internal/backupapp, internal/winsecurity, internal/daemonauth, internal/daemonlife, internal/jobs, internal/jsontext, pkg, pkg/sqlite, internal/extract
- features: F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12
- evidence: [642f5a1] [473fbeb] [8eabd4f] [ce7cde9] [ee5948e] [636eb9c] [30e7fd0] [cc52d0b] [c97799b] [92d324d] [a2ccd03] [bf3b7db]

## Features

### F1: Blob store and content-addressed storage
- description: Content-addressed blob storage with SHA-256 identity, deduplication, and mixed loose/packed storage.
- introduced: 2026-07-08
- intensified: 2026-07-12: Adopted Kit mixed packed storage as the foundational storage model [642f5a1]
- intensified: 2026-07-17: Audit persistence and content-version recording drove the largest store burst [ee5948e]
- changed: 2026-07-09: Restructured around daemon-first architecture with API, client, config, and update modules [f64cc15]
- evidence: [2e1fd6e] [642f5a1]

### F2: CLI (docbank command)
- description: Command-line interface for all vault operations, evolving from basic commands to a full lifecycle tool.
- introduced: 2026-07-08
- intensified: 2026-07-13: Added Windows lifecycle support [c7deacf]
- intensified: 2026-07-16: Added audit enrollment commands [fa95a4f]
- intensified: 2026-07-17: Added version listing, tag management, and content editing commands [8eabd4f]
- changed: 2026-07-09: Flattened cmd/docbank/cmd/ into cmd/docbank/ [f64cc15]
- evidence: [2e1fd6e] [f64cc15]

### F3: Virtual tree
- description: Virtual directory tree stored in SQLite, allowing reorganization without moving content.
- introduced: 2026-07-08
- intensified: 2026-07-17: Audit topology tracking added parent-child membership derivation [ee5948e]
- changed: 2026-07-12: Integrated with Kit packed storage for inventory and maintenance [642f5a1]
- evidence: [2e1fd6e]

### F4: Document ingestion
- description: Pipeline for bringing documents into the vault with deduplication and provenance recording.
- introduced: 2026-07-08
- intensified: 2026-07-14: Preflight and streaming progress [9b43ac7, 1d62433]
- intensified: 2026-07-19: Watched inbox ingestion [92d324d]
- changed: 2026-07-14: Added preflight checks and streaming progress reporting [9b43ac7]
- changed: 2026-07-19: Added stable file ingestion from watched inboxes [92d324d]
- evidence: [2e1fd6e]

### F5: Daemon-first HTTP API
- description: Authenticated loopback HTTP API with OpenAPI output, shared by CLI and external agents.
- introduced: 2026-07-09
- intensified: 2026-07-12: Content identity verification [fcc936d]
- intensified: 2026-07-16: Audit enrollment endpoints [fa95a4f]
- changed: 2026-07-12: Exposed verifiable HTTP content identity and digest-checked uploads [fcc936d, 915dd20]
- changed: 2026-07-17: Added audit enrollment and mutation recording endpoints [fa95a4f]
- evidence: [f64cc15]

### F6: Backup and restore
- description: Incremental snapshot repositories with create, list, verify, and confined restore into a separate vault.
- introduced: 2026-07-12
- intensified: 2026-07-13: Confined packed backup restore [4b6a165]
- changed: 2026-07-12: Exposed daemon-owned snapshot creation and repository verification [473fbeb]
- changed: 2026-07-13: Added confined packed backup restore [4b6a165]
- evidence: [473fbeb]

### F7: Content versioning
- description: Stable content-version UUIDs, verified replacement, reversion, bounded history listing, and hash lookup.
- introduced: 2026-07-15
- intensified: 2026-07-15: Metadata v1 [8eabd4f]
- intensified: 2026-07-17: Replacement and reversion [636eb9c]
- intensified: 2026-07-18: Version pruning [d876f84]
- changed: 2026-07-15: Established metadata v1 through stable content versions [8eabd4f]
- changed: 2026-07-17: Added verified versioned content replacement and immutable reversion [636eb9c]
- changed: 2026-07-18: Added explicit version pruning [d876f84]
- evidence: [8eabd4f]

### F8: Audited history
- description: Opt-in permanent, tamper-evident history for a directory scope with recorded mutations and independent verification.
- introduced: 2026-07-16
- intensified: 2026-07-16: Canonical encoding and enrollment [ce7cde9]
- intensified: 2026-07-17: Per-operation recording [0fe176d, 1b1f896]
- intensified: 2026-07-18: Chain verification and backup fidelity [de822b3]
- changed: 2026-07-16: Added canonical encoding and enrollment authority [ce7cde9, ee5948e]
- changed: 2026-07-17: Added per-operation recording for ingest, revert, move, trash, restore, and tag [636eb9c, 0fe176d]
- changed: 2026-07-18: Added independent chain/protected-byte verification and backup fidelity [de822b3]
- evidence: [ce7cde9]

### F9: Embeddable vaults
- description: Independently rooted vaults in-process with no daemon, selectable CGO or pure-Go SQLite.
- introduced: 2026-07-15
- intensified: 2026-07-15: Selectable SQLite and vault identity [30e7fd0]
- intensified: 2026-07-17: Verified embedded content history [319f89d]
- intensified: 2026-07-19: Renamed to vault API [92d324d]
- changed: 2026-07-15: Added stable vault identity, packing, and bounded children [30e7fd0]
- changed: 2026-07-17: Added verified embedded content history [319f89d]
- changed: 2026-07-19: Renamed public API from docbank to vault [92d324d]
- evidence: [30e7fd0]

### F10: Stable tags
- description: Stable user-facing tags with define, rename, assign, unassign, delete, and bounded listings.
- introduced: 2026-07-17
- intensified: 2026-07-17: Audited tag assignments and full tag lifecycle [cc52d0b, 641f8fa]
- changed: 2026-07-17: Added audited tag assignments [cc52d0b]
- changed: 2026-07-17: Added tag creation, definition renames, and deletion [641f8fa, ec636b9, c3378e8]
- evidence: [cc52d0b]

### F11: Cross-platform release
- description: Release pipeline for Linux, macOS, and Windows on amd64 and arm64 with SHA-256 checksums and checksum-enforcing installers.
- introduced: 2026-07-13
- intensified: 2026-07-13: Windows support and six-platform artifacts [c7deacf, 1d9ffa3]
- changed: 2026-07-13: Added Windows lifecycle support [c7deacf]
- changed: 2026-07-13: Published six-platform release artifacts [1d9ffa3, 09a5e03]
- evidence: [c7deacf]

### F12: Verified interactive editing
- description: Verified interactive editing of documents through the daemon.
- introduced: 2026-07-16
- intensified: 2026-07-16: Windows security integration [c97799b]
- changed: 2026-07-16: Added verified interactive editing with Windows security integration [c97799b]
- evidence: [c97799b]

## Turning Points

### T1: From foundation to feature expansion (2026-07-12)
- before: The project was in a low-velocity planning and foundational phase, establishing the core architecture and preparing for v0.1.0.
- after: The project entered a high-velocity implementation phase, adding packed storage, backup/restore, content versioning, audit, tags, embeddable vaults, and cross-platform support at 15× the previous commit rate.
- kind: inference
- evidence: [642f5a1] [473fbeb] [8eabd4f]

### T2: Audit becomes the capstone feature (2026-07-16)
- before: Work was distributed across backup, versioning, embeddable vaults, and tags, with no single subsystem dominating.
- after: The project's center of gravity shifted to the audit subsystem, with the store module absorbing audit persistence, mutation recording, and chain verification as the dominant work area.
- kind: inference
- evidence: [ce7cde9] [ee5948e] [0fe176d] [636eb9c]

## Bursts and Trends

### B1: A massive documentation burst on 2026-07-09 added 6,409 lines (51% of that day's changes), primarily the Phase 2 design spec and architecture documentation. (2026-07-09)
- why: (inference) The team appears to have front-loaded documentation before the Phase 2 implementation rewrite, using the docs as a specification to drive the daemon-first restructuring.
- evidence: [f64cc15] [5046ff7]

### B2: The audit module burst on 2026-07-17 added 2,125 lines with a z-score of 20.0, the highest concentration of any module in the project. (2026-07-17)
- why: (inference) This likely reflects a focused implementation sprint on the audit subsystem, building on the conceptual groundwork laid by the audited-history architecture document the day before.
- evidence: [0fe176d] [1b1f896] [d9ad128]

### B3: The store module burst on 2026-07-17–18 added 21,243 lines (80% of those days' changes), the single largest concentration of work in the project. (2026-07-17)
- why: (inference) The store absorbed the bulk of audit persistence, content-version recording, and audited mutation replay logic—likely because the audit feature required deep integration with the metadata layer rather than a thin adapter.
- evidence: [ee5948e] [636eb9c] [de822b3]

### R1: The store module's share of all changed lines rose steadily from 9% to 51% (Mann-Kendall Z=2.09), reflecting the deepening of persistence logic for audit, versioning, and content identity.
- direction: rising
- why: (inference) The store absorbed increasing complexity as audit enrollment, content-version recording, and mutation replay all required tight integration with the metadata layer rather than thin adapters.
- evidence: [642f5a1] [ee5948e] [636eb9c] [de822b3]

### R2: The docs module's share of all changed lines fell from 50% to 9% (Mann-Kendall Z=-2.62), as the project shifted from specification-heavy planning to implementation.
- direction: fading
- why: (inference) Early documentation was front-loaded to drive the architecture; once the design was settled, documentation work became maintenance rather than generation.
- evidence: [f64cc15] [d2b0c23] [bf3b7db]

### R3: The audit subsystem emerged as the dominant new work area in the final days, with the store and audit modules together consuming the majority of late-period changes.
- direction: rising
- why: (inference) Audited history appears to have been the capstone feature that tied together content versioning, backup fidelity, and tamper-evidence—each requiring store-level persistence and verification logic.
- evidence: [ce7cde9] [ee5948e] [0fe176d] [636eb9c] [de822b3]

### R4: Go code dominated the second half of the period (56,564 lines vs 15,662 in the first half), while Markdown work concentrated in the first half (16,176 vs 9,327).
- direction: steady
- why: (inference) The project followed a natural arc from design-heavy to implementation-heavy, with the code-to-docs ratio inverting as the product took shape.
- evidence: [2e1fd6e] [f64cc15] [c7deacf] [30e7fd0]

## Algorithms

### A1: CopyVerified: triple integrity check on content download
- location: [internal/client/client.go:116-144@bf3b7db]
- reason: This is the core integrity verification logic that gives docbank its 'integrity you can check' guarantee. It performs a triple-check (size, SHA-256, RFC 9530 digest trailer) on every content download, which is the mechanism that makes the archive trustworthy.
- summary: Streams content from the daemon while simultaneously hashing it with SHA-256, then verifies three things: the byte count matches the catalog's expected size, the computed hash matches the vault's stored blob hash, and the daemon's terminal Content-Digest trailer matches the locally computed digest. Any mismatch returns an integrity error, ensuring downloaded content is provably identical to what the vault holds.
- history: [f64cc15] [fcc936d] [4b6a165] [608d9d8] [02495aa] [bf3b7db]

### A2: deriveInitialAuditMembersFromRecords: audit scope membership derivation
- location: [internal/store/audit_history_validate.go:20-61@bf3b7db]
- reason: This is the algorithm that determines which nodes belong to an audit scope by replaying the recorded topology history. It's the core of docbank's tamper-evident audit system — figuring out which nodes were covered at enrollment and how the scope grew over time.
- summary: Starting from the audit enrollment target directory, it builds a parent-child map from the recorded topology, marks the target and its descendants as members, then iteratively adopts trashed nodes whose original parent is already a member. It repeats until no new nodes are adopted, then checks that root-level enrollment covers all extant nodes.
- history: [636eb9c] [0c421a5] [07d107f] [e181b34] [641f8fa] [02495aa]

### A3: ExportMetadata: deterministic JSONL vault state export
- location: [internal/store/metadata.go:209-224@bf3b7db]
- reason: This is the deterministic metadata export that underpins both backup and validation. It shows the full set of logical entities docbank tracks and how they're serialized into a canonical JSONL stream — the foundation for incremental backup and independent verification.
- summary: Opens a pinned read-only SQLite transaction, validates the metadata state, then writes a deterministic JSONL stream covering the vault header, blobs, nodes, ingests, content versions, provenance, watch sources, tags, node-tag assignments, extracted text, and audit records. The same export path is used for backup capture and for validation (writing to io.Discard), ensuring both exercise identical logic.
- history: [aa19d84] [30e7fd0] [cc52d0b] [ee5948e] [07d107f] [52ca067]

### A4: applyNodeCreation: replaying a node-creation audit mutation
- location: [internal/store/audit_node_create_validate.go:27-80@bf3b7db]
- reason: This is the replay logic for one of the most common audit operations — creating a new node. It shows how docbank independently verifies that a recorded mutation is consistent with the existing audit state, which is central to the tamper-evident history guarantee.
- summary: Replays a node-creation audit record by validating the operation sequence, checking that the mutation binds exactly one inherited enrollment baseline, verifying the topology delta contains the expected parent and child changes, confirming the parent's pre-state matches the replayed topology, and advancing both the scope chain and allocation counters. Each step cross-references multiple record types to ensure no single record can be forged in isolation.
- history: [de822b3] [0c421a5] [07d107f] [afe5776] [e181b34] [0827cef]

## Narrative Arc

### ACT1: Genesis: From Spec to Software in Five Days
- phases: P1
- summary: In under five days, docbank went from a design specification to a working daemon-first document archive with CLI, API, and content-addressed storage. The team front-loaded documentation and planning, then executed two major implementation phases—core storage and daemon infrastructure—culminating in a v0.1.0 release. The speed suggests a well-prepared developer with a clear architectural vision.

### ACT2: Expansion: Building the Auditable Document System
- phases: P2
- summary: The project's most intense period transformed docbank from a document store into a self-sovereign, auditable document system. Packed storage, content versioning, backup/restore, Windows support, embeddable vaults, tags, and an indelible audit trail were introduced and wired through every layer. The commit rate jumped 15×, and the store module absorbed the majority of work as audit persistence required deep integration with the metadata layer.

### ACT3: Identity: A Product Takes Shape
- phases: P2
- summary: By 2026-07-20, docbank had a public identity: Apache 2.0 license, six-platform release artifacts, a documentation site at docbank.ai, and a launch narrative centered on agent-readiness and self-sovereignty. The project emerged from its birth sprint as a credible alpha-stage product with a clear value proposition—immutable content, deliberate lifecycle, verified backup, and audited history—all under the user's control.

## Confidence and Caveats

### Facts (from git)
- The project went from zero to 696 public definitions in 14 days.
- 102 commits across 2 authors, with one author responsible for 101.
- The project added 87,928 lines and removed 13,780 lines.
- A single change point on 2026-07-12 marks a 15× increase in commit rate (1.0 → 15.5 commits/day).
- The store module's share of changed lines rose from 9% to 51% (Mann-Kendall Z=2.09); docs fell from 50% to 9% (Z=-2.62).
- The project was licensed Apache 2.0 on 2026-07-19 [a2ccd03].
- The go.mod dependency on go.kenn.io/kit was updated 8 times in 14 days, from v0.2.1 to v0.10.0.
- The pkg module was created on 2026-07-15 and its files were renamed out of it by 2026-07-19, ending with 0 files alive.
- Windows support was added on 2026-07-13 [c7deacf].
- The audit subsystem was born on 2026-07-16 [ce7cde9] and consumed the most sustained effort in the final days.

### Inferences
- (inference) The project appears to follow a spec-first development methodology, with design documents landing before or alongside implementation.
- (inference) The 2026-07-12 change point likely reflects the transition from foundational architecture to feature implementation, once the storage model was settled.
- (inference) The audit subsystem's concentration of effort in the final days suggests it was the capstone feature, built on top of the versioning and content-identity infrastructure.
- (inference) The rapid kit dependency updates (8 versions in 14 days) likely indicate an active shared-library development cycle where docbank and kit evolved in tandem.
- (inference) The pkg module's brief life (created 2026-07-15, emptied by 2026-07-19) appears to reflect an experimental public API surface that was reorganized into a different structure.
- (inference) The project's positioning as 'self-sovereign' and 'agent-ready' in the final README suggests the team intended to differentiate from cloud-dependent document tools.

### Caveats
- The project is only 14 days old; the history captures a birth sprint, not a mature evolution.
- One author (Wes McKinney) produced 101 of 102 commits, so the project reflects a single developer's pace and decisions.
- No conventional-commit types were used, so commit messages must be read as free-form prose rather than structured metadata.
- The shallow clone is not shallow, but the 14-day window means there is no pre-history context for design decisions made before 2026-07-06.
- Phase summaries were generated from commits, not from external project management, so intent is inferred from code and messages alone.

## Metrics

### Overview

| Metric | Value |
|---|---|
| Range | 2026-07-06 to 2026-07-20 ([e6644d9] to [bf3b7db]) |
| Commits | 102 |
| Merge commits (not analysed) | 0 |
| Authors | 2 |
| Lines | +87928 / -13780 |
| Binary file changes | 0 |
| Time bucket | day |
| Shallow clone | no |
| Low-information commit messages | 0% |
| Conventional-commit types | none |
| Issue/PR references in messages | 119 |
| Public definitions | 0 at [e6644d9] → 696 at the end |

Commits per day, from 2026-07-06: 5 0 1 2 2 0 20 11 5 9 5 11 12 14 5

### Measured phases

| Id | Start | End | Commits | Top modules | Distinctive terms | First | Last |
|---|---|---|---|---|---|---|---|
| P1 | 2026-07-06 | 2026-07-10 | 10 | docs, internal/store, cmd/docbank | phase, extraction, add, core, plan, spec | [e6644d9] | [2aa7e5b] |
| P2 | 2026-07-12 | 2026-07-20 | 92 | internal/store, docs, internal/api | expose, audited, record, audit, content, docbank | [642f5a1] | [bf3b7db] |

### Change points

A boundary where the mix of modules, the commit rate or the vocabulary of commit messages differs sharply between the periods before and after it. Score is in multiples of a typical boundary.

| Date | Score | Signals | Modules before | Modules after | Commits/bucket before → after |
|---|---|---|---|---|---|
| 2026-07-12 | 5.4 | commit rate | (other), docs, (root) | docs, internal/api, internal/store | 1.0 → 15.5 |

### Bursts

Short periods where one module took far more work than is normal for it (robust z-score ≥ 3.5 and ≥ 15% of all changed lines).

| Module | Start | End | Lines | Peak share | Peak z | Largest commits |
|---|---|---|---|---|---|---|
| docs | 2026-07-09 | 2026-07-09 | 6409 | 51% | 3.8 | [f64cc15] [5046ff7] |
| internal/audit | 2026-07-17 | 2026-07-17 | 2125 | 17% | 20.0 | [0fe176d] [1b1f896] [d9ad128] |
| internal/store | 2026-07-17 | 2026-07-18 | 21243 | 80% | 8.8 | [ee5948e] [636eb9c] [de822b3] |

### Trends

Modules whose share of all changed lines rises or falls steadily (Mann-Kendall, |Z| ≥ 1.96).

| Module | Direction | Share early → late | Z |
|---|---|---|---|
| internal/store | rising | 9% → 51% | 2.09 |
| docs | fading | 50% → 9% | -2.62 |

### Modules

| Module | Born | First commit | Died | Files alive / seen | Lines changed |
|---|---|---|---|---|---|
| (root) | 2026-07-06 | [212b689] | - | 15 / 20 | 1546 |
| docs | 2026-07-06 | [e6644d9] | - | 44 / 47 | 26190 |
| .github | 2026-07-08 | [2e1fd6e] | - | 2 / 2 | 573 |
| cmd/docbank | 2026-07-08 | [2e1fd6e] | - | 51 / 65 | 9361 |
| internal/blob | 2026-07-08 | [2e1fd6e] | - | 7 / 9 | 2032 |
| internal/home | 2026-07-08 | [2e1fd6e] | - | 14 / 15 | 1854 |
| internal/ingest | 2026-07-08 | [2e1fd6e] | - | 14 / 14 | 3434 |
| internal/store | 2026-07-08 | [2e1fd6e] | - | 80 / 80 | 32442 |
| internal/api | 2026-07-09 | [f64cc15] | - | 46 / 49 | 10090 |
| internal/client | 2026-07-09 | [f64cc15] | - | 9 / 10 | 5153 |
| internal/config | 2026-07-09 | [f64cc15] | - | 7 / 7 | 556 |
| internal/update | 2026-07-09 | [f64cc15] | - | 2 / 2 | 487 |
| internal/version | 2026-07-09 | [f64cc15] | - | 1 / 1 | 9 |
| scripts | 2026-07-10 | [1588598] | - | 5 / 5 | 797 |
| internal/backupapp | 2026-07-12 | [473fbeb] | - | 7 / 7 | 1937 |
| internal/winsecurity | 2026-07-13 | [c7deacf] | - | 2 / 2 | 365 |
| internal/daemonauth | 2026-07-14 | [af06476] | - | 2 / 2 | 55 |
| internal/daemonlife | 2026-07-14 | [af06476] | - | 2 / 2 | 26 |
| internal/jobs | 2026-07-14 | [af06476] | - | 2 / 2 | 298 |
| internal/jsontext | 2026-07-15 | [8eabd4f] | - | 2 / 2 | 186 |
| pkg | 2026-07-15 | [30e7fd0] | 2026-07-17 | 0 / 4 | 1096 |
| pkg/sqlite | 2026-07-15 | [30e7fd0] | - | 3 / 3 | 222 |
| internal/audit | 2026-07-16 | [ce7cde9] | - | 9 / 9 | 2674 |
| internal/extract | 2026-07-20 | [52ca067] | - | 2 / 2 | 325 |

### Hotspots

| File | Lines changed | Commits | At the end |
|---|---|---|---|
| docs/superpowers/plans/2026-07-06-phase1-core.md | 8914 | 3 | deleted |
| internal/client/client.go | 2611 | 28 | present |
| docs/architecture/audited-history.md | 2065 | 10 | present |
| internal/store/metadata.go | 2059 | 17 | present |
| internal/store/audit_history_validate.go | 1717 | 12 | present |
| internal/store/metadata_test.go | 1321 | 11 | present |
| docs/superpowers/plans/2026-07-06-backup-engine-extraction.md | 1174 | 2 | deleted |
| cmd/docbank/cli_test.go | 1139 | 27 | present |
| docs/cli-reference.md | 1123 | 39 | present |
| internal/store/audit_metadata_test.go | 1105 | 7 | present |
| internal/client/client_test.go | 1082 | 22 | present |
| internal/store/audit_initial_validate.go | 1078 | 6 | present |

### Large deletions and rewrites

| Commit | Date | Lines | Largest file | Subject |
|---|---|---|---|---|
| [f64cc15] | 2026-07-09 | +5628 / -6275 | docs/superpowers/plans/2026-07-06-phase1-core.md | Phase 2: daemon-first infrastructure (#3) |
| [c7deacf] | 2026-07-13 | +1358 / -471 | internal/winsecurity/security_windows.go | Support the full Docbank lifecycle on Windows (#34) |
| [8eabd4f] | 2026-07-15 | +2861 / -776 | internal/store/metadata.go | Establish metadata v1 through stable content versions (#45) |
| [d2b0c23] | 2026-07-15 | +140 / -362 | docs/architecture/http-api.md | Keep documentation capability-focused (#48) |
| [636eb9c] | 2026-07-17 | +2073 / -497 | internal/store/audit_history_validate.go | Record audited content replacements (#68) |

### Manifest changes

| Commit | Date | Manifest | Added | Removed |
|---|---|---|---|---|
| [2e1fd6e] | 2026-07-08 | docs/pyproject.toml | [project]; name = "docbank-docs"; version = "0.0.0"; requires-python = ">=3.12"; dependencies = [; "zensical==0.0.45", |  |
| [2e1fd6e] | 2026-07-08 | go.mod | module go.kenn.io/docbank; go 1.26.3; require (; github.com/mattn/go-sqlite3 v1.14.47; github.com/spf13/cobra v1.10.2; github.com/spf13/pflag v1.0.9 |  |
| [f64cc15] | 2026-07-09 | go.mod | github.com/BurntSushi/toml v1.6.0; github.com/danielgtaylor/huma/v2 v2.38.0; github.com/gofrs/flock v0.13.0; github.com/shirou/gopsutil/v4 v4.26.6; github.com/spf13/pflag v1.0.10; github.com/ebitengine/purego v0.10.0 // indirect | github.com/spf13/pflag v1.0.9 |
| [5046ff7] | 2026-07-09 | go.mod | go.kenn.io/kit v0.4.0 | go.kenn.io/kit v0.2.1-0.20260706195413-f3868640bde7 |
| [642f5a1] | 2026-07-12 | go.mod | go.kenn.io/kit v0.7.0 | go.kenn.io/kit v0.4.0 |
| [9f6fa36] | 2026-07-12 | go.mod | go.kenn.io/kit v0.7.2-0.20260712185051-733514989978 | go.kenn.io/kit v0.7.0 |
| [7d112a5] | 2026-07-12 | go.mod | go.kenn.io/kit v0.8.0 | go.kenn.io/kit v0.7.2-0.20260712185051-733514989978 |
| [5aac033] | 2026-07-13 | go.mod | go.kenn.io/kit v0.9.0 | go.kenn.io/kit v0.8.0 |
| [21db813] | 2026-07-13 | go.mod | golang.org/x/term v0.44.0 | golang.org/x/term v0.44.0 // indirect |
| [4b6a165] | 2026-07-13 | go.mod | go.kenn.io/kit v0.9.2; github.com/gofrs/flock v0.13.0 // indirect | github.com/gofrs/flock v0.13.0; go.kenn.io/kit v0.9.0 |
| [c7deacf] | 2026-07-13 | go.mod | golang.org/x/sys v0.46.0 | golang.org/x/sys v0.46.0 // indirect |
| [30e7fd0] | 2026-07-15 | go.mod | go.kenn.io/kit v0.9.4-0.20260715135513-a4bc3c2dc835; modernc.org/sqlite v1.53.0; github.com/dustin/go-humanize v1.0.1 // indirect; github.com/google/uuid v1.6.0 // indirect; github.com/mattn/go-isatty v0.0.21 // indirect; github.com/ncruces/go-strftime v1.0.0 // indirect | go.kenn.io/kit v0.9.2 |
| [04522cc] | 2026-07-15 | go.mod | go.kenn.io/kit v0.10.0 | go.kenn.io/kit v0.9.4-0.20260715135513-a4bc3c2dc835 |
| [c97799b] | 2026-07-16 | go.mod | github.com/google/shlex v0.0.0-20191202100458-e7afc7fbc510 |  |

### Renames

| Commit | Date | From | To |
|---|---|---|---|
| [f64cc15] | 2026-07-09 | cmd/docbank/cmd/add.go | cmd/docbank/add.go |
| [f64cc15] | 2026-07-09 | cmd/docbank/cmd/cat.go | cmd/docbank/cat.go |
| [f64cc15] | 2026-07-09 | cmd/docbank/cmd/cli_test.go | cmd/docbank/cli_test.go |
| [f64cc15] | 2026-07-09 | cmd/docbank/cmd/ls.go | cmd/docbank/ls.go |
| [f64cc15] | 2026-07-09 | cmd/docbank/cmd/mv.go | cmd/docbank/mv.go |
| [f64cc15] | 2026-07-09 | cmd/docbank/cmd/restore.go | cmd/docbank/restore.go |
| [f64cc15] | 2026-07-09 | cmd/docbank/cmd/rm.go | cmd/docbank/rm.go |
| [f64cc15] | 2026-07-09 | cmd/docbank/cmd/root.go | cmd/docbank/root.go |
| [f64cc15] | 2026-07-09 | cmd/docbank/cmd/search.go | cmd/docbank/search.go |
| [f64cc15] | 2026-07-09 | cmd/docbank/cmd/trash.go | cmd/docbank/trash.go |
| [f64cc15] | 2026-07-09 | cmd/docbank/cmd/tree.go | cmd/docbank/tree.go |
| [c7deacf] | 2026-07-13 | internal/api/routes_backup_lock_unix_test.go | internal/api/routes_backup_lock_test.go |
| [310828f] | 2026-07-17 | pkg/docbank.go | docbank.go |
| [310828f] | 2026-07-17 | pkg/docbank_cgo_test.go | docbank_cgo_test.go |
| [310828f] | 2026-07-17 | pkg/docbank_test.go | docbank_test.go |
| [310828f] | 2026-07-17 | pkg/types.go | types.go |
| [92d324d] | 2026-07-19 | docbank.go | vault.go |
| [92d324d] | 2026-07-19 | content_unavailable_test.go | vault_external_test.go |
| [92d324d] | 2026-07-19 | docbank_test.go | vault_test.go |

### Public API surface

| File | Public definitions at the start | At the end |
|---|---|---|
| cmd/docbank/cli_test.go | 0 | 37 |
| internal/store/metadata_test.go | 0 | 29 |
| internal/client/client_test.go | 0 | 27 |
| internal/ingest/ingest_test.go | 0 | 21 |
| internal/api/routes_ops_test.go | 0 | 15 |
| internal/audit/encoding.go | 0 | 14 |
| internal/blob/blob_test.go | 0 | 14 |
| internal/store/audit_metadata_test.go | 0 | 14 |

### File types

| Extension | Lines changed | First half | Second half |
|---|---|---|---|
| go | 72226 | 15662 | 56564 |
| md | 25503 | 16176 | 9327 |
| sql | 836 | 133 | 703 |
| yml | 785 | 428 | 357 |
| sh | 607 | 431 | 176 |
| py | 401 | 240 | 161 |
| toml | 371 | 242 | 129 |
| (none) | 312 | 83 | 229 |

### Authors

| Author | Commits | First | Last |
|---|---|---|---|
| Wes McKinney | 101 | 2026-07-06 | 2026-07-20 |
| Matthew Jacobs | 1 | 2026-07-16 | 2026-07-16 |

