# Adversarial review: issue 281, reject-trailing-fragment-bytes

**Result: attempted to refute the evidence, the fix and the verdict; could not.** No NEEDS-HUMAN
findings. Everything below was run on a scratch copy of `$PDCA_TARGET`, except where a gate log is
named. I did not re-run the full `cargo xtask ci`; for that I read `gate-logs/C4-ci.log`.

## What I tried

- **Evidence, red leg: holds.** I removed only the new check (`crates/chunk-format/src/codec.rs:132`)
  and kept the enum variant and vectors. 4 of the 5 tests in
  `crates/chunk-format/tests/trailing_bytes.rs` failed, because `decode` accepted the buffer.
  `cargo xtask conformance` failed too: "invalid vector `trailing-bytes` was accepted but must be
  rejected". With the check restored, both pass. The tests call the production `decode`. The fifth
  test pins existing behaviour and is meant to be green on both sides.
- **Evidence, header extension: holds.** The hand-built header is not a tautology. `decode` accepts
  it at its exact length, which needs a correct `header_length` and header checksum, before the
  longer buffers are rejected (`crates/chunk-format/tests/trailing_bytes.rs:42`).
- **Fix, breaking input: none found.** For payloads of 0, 1, 7 and 300 zero bytes, I tried every
  single-byte change at every offset, and inserted `0x00`, `0x01` and `0xff` at every position. All
  were rejected. Re-stamped headers with `payload_length` near `u64::MAX` or one too large return
  `TruncatedPayload`, and one too small returns `TrailingBytes`. None panicked or wrapped
  (`crates/chunk-format/src/codec.rs:123-134`).
- **Fix, readers that relied on the old leniency: none found.** The filesystem store, the read path
  and repair all call this `decode`, and the core writer builds fragments with `encode`
  (`crates/core/src/write.rs:148`). The `chunkstore-fs`, `core`, `custodian` and `chunkstore-grpc`
  suites pass with the fix.
- **Vector and generator: hold.** `patch.diff` applies to the base with `--binary` and reproduces the
  target. Running `gen-vectors` leaves the committed vectors byte-identical. The new guard
  (`xtask/src/main.rs:2302`) went red for each drift I introduced: an edited reason file, a missing
  fragment, an extra file, a changed trailing byte in the generator, and a generator that writes
  nothing.

## Notes, no action needed for this fix

- **C5 may error again in the settled round, and that would not be a defect in this patch.** The row
  is only deferred, and round 1 ended in "cargo test failed in an unmutated tree". I got the same
  error locally. `cargo mutants` copies the tree without `.git`, and two existing tests need a git
  checkout (`xtask/tests/advisory_db.rs:39` and `:211`). I have not seen the round 1 log, so the
  shared cause is an inference. Substitute evidence from narrow sweeps:
  - Decoder and error type: 7 mutants, 5 caught, 2 unviable, 0 missed.
  - `run_gen_vectors` and `invalid_vectors`, using only the xtask binary's tests: 3 mutants, all
    unviable because they do not compile. The two generator drifts above, applied by hand, were
    caught.
  - Not run: the one mutant that replaces `main` (`xtask/src/main.rs:117`).
- **One failure message gives advice that cannot work.** The guard says it also catches "a committed
  file no definition produces" (`xtask/src/main.rs:2299`), but its message says to run
  `cargo xtask gen-vectors` (`xtask/src/main.rs:2319`), which never deletes files. With an extra
  `old.fragment` in `invalid/v1`, the test stayed red after following the advice. The assertion also
  prints both file lists, so the cause is visible. Too small to justify a rebuild.
- **The one uncovered changed line is a real gap, but low risk.** Swapping the two directory
  arguments at `xtask/src/main.rs:129` compiles and leaves the new guard green. The order is correct
  today, and I confirmed it by running the command. Only a maintainer runs it by hand.
- **Already routed to the human by the brief, so not raised again:** the new reader rule
  (`docs/design/specs/chunk-format/v1.md:120`), the v1 vector without a version bump
  (`docs/design/specs/conformance/v1.md:65`), and stored fragments that become unreadable.

<!-- pdca:leaf-complete -->
