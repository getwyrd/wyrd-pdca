# Adversarial review: issue 281 / reject-trailing-fragment-bytes

**Result:** I could not refute the decoder fix or its red→green evidence. I found one effect on
already-stored data that the brief does not list, and it bears on sign-off decision 3.

## For sign-off

- NEEDS-HUMAN [human] — One stored single-copy fragment with extra bytes now stops its D server from ever finishing a drain. The brief's *Effect on stored data* lists unreadable objects and missing repair, but not this.
  - **Path:** the new check (`crates/chunk-format/src/codec.rs:133`) makes the store's `get_fragment` return an `IntegrityFault`. `evacuate_chunk` passes it up with `?` (`crates/custodian/src/rebalance.rs:639`), and so does the loop over planned moves (`crates/custodian/src/rebalance.rs:222`). The pass ends there, and moves planned after that chunk are not attempted.
  - **Why it does not heal:** reconstruction does not rebuild an `EcScheme::None` chunk (`crates/custodian/src/reconstruction.rs:998`), so every later pass fails the same way.
  - **Reproduced** in a scratch copy with real `FsChunkStore`s: one draining server, one `None` fragment with one extra byte, and three healthy `None` objects. With the fix, all 3 passes returned `Err(IntegrityFault … "buffer continues past the payload checksum")` and the drain stayed `Pending`. Depending on scan order, healthy objects were also left on the draining server. With only the decoder check removed, pass 1 returned `Changed` and the drain was `Satisfied`.
  - **Limits:** the `?` handling is older than this patch and already applies to any corrupt single-copy fragment. What is new is that a fragment with extra bytes, which drains cleanly today, now takes that path. The brief says no Wyrd writer produces one, so exposure is limited to bytes put by other clients.
  - **Decision:** accept this as part of decision 3, or open a separate issue so a drain skips and names a corrupt fragment instead of ending the pass. I would not widen this patch.

## Attempted and not refuted

- **Red→green evidence holds.** I removed only the check at `crates/chunk-format/src/codec.rs:132-135` and kept everything else. The three `rejects_bytes_after_*` tests failed because `decode` returned `Ok`, and the fourth test passed, as it should. With the fix all four pass. The tests call the production `decode`, not a copy (`crates/chunk-format/tests/trailing_bytes.rs:45`).
- **The second red in the brief holds.** With the check removed, `cargo xtask conformance` reports ``invalid vector `trailing-bytes` was accepted but must be rejected (TrailingBytes)``. With the fix it reports 5 valid and 7 invalid vectors passing.
- **Boundaries hold.** By reading, `checksum_end` is overflow-checked and covers `header_length`, so an extension is not counted as trailing bytes (`crates/chunk-format/src/codec.rs:123-135`). One byte short is still `TruncatedPayload`, and a corrupt payload of the right length is still `PayloadChecksumMismatch`; both are tested.
- **No other reader bypasses the check.** The read path, scrub, reconstruction, rebalance and the filesystem store all verify through `wyrd_chunk_format::decode` (`crates/core/src/read.rs:320`, `crates/core/src/read.rs:412`, `crates/core/src/repair.rs:108`, `crates/core/src/repair.rs:125`, `crates/chunkstore-fs/src/lib.rs:167`).
- **The `gen-vectors` refactor changes no output.** Re-running it over the patched tree left every file under `docs/design/specs/conformance` byte-identical (`xtask/src/main.rs:1841`).
- **The new generator test is not a tautology.** `committed_vectors_match_the_generator` (`xtask/src/vectors.rs:287`) failed when I removed `trailing-bytes.fragment`, and again when I added a vector the generator does not define.

## Notes, no action needed

- The failure message at `xtask/src/vectors.rs:303` says to run `cargo xtask gen-vectors`. That does not help with a leftover file, because the generator never deletes: I ran it and the test still failed. Vectors are append-only within a format version, so this should be rare, and the message does name the file.
- `C5-mutants` is `pending` in `check-gates.json`, so there is no mutation evidence for this round yet. I did not run a sweep. By reading, changing `<` to `<=`, `==` or `>` at `crates/chunk-format/src/codec.rs:133` would fail the new tests.

<!-- pdca:leaf-complete -->
