# Adversarial review: issue 281 / reject-trailing-fragment-bytes

**Result:** I could not refute the decoder fix or its red→green evidence. One item needs a human: the
brief's *Effect on stored data* leaves out a consequence that I reproduced.

I ran everything below in a scratch copy of `$PDCA_TARGET`, which I have since deleted.

## For the human

- NEEDS-HUMAN [human] — `crates/custodian/src/rebalance.rs:639`: the brief's *Effect on stored data*, which sign-off decision 3 rests on, does not mention draining a server. After this patch, one stored fragment with extra bytes makes every rebalance pass over its draining server fail.
  - **Reproduced:** two single-copy objects on a draining `FsChunkStore`, with one extra byte appended to the first object's `.frag` file, then three passes of `reconcile_step`. Without the new check, both objects moved and the drain ended `Ok(Satisfied)`. With it, the last pass returned `Err("reconciliation store access: fragment integrity failure … buffer continues past the payload checksum")`, and the damaged object never moved. In one of six runs the healthy object did not move either.
  - **Cause:** the store now answers `IntegrityFault`. The `?` at `:639`, and again at `:222`, ends the whole pass, so chunks planned after the damaged one are not reached. The comment above it (`:614-621`) says a checksum-failing fragment only aborts that one move. Scrub (`crates/custodian/src/scrub.rs:313`) and reconstruction (`crates/custodian/src/reconstruction.rs:1143-1147`) both catch this fault.
  - **How long it lasts:** a single-copy chunk is never rebuilt (`reconstruction.rs:995-1004`), so its drain would stay blocked until someone steps in.
  - **Limits:** the `?` predates this patch, and from reading the code any bit rot triggers it too. The patch only adds a new kind of fragment that reaches it. No shipped role runs this loop today: every `reconcile_pass` call in `crates/server/src/custodian.rs` (`:547`, `:841`, `:947`) passes `None` for rebalance. I would not block this fix on it.
  - **Decision:** accept the wider effect and open a separate issue for `rebalance.rs:639`, or require that fix first.

## Attempted and not refuted

- **The red→green proof holds.** With only the check at `crates/chunk-format/src/codec.rs:132-135` removed, 3 of the 4 tests in `crates/chunk-format/tests/trailing_bytes.rs` fail, at `:45`. With it restored, all 4 pass. The fourth test guards the neighbouring errors and is meant to pass both ways. The tests call the production `decode`, not a copy.
- **The second red also holds.** Without the check, `cargo xtask conformance` reports ``invalid vector `trailing-bytes` was accepted but must be rejected (TrailingBytes)``. The brief had derived this red from the code and not run it.
- **The comparison is well tested.** `C5-mutants` is still `pending` in `check-gates.json`, so I changed the `<` at `codec.rs:133` by hand. `<=`, `>` and `==` all fail tests. `!=` passes, but it is equivalent, because the check above it has already returned for shorter buffers.
- **No reader bypasses the check.** The filesystem store (`crates/chunkstore-fs/src/lib.rs:167`), the read path (`crates/core/src/read.rs:320`, `:412`) and repair (`crates/core/src/repair.rs:108`, `:125`) all call this `decode`. I found no Wyrd writer that adds bytes after the payload checksum.
- **The vectors are sound.** `trailing-bytes.fragment` is 56 bytes: a valid 55-byte fragment plus `00`. Re-running `gen-vectors` reproduces the committed tree exactly, and the existing vectors are unchanged from the base.
- **The generator test detects drift.** After I edited `bad-magic.reason.txt` by hand, `committed_vectors_match_the_generator` (`xtask/src/vectors.rs`) failed and named that file.

## Minor notes, no action needed

- `crates/chunk-format/src/codec.rs:66-70`: the doc comment says the rules are enforced "in order", but no test fixes the order of the last two. Moving the new check after the payload checksum passes every `wyrd-chunk-format` test and conformance. Only a fragment with both a corrupt payload and extra bytes would report a different error. It is rejected either way, and neither the brief nor the spec says which error comes first.
- `xtask/src/main.rs:1841-1843`: no test runs the loop that writes the files. Making it write empty files broke no generator test. The new test compares `vectors::files()` with the committed tree, so it would catch bad output once the files were regenerated.

<!-- pdca:leaf-complete -->
