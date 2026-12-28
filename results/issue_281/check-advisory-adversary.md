# Adversarial review: issue 281, reject-trailing-fragment-bytes

**Result: could not refute the fix.** No implementation defect found. One effect on stored data
is missing from the brief and belongs in sign-off decision 3.

## For the human

- NEEDS-HUMAN [human] — The brief's *Effect on stored data* list leaves out draining a server.
  Decision 3 should be made knowing about it. Rebalance reads the source with a bare `?`
  (`crates/custodian/src/rebalance.rs:639`), and so does its caller's loop
  (`crates/custodian/src/rebalance.rs:222`). A stored fragment with extra bytes now makes
  `FsChunkStore::get_fragment` return `IntegrityFault` (`crates/chunkstore-fs/src/lib.rs:450`), and
  that error ends the whole pass. Evacuations planned after that fragment are not attempted.
  - **Failing case (run in a scratch clone):** one `EcScheme::None` chunk on a draining
    `FsChunkStore`, with one byte appended to its `.frag` file. Without the `codec.rs` change,
    `reconcile_step` returns `Ok(Changed)`. With it, `Err(Store(IntegrityFault { .. "buffer has bytes
    after the payload checksum" }))`. Reconstruction does not rebuild a single-copy chunk
    (`crates/custodian/src/reconstruction.rs:998`), so every later pass would hit the same error.
  - **Why this is not `[impl]`:** the bare `?` predates this patch, and any corrupt fragment already
    triggers it. The patch only adds fragments with extra bytes to that group. The deployed custodian
    loop does not run rebalance today: the only `RebalanceContext` values are built in tests, and
    `crates/server/src/custodian.rs:428` only takes it as a parameter.
  - **Decision:** accept this as part of decision 3, and consider a separate issue for the `?` in
    rebalance.

## Refutation attempts that failed

- **Red→green evidence: holds.** I re-ran it with only `crates/chunk-format/src/codec.rs` reverted.
  The three `rejects_bytes_after_*` tests fail and
  `a_short_or_corrupt_fragment_is_not_reported_as_trailing_bytes` passes, as in
  `gate-logs/C4-verify.log`. That fourth test is a regression guard, not red evidence. With the fix,
  all four pass. The tests call the production `decode` (`crates/chunk-format/src/codec.rs:72`), not a copy.
- **Second red from conformance: holds.** With the decoder reverted, `cargo xtask conformance` reports
  `1 of 12 vectors failed: invalid vector trailing-bytes was accepted`. With the fix, 5 valid and 7
  invalid vectors pass. The brief derived this red from the code without running it. It is now run.
- **Vector drift: none.** `cargo xtask gen-vectors` on the patched tree changed no committed file, so
  the existing vectors stay byte-identical and the new one matches its definition
  (`xtask/src/vectors.rs:196`).
- **Boundary slips in the new check: none.** `C5-mutants` is still pending, so I swept `decode` alone:
  27 mutants, 26 caught, 1 unviable, 0 missed. All three mutants of the new comparison
  (`crates/chunk-format/src/codec.rs:134`) are caught. I did not sweep `error.rs` or `xtask`.
- **The defect as reported, at the store: fixed.** A scratch test against the real `FsChunkStore` shows
  that `put_fragment` refuses a fragment with one extra byte, and that `get_fragment` refuses one
  already on disk. Both return `IntegrityFault` (`crates/chunkstore-fs/src/lib.rs:276`, `:450`).
- **A reader that bypasses `decode`, or a writer that pads: none found.** Every non-test reader of
  fragment bytes goes through `decode` (`crates/core/src/read.rs:320`, `:412`;
  `crates/core/src/repair.rs:108`, `:125`; `crates/chunkstore-fs/src/lib.rs:167`). Nothing in the
  workspace pads fragments.
- **Header extension miscounted as extra bytes: no.** `checksum_end` starts from `header_length`
  (`crates/chunk-format/src/codec.rs:123`), and the extension test covers both outcomes.

## Minor, not worth a round

- The doc line added at `crates/chunk-format/src/codec.rs:70` moves the code down by one, so the test
  comment at `crates/chunk-format/src/codec.rs:228-233` is now off by one. It cites `:72` and `:89`;
  those checks are now at 73 and 90. Behaviour is unaffected.

<!-- pdca:leaf-complete -->
