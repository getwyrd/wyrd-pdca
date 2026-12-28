## Summary
**User impact:** a damaged or badly written piece of stored data, with extra junk on the end, is accepted as good: Wyrd keeps it and hands it back without any warning.

This PR makes Wyrd refuse such a piece. It also writes that rule into the format specification and adds a matching conformance example. Pieces already stored this way will read as damaged afterwards (see below).

## What to look at
The change in behaviour is one extra length check in the fragment decoder. To try it, encode any fragment, add one byte, and decode it: before this PR it succeeds, after it you get a `TrailingBytes` error.

```
cargo test -p wyrd-chunk-format --test trailing_bytes
```

Three things in this PR deserve a deliberate yes or no:

1. **A new reader rule in the on-disk format spec.** A reader must reject a fragment with any bytes after its payload checksum.
2. **A new v1 conformance vector without a format version bump.** The specs disagree here: `conformance/v1.md` ties adding a vector to a version bump, while `chunk-format/v1.md` requires new vectors for additions that do not raise the version. This PR follows the second, as 6b25a80c47a527cc80a07e9aa44fd0dd2a2aae12 did. The conflicting sentence is left as it is.
3. **Effect on data already stored.** No Wyrd writer produces extra bytes, but a D server accepted them from any other client. Such fragments now read as damaged, and there is no recovery tool here:
   - Reed-Solomon with at least k other intact fragments: rebuilt, if a server is free to take the new copy.
   - Reed-Solomon with fewer than k intact: reported as data loss and left for an operator.
   - Single copy: not rebuilt, so the object can no longer be read.
   - A rebalance pass that reads such a fragment stops with an error, as it already does for other unreadable fragments.

## Root cause
`decode` rejected a buffer that ended before the payload checksum, but not one that continued past it. Neither checksum covers those extra bytes, and the filesystem store relies on `decode` to verify a fragment before storing or returning it.

## Fix
- `decode` returns the new `FragmentError::TrailingBytes` when the buffer is longer than the fragment. Short buffers still report `TruncatedPayload`, and a corrupt payload with no extra bytes still reports `PayloadChecksumMismatch`. A header extension is still skipped. A fragment that is both corrupt and too long now reports `TrailingBytes`.
- The spec's *Field rules* gain the reader rule.
- A `trailing-bytes` invalid vector is added; existing vectors are unchanged.
- A new test in `xtask` checks that the committed vector files match their definitions.

## Verification
- **Claim:** a valid fragment followed by extra bytes is rejected, with an empty payload, a non-empty payload, or a header extension.
  - **Checked:** `crates/chunk-format/src/codec.rs:133-136`; `crates/chunk-format/src/error.rs:38-39,79-81,107`.
  - **Test:** `crates/chunk-format/tests/trailing_bytes.rs`. The three rejection tests fail before the fix and pass after it.
- **Claim:** truncated and corrupt fragments keep their previous errors.
  - **Test:** the fourth test in the same file, which passes both before and after.
- **Claim:** the store's check goes through the fixed decoder.
  - **Checked:** `crates/chunkstore-fs/src/lib.rs:164-172`.
- **Claim:** the spec and conformance suite state and enforce the rule.
  - **Checked:** `docs/design/specs/chunk-format/v1.md:120-122`; `xtask/src/vectors.rs:196-197,236-241`. Without the new check, `cargo xtask conformance` fails because the `trailing-bytes` vector is accepted.
- **Claim:** generated vector files cannot silently drift from their definitions.
  - **Test:** `committed_vectors_match_their_definitions` in `xtask/src/vectors.rs:245-289`.
- **Full gate:** `cargo xtask ci` passes.

Fixes #281
