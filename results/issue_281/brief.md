# Brief — issue 281 / reject-trailing-fragment-bytes

> The Plan artifact (docs 02 §PLAN). Do reads ONLY this file. Line numbers: `origin/main @ e343dac`.

- **Slug:** reject-trailing-fragment-bytes
- **Track:** alpha
- **Defect:** the v1 fragment decoder accepts a valid fragment with any bytes added after it.
  `decode` (`crates/chunk-format/src/codec.rs:71`) computes where the payload checksum ends and
  rejects only a buffer that is **shorter** (`if checksum_end > buf.len()`, `codec.rs:129`). The
  header checksum covers the header and the payload checksum covers the payload, so nothing covers
  bytes past the end. The filesystem store verifies a fragment by decoding it before it stores or
  returns it (`crates/chunkstore-fs/src/lib.rs:164-172`), so such a fragment is stored and served
  as valid.
- **Success criterion:** `wyrd_chunk_format::decode` rejects an otherwise valid fragment followed by one
  or more extra bytes, with an error whose `variant_name()` is `TrailingBytes`. This holds for an
  empty payload, a non-empty payload, and a fragment with a header extension
  (`header_length > 44`). The same fragments without the extra bytes still decode. RED on
  `origin/main` (`decode` returns `Ok`), GREEN with the fix.
- **Falsifiability:** RED on the plain cargo runner: a pure function over a byte buffer. A second red
  comes from `cargo xtask conformance`, which reports the new invalid vector as accepted when the
  decoder is unfixed. The red was derived from the code at Plan, not run.
- **Invariant to restore:** a fragment is exactly its header, payload and payload checksum. The spec
  says a stored fragment "MUST consist of a header, a payload, and a payload checksum, in that order"
  (`docs/design/specs/chunk-format/v1.md`, *Fragment structure*). AGENTS.md § *Protocol input* says
  malformed input is an error, never silently accepted. Every byte of an accepted fragment is covered
  by a checksum.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** no `Depends on` / `Conflicts with`: no other brief in this batch touches these files.
