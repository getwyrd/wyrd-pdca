# Adversarial review: issue 281, reject-trailing-fragment-bytes

**Result:** I tried to refute the evidence and the fix, and could not. No `[impl]` findings. Two
points about the spec and stored data need a human. The brief already lists both for sign-off; the
bullets below add what I found when checking its reasoning.

## For the human

- NEEDS-HUMAN [human] — Adding the vector to v1 without a version bump is defensible, but one of the brief's reasons for it does not hold. The brief cites `docs/design/specs/chunk-format/v1.md:165-170`. That passage covers only additions a conforming reader already skips or rejects (header-extension fields, reserved code points). The new rule at `docs/design/specs/chunk-format/v1.md:120` is different: a reader that accepted trailing bytes met the listed rules before and fails them now. The sounder basis is the draft status: `docs/design/adr/0037-proposal-and-spec-process.md:84` lets a draft be edited freely, and `docs/design/specs/chunk-format/v1.md:178` says the layout may change until it is stamped. If you accept on that basis, `docs/design/specs/conformance/v1.md:65` still says adding a vector is "a format version bump", which this patch contradicts. Decide whether to reword that line in this PR. I could not check the `6b25a80` precedent, because the target checkout has a single commit.
- NEEDS-HUMAN [human] — Stored fragments with extra bytes will be reported as lost data even though their payload is intact. I overwrote a stored fragment with the same fragment plus one byte: `get_fragment` now returns an integrity fault (`crates/chunkstore-fs/src/lib.rs:450`). For a single-copy chunk, a queued repair is classed `Unrepairable` (`crates/custodian/src/reconstruction.rs:998`), which calls `emit_data_loss` (`crates/custodian/src/reconstruction.rs:404`), an error that keeps firing while the obligation stays queued. The brief mentions the data-loss report only for Reed-Solomon chunks with fewer than k intact fragments. By the brief's account, only a non-Wyrd client could have stored such a fragment; I found no Wyrd writer that adds bytes. Decide whether that exposure is acceptable without a recovery tool.

## Refutation attempts that failed

- **Red→green proof.** Reproduced in a scratch copy. With only the check at `crates/chunk-format/src/codec.rs:132` removed, all 3 tests in `crates/chunk-format/tests/trailing_bytes.rs` fail; with it, they pass. They call the production `decode`, not a copy.
- **Second red.** Confirmed; the brief had only derived it. With the check removed, `cargo xtask conformance` reports `trailing-bytes` "was accepted but must be rejected". With it, 5 valid and 7 invalid vectors pass.
- **Weak assertions.** Changing `<` at `crates/chunk-format/src/codec.rs:132` to `==`, `>` or `<=` gives 8, 3 and 8 failing tests. These were hand mutations of that one comparison; the `C5-mutants` gate is still pending.
- **Breaking inputs.** For payloads of 0, 1, 4, 44 and 300 bytes, every truncation and every single-bit flip is rejected, and 1 to 199 extra bytes always give `TrailingBytes`. Payload lengths near `u64::MAX` give `TruncatedPayload`, with no overflow or panic.
- **Readers that bypass the check.** None found. The production readers in `crates/core/src/read.rs:292`, `crates/core/src/read.rs:384`, `crates/core/src/repair.rs:108`, `crates/core/src/repair.rs:125` and `crates/chunkstore-fs/src/lib.rs:167` all call `decode`.
- **Store path.** The patch does not test it, so I did, in scratch. `put_fragment` refuses the extended fragment as an integrity fault and stores nothing, and a later valid put replaces a bad stored copy.
- **Committed vector.** Re-running `cargo xtask gen-vectors` leaves the whole conformance directory byte-identical, including the existing vectors.
- **`C4-diff-cov` failure (30.8%).** Not a defect. Eight of the nine missed lines are the vector definition in `xtask/src/vectors.rs`, which `gen-vectors` runs and the patch's tests do not. The ninth is the message text at `crates/chunk-format/src/error.rs:80`.

<!-- pdca:leaf-complete -->
