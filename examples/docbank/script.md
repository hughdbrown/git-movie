---
storyboard_hash: 18f410e26c9a0aa4e6b3d028760628247ab9750c6858bc03d5e0d1f177ae7b84
tone: documentary
wpm: 150
generated_at: 2026-12-12T02:50:30Z
tool_version: 0.1.0
model: spark/qwen4:35b-a3b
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
- docbank: docbank
- docbank.ai: docbank point ai

## s01: Docbank: Fourteen Days to a Document System
<!-- voice: narrator | target: 18s | estimate: 21s (52 words) -->
Docbank is a local-first document archive. [[cue: v2]] It stores immutable content, organized by a virtual directory tree, accessible through a command-line interface and an authenticated HTTP API. [[cue: v3]] In fourteen days, two authors built it from scratch — one hundred two commits, nearly eighty-eight thousand lines of code, and six hundred ninety-six public definitions.

## s02: Genesis: From Spec to Software
<!-- voice: narrator | target: 18s | estimate: 22s (56 words) -->
The project began with a written specification. [[cue: v1]] On July sixth, twenty twenty-six, the design spec landed as the very first commit, laying out content-addressed storage, a virtual tree, and an HTTP API for agents. [[cue: v2]] Two days later, the core implementation appeared: a blob store, a virtual tree, and an ingest pipeline, all in a single commit. [e6644d9] [2e1fd6e]

## s03: The Daemon-First Rewrite
<!-- voice: narrator | target: 24s | estimate: 30s (75 words) -->
On July ninth, the project restructured around a single daemon. [[cue: v1]] The old flat command layout was replaced with a typed HTTP client, an API server, and configuration modules. [[cue: v2]] The client shares wire types with the server at compile time, so the contract between them is checked before a single request is sent. [f64cc15] It appears the team wanted one authority for all vault operations, with the command line and external agents both speaking the same protocol. [5046ff7]

## s04: Release Readiness
<!-- voice: narrator | target: 12s | estimate: 12s (30 words) -->
[[cue: v1]] Release automation scripts appeared, handling changelog generation and version tagging. [[cue: v2]] Meanwhile, a packed-storage architecture document laid out the plan for efficient blob storage, setting the stage for what came next. [1588598] [2aa7e5b]

## s05: Turning Point: The 15× Surge
<!-- voice: narrator | target: 30s | estimate: 30s (74 words) -->
On July twelfth, twenty twenty-six, the project hit a turning point. The commit rate jumped fifteen times over, from roughly one per day to more than fifteen. [[cue: v1]] Packed storage was adopted as the foundational storage model, with a new catalog bridging the blob store to a shared physical engine. [[cue: v2]] Backup authority was defined in the same burst, with a dedicated application layer for snapshot creation and verification. [[cue: v3]] The project entered its most intense period.

## s06: Feature Lifeline
<!-- voice: narrator | target: 18s | estimate: 16s (39 words) -->
[[cue: v1]] During expansion, eight features were born and intensified in rapid succession. [[cue: v2]] Meanwhile, the store module's share of all changed lines rose from nine percent to fifty-one, while documentation work fell from half to a tenth. The codebase was concentrating. [642f5a1] [ee5948e] [bf3b7db]

## s07: Turning Point: Audit as Capstone
<!-- voice: narrator | target: 30s | estimate: 38s (95 words) -->
On July sixteenth, a single commit established the canonical encoding for audit records. [[cue: v2]] It froze domain separation, type tags, and field ordering into a binary format that every writer and verifier must agree on byte for byte. [[cue: v3]] The next day, the store module absorbed over twenty-one thousand lines in a single burst, adding audit persistence, initial validation, and mutation replay logic. [[cue: v1]] This appears to be the capstone moment. Audit became the subsystem that tied versioning, backup fidelity, and tamper evidence together, pulling the store module from nine percent to fifty-one percent of all changed lines.

## s08: Algorithm: CopyVerified
<!-- voice: narrator | target: 24s | estimate: 28s (71 words) -->
Every content download passes through a function called CopyVerified. It streams bytes from the daemon while simultaneously hashing them with SHA-256. Then it checks three things. The byte count must match the expected size. The computed hash must match the vault's stored blob hash. And the daemon's terminal digest trailer must match the locally computed value. Any mismatch is an integrity error. This triple check is what makes the archive trustworthy. [bf3b7db]

## s09: Algorithm: ExportMetadata
<!-- voice: narrator | target: 24s | estimate: 22s (56 words) -->
The export function writes a deterministic JSONL description of the vault's full logical state. [aa19d84] It opens a pinned, read-only metadata snapshot, then streams every entity through a single writer — vault headers, blobs, nodes, content versions, tags, and audit records. [30e7fd0] [ee5948e] The same code path serves both backup capture and independent validation, ensuring they exercise identical logic. [52ca067]

## s10: Algorithm: Audit Scope Derivation
<!-- voice: narrator | target: 24s | estimate: 35s (88 words) -->
When a directory is enrolled for audit, docbank must determine exactly which nodes fall under that scope. It starts by replaying the recorded topology to reconstruct the full node graph. The enrollment target must be a live directory. From there, it builds a parent-to-children map, marks the target and all descendants as members, then iteratively adopts trashed nodes whose original parent is already a member. It repeats until no new nodes are adopted, then verifies that root-level enrollment covers every extant node before returning the sorted member list.

## s11: Algorithm: Node-Creation Replay
<!-- voice: narrator | target: 24s | estimate: 30s (75 words) -->
Replaying a node creation demands cross-referencing multiple record types. [[cue: v1]] First, the operation sequence must be a valid positive integer. Then the vault identity and sequence number are confirmed. The creation authority is validated against baseline and topology records. Attached metadata and event records must be consistent. Parent changes and mutation digests are verified. Finally, the scope chain and allocation counters advance. Each step cross-references the others, so no single record can be forged in isolation. [de822b3]

## s12: Identity: A Product Takes Shape
<!-- voice: narrator | target: 18s | estimate: 21s (52 words) -->
Windows support arrived on July thirteenth, with private directory creation using protected access controls. [c7deacf] [[cue: v2]] Two days later, embeddable vaults let Go applications open a vault in-process, no daemon required. [30e7fd0] [[cue: v3]] On July nineteenth, the project adopted the Apache 2.0 license. [a2ccd03] In fourteen days, it became a self-sovereign document system with a public identity. [bf3b7db]

## s13: Where Docbank Stands
<!-- voice: narrator | target: 18s | estimate: 18s (46 words) -->
By July twentieth, the tagline read: Your documents. Your agents. One system. [bf3b7db] Apache two point zero licensed, six-platform artifacts published, documentation at docbank dot ai. [a2ccd03] [[cue: v2]] One hundred two commits. Eighty-seven thousand lines added. Six hundred ninety-six public definitions. [9271d20] A credible alpha-stage product, built in fourteen days.

## s14: Closing
<!-- voice: narrator | target: 12s | estimate: 10s (26 words) -->
[[cue: v1]] In fourteen days, a design spec became a self-sovereign document system. [[cue: v2]] Immutable content, deliberate lifecycle, verified backup, and audited history — all under the user's control. [e6644d9] [bf3b7db]