- **Surfaces:** data
- **Difficulty:** low (one check in one function; every reader goes through `decode`)
- **Scope:** make the v1 decoder accept a fragment only when it ends where its payload checksum ends.
  Included:
  - A new `FragmentError` variant named `TrailingBytes` (`crates/chunk-format/src/error.rs`: enum,
    `Display`, `variant_name`).
  - One new invalid vector, `trailing-bytes`, added to `invalid_vectors()`
    (`xtask/src/vectors.rs:173`) and written by `cargo xtask gen-vectors` into
    `docs/design/specs/conformance/invalid/v1/`. The existing vectors stay byte-identical.
  - One reader rule in `docs/design/specs/chunk-format/v1.md`, *Field rules*: a reader MUST reject a
    fragment that has bytes after its payload checksum. Both specs are `status: draft`, so
    `docs-immutability` allows the edit. `format_version` stays 1: no field changes, and no conforming
    writer ever wrote such bytes.
    **The conflict this meets.** `conformance/v1.md:65` says adding a vector is "part of the strict
    spec change process (a format version bump)", and in the next sentence that vectors are
    "append-only within a format version". `chunk-format/v1.md:163-168` requires new vectors for
    additions that do **not** raise the version. This brief takes the second reading: the vector is
    added to v1 with no bump. Precedent: `6b25a80` (#97) added two Reed-Solomon vectors to v1 the same
    way, stating "new vectors only, no format_version bump; the format stays v0/unstable". The human
    approves this reading at sign-off (below). Do states it, with the precedent, in `build-notes.md`.
  - Order of checks: a buffer that is too short stays `TruncatedPayload`. A corrupt payload
    **without** extra bytes stays `PayloadChecksumMismatch`. A header extension is still skipped, never
    counted as trailing bytes. /
  **out of scope:** the encoder; other decoders; recovering fragments already stored with extra bytes
  (next field); rewording `conformance/v1.md:65`, unless the human asks for it at sign-off.
- **Effect on stored data:** a stored fragment with extra bytes is readable today and reads as damaged
  after the fix. No Wyrd writer makes one, but a D server accepted one from any other client of its
  put RPC. Repair is **not** guaranteed: `intact_shard` refuses it as a source too
  (`crates/core/src/repair.rs:124-129`).
  - Reed-Solomon chunk with at least k other intact fragments: detected and rebuilt, provided a
    server is free to place the rebuilt fragment on.
  - Reed-Solomon chunk with fewer than k intact fragments: reported as data loss and left for a human
    (`crates/custodian/src/reconstruction.rs:1618-1637`).
  - Single-copy chunk (`EcScheme::None`): not rebuilt (`reconstruction.rs:995-1004`), and its object
    can no longer be read.
- **Repro instruction:** on `origin/main`, encode any fragment, push one byte, call `decode`: it
  returns `Ok`. As a test: `cargo test -p wyrd-chunk-format --test trailing_bytes`.
- **External dependencies:** none
- **Test file:** `crates/chunk-format/tests/trailing_bytes.rs` (NEW file, `#![forbid(unsafe_code)]`).
  Compare `err.variant_name()` with the string `"TrailingBytes"`. Do **not** name the new enum variant
  in this file: it does not exist on the base, so C4-verify's red leg would not compile. `encode`
  cannot write an extension, so the extension case builds the header by hand and stamps the header
  checksum. `crc32c` is a normal dependency of the crate, so an integration test can use it.
- **Citations expected:** Do must cite path:line on the target branch for every change. The new
  `.fragment` file is binary (`.gitattributes`), so produce `patch.diff` with `git diff --binary`.
  Without it the patch does not apply at C4.
- **Prior-art check (triage cycles):** searched by path (`crates/chunk-format/**`,
  `docs/design/specs/**`) over merged history and closed PRs. `codec.rs` has had two commits
  (`e051cbf`, `6ec9943`), neither of which looks at trailing bytes. No closed-unmerged PR attempted
  it. No PR is open.
- **Disposition hint:** likely-fix

**For sign-off:** this changes a normative on-disk spec, which INTEGRATION §4 reserves for the human.
Expect a NEEDS-HUMAN item with three decisions:
1. the added reader rule;
2. the new vector in v1 without a version bump, against one reading of `conformance/v1.md:65`. The
   alternative is to have that sentence reworded in the same PR;
3. that fragments already stored with extra bytes may become unreadable, with no recovery tool in this
   fix (see *Effect on stored data*).

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a
draft PR MAY happen during the cycle (useful for CI feedback). The PR MUST NOT be
marked ready before sign-off accepts.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — T4 Contribution — Confirm prior-art coverage for xtask/src/vectors.rs and provide traceable merged/closed-rejected results — the brief attests searches only for chunk-format/spec paths, while this target has one synthetic commit and no remote, so the complete affected-path check cannot be established from the bundle (brief.md:75; xtask/src/vectors.rs:193; reviewer-vectors.log:15).; T5 Judgment — Add an automated generator-to-fixture consistency assertion — conformance reads committed files, so it cannot detect drift in the new generator entry, whose eight changed executable lines are all uncovered by the measured suites (xtask/src/conformance.rs:18; xtask/src/vectors.rs:193; xtask/src/vectors.rs:237; gate-logs/C4-diff-cov.log:458).. Deferred, not addressed here: 7 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage 30.8% — 4 of 13 instrumentable changed lines executed (below the 80% floor); 13 of 22 changed lines were i
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — ERROR cargo test failed in an unmutated tree, so no mutants were tested
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — T4 Contribution — Confirm merged and closed/rejected prior-art coverage for every affected path, especially xtask/src/main.rs and xtask/src/vectors.rs — the brief attests only chunk-format/spec paths, and investigation found one synthetic commit, no remote, and no closed-PR evidence (brief.md:75; reviewer-grounding.log:5; reviewer-grounding.log:20).. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — ERROR cargo test failed in an unmutated tree, so no mutants were tested
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Confirm affected-path merged and closed/rejected prior art, especially `xtask/src/vectors.rs` — the supplied history is one synthetic commit with no remote, and the brief’s search attestation omits xtask; contribution-artifact auditing itself is deferred/N/A until publish (`reviewer-grounding.log:1`; `reviewer-grounding.log:25`; `brief.md:75`; `gate-logs/T4-contribution.log:10`).. Deferred, not addressed here: 7 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — ERROR cargo test failed in an unmutated tree, so no mutants were tested
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — T4 Contribution — Confirm merged and closed/rejected prior-art searches for every affected path, especially `xtask/src/main.rs` and `xtask/src/vectors.rs` — the brief attests only chunk-format/spec searches, and investigation found one synthetic commit with no remote or closed-PR records (`brief.md:75`; `reviewer-grounding.log:4`; `reviewer-grounding.log:9`).. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — T4 Contribution — Confirm merged and closed/rejected prior-art searches for every affected path, especially `xtask/src/main.rs` and `xtask/src/vectors.rs` — the brief attests only chunk-format/spec paths, and investigation found one synthetic commit, no remote, and no supplied closed-PR evidence (`brief.md:75`; `reviewer-grounding.log:11`; `reviewer-grounding.log:16`).. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
