# Build notes: issue 281 / reject-trailing-fragment-bytes

Line numbers are `origin/main @ e343dac`, the base of `patch.diff`.

## What changed

| Change | Where |
|---|---|
| `decode` returns `TrailingBytes` when the buffer is longer than `checksum_end`, right after the existing "shorter" check. Doc comment updated. | `crates/chunk-format/src/codec.rs:129-131`, doc `:66-70` |
| New unit variant `FragmentError::TrailingBytes`, with `Display` and `variant_name` | `crates/chunk-format/src/error.rs:36-37`, `:74-76`, `:101` |
| New invalid vector `trailing-bytes`: the shared base fragment plus one `0x00` byte | `xtask/src/vectors.rs:190`, `:227-232` |
| Generated `trailing-bytes.fragment` and `.reason.txt` | `docs/design/specs/conformance/invalid/v1/` (new files) |
| One reader rule in *Field rules* | `docs/design/specs/chunk-format/v1.md:119` |
| New test | `crates/chunk-format/tests/trailing_bytes.rs` (new file) |

The vector files came from `xtask gen-vectors`. `git status` after it showed only the two new
files, so the existing vectors are byte-identical.

## Choices

- **Length check before the payload checksum.** The two length checks sit together, and an
  over-long buffer is refused without hashing the payload. A fragment that has extra bytes *and* a
  corrupt payload therefore reports `TrailingBytes`; the brief leaves that combination open. A
  corrupt payload without extra bytes is still `PayloadChecksumMismatch`, and a short buffer is
  still `TruncatedPayload` (existing unit tests, unchanged and passing).
- **Fixed in `decode`, not in the filesystem store.** Every reader goes through `decode`
  (`crates/chunkstore-fs/src/lib.rs:167`, `crates/core/src/read.rs:320` and `:412`,
  `crates/core/src/repair.rs:108` and `:125`), so one check covers them all.
- **Unit variant without a byte count**, like its sibling `TruncatedPayload`. No caller needs the count.

## For sign-off: decisions reserved for the human

1. **The added reader rule** in the normative `chunk-format/v1.md`.
2. **The new vector is added to v1 with no `format_version` bump.** The specs conflict.
   `conformance/v1.md:65` says adding a vector is "part of the strict spec change process (a format
   version bump)", then that vectors are "append-only within a format version".
   `chunk-format/v1.md:163-168` requires new vectors for additions that do *not* raise the version.
   This patch takes the second reading, as the brief directs. Precedent: `6b25a80` (#97) added two
   Reed-Solomon vectors to v1, stating "new vectors only, no format_version bump; the format stays
   v0/unstable". One difference to weigh: #97 added *valid* vectors for a code point already
   specified, and this one adds an *invalid* vector for a rule added in the same change. The
   alternative is to reword `conformance/v1.md:65` in the same PR; this patch does not.
3. **Fragments already stored with extra bytes become unreadable** and there is no recovery tool here.
   No Wyrd writer makes them, but a D server accepted them from any other put client. Repair refuses
   such a fragment as a source (`crates/core/src/repair.rs:124-129`). A Reed-Solomon chunk with at
   least k other intact fragments is rebuilt if a server is free to take the fragment; with fewer it
   is reported as data loss. A single-copy chunk is not rebuilt
   (`crates/custodian/src/reconstruction.rs:995-1004`), and its object can no longer be read.

## Refuting the test

- **(a) Genuine red? Yes.** With the `crates/chunk-format/src` changes reverted and the test kept,
  all 3 tests ran and failed on the assertion (`left: Ok(DecodedFragment { .. })`,
  `right: Err("TrailingBytes")`), not on a compile error. `xtask conformance` also went red: "1 of
  12 vectors failed: invalid vector `trailing-bytes` was accepted but must be rejected". With the
  fix, 3 of 3 pass and conformance reports "5 valid + 7 invalid vectors pass".
- **(b) Production path? Yes.** The test calls the public `wyrd_chunk_format::decode` and `encode`.
  Only the header extension is built by hand, because `encode` cannot write one.
- **(c) Fixture includes the fault? Yes.** Each case (empty payload, non-empty payload, header
  extension) first asserts that the fragment decodes, then appends one byte, four zero bytes, and a
  whole second fragment, and requires `TrailingBytes` each time.

## Checks run

- `typos` over the touched paths and `gitleaks` over the patch: clean.
- `patch.diff` was made with `git diff --binary` and applies to `e343dac` with no whitespace errors.
- `cargo xtask ci` (via `engine/xtask.sh ci`): format, clippy, build, all tests, conformance and DST
  passed. The run itself exited red on two steps, because the builder's sandbox blocked their
  downloads: `render_site.py --check` (mermaid) and the advisory database pin. I re-ran both with
  network access and both pass: the site check ("link audit OK"), and `cargo xtask advisories` plus
  the remaining `cargo deny` checks against the pinned database. There is no single all-green `ci` run
  from this beat; Check's `C4-ci` provides that.
- Unrelated to this patch: against the *latest* advisory database, `RUSTSEC-2026-0592` (`url`, stack
  overflow in `Url::origin()`, fixed in 2.5.9) fails the all-features check on the unpatched base
  too. The database commit pinned by ADR-0049 does not carry it yet, so the gate passes today. It
  will fail when the pin moves, unless `url` is upgraded first.
