# Build notes — issue 281 / reject-trailing-fragment-bytes (iteration 2)

Line numbers are on `origin/main @ e343dac`, the brief's target.

## What the change does

`decode` now accepts a buffer only when it ends exactly where the payload checksum ends.
A longer buffer is rejected with the new `FragmentError::TrailingBytes`.

| Where (base line) | Change |
|---|---|
| `crates/chunk-format/src/codec.rs:129-131` | After the `TruncatedPayload` check, a second check: `checksum_end < buf.len()` returns `TrailingBytes`. Doc comment at `:66-70` lists the rule. |
| `crates/chunk-format/src/error.rs:37`, `:74`, `:101` | New variant: enum, `Display`, `variant_name`. |
| `docs/design/specs/chunk-format/v1.md:119` | New reader rule in *Field rules*. |
| `xtask/src/vectors.rs:194`, `:231` | New invalid vector `trailing-bytes`, last in the list. |
| `docs/design/specs/conformance/invalid/v1/trailing-bytes.{fragment,reason.txt}` | New files, written by `cargo xtask gen-vectors`. No existing vector file changed. |
| `xtask/src/main.rs:129`, `:1830-1839` | `run_gen_vectors` takes its two output directories as arguments. Same behaviour from the command line. |
| `xtask/src/main.rs:2280` (`mod tests`) | New test `the_committed_vectors_are_exactly_what_gen_vectors_writes`. |
| `crates/chunk-format/tests/trailing_bytes.rs` | The brief's test (new). |

**Order of checks.** The length check runs before the payload checksum is computed. A buffer
that is too short is still `TruncatedPayload`. A corrupt payload with nothing after it is still
`PayloadChecksumMismatch`. The brief does not say what a buffer that is both corrupt and too long
should return; it returns `TrailingBytes`. An extension is part of `header_length`, so it is
skipped and never counted.

## Carry-forward from iteration 1

**1. Generator-to-fixture check (T5): added.** The new test runs the real `run_gen_vectors` into
an empty directory and compares the result with the committed files, by name and by content. I
made it fail in three ways before trusting it:

- vector defined but not generated: red (file lists differ);
- definition changed, not regenerated: red (`trailing-bytes.fragment differs`);
- definition removed, files left behind: red (file lists differ).

It runs in `cargo test --workspace`, so `cargo xtask ci` covers it.

The generator had to accept an output directory for this, because a test must not write into the
source tree. The alternative was to leave `main.rs` alone and copy about 12 lines of rendering
code (encode, decode, JSON, the `error: …` text) into the test. That test would then have
checked its own copy and not the generator.

**2. Prior art for `xtask/src/vectors.rs` (T4): checked, none found.**

- Merged: `git log --all -- xtask/src/vectors.rs` gives two commits on every fetched branch,
  `e051cbf` (created the generator) and `6b25a80` (#97, the Reed-Solomon vectors). Neither deals
  with trailing bytes. `run_gen_vectors` in `main.rs` was only ever touched by `e051cbf`.
- Closed without merging: GitHub lists 28 such PRs in getwyrd/wyrd (queried 2026-12-27). I read the
  file list of all 28. None touches `xtask/src/vectors.rs`, `xtask/src/main.rs`,
  `xtask/src/conformance.rs`, `crates/chunk-format/**` or `docs/design/specs/**`.
- Open: 9 PRs, all dependency or CI version bumps by title. I did not read their file lists.

**3. Diff coverage: 30.8% → 97.9%** (46 of 47 lines, floor 80%), measured with
`engine/scripts/run-diff-cov.sh`. The one missed line is `main.rs:129`, the `gen-vectors` arm of
the command-line dispatch.

**4. C5 (mutants) will still report ERROR. The cause is not this patch.** cargo-mutants builds in
a copy of the tree without `.git`, and two tests in `xtask/tests/advisory_db.rs` (`:65`, `:202`)
need a git checkout. I reproduced the same two failures on the **unpatched** base exported without
`.git`. Any patch that changes `xtask` hits this, and the brief requires changing
`xtask/src/vectors.rs`.

With `--copy-vcs=true` added to the gate's own command, the run completes: **11 mutants, 9 caught,
2 unviable, 0 missed**. I got the same result in a normal clone and in a linked worktree (where
`.git` is a file, as in the driver's lanes). Both were scratch copies, not the lane worktree itself:
my sandbox refused to let cargo-mutants copy a protected file there.

Suggested harness fix, for Act: add `--copy-vcs=true` to the `cargo mutants` call in
`scripts/mutants-in-diff`. I did not put `copy_vcs` in the target's `.cargo/mutants.toml`,
because that changes every mutation run in the repo and is outside this brief.

## Decisions for sign-off

1. **The reader rule.** It adds a MUST to a normative on-disk spec (`status: draft`).
2. **A new vector in v1 with no version bump.** `conformance/v1.md:65` says adding a vector needs a
   version bump, then says vectors are append-only within a version. `chunk-format/v1.md:163-168`
   requires new vectors for additions that do not raise the version. I followed the second reading,
   as the brief says. Precedent: `6b25a80` (#97) added two vectors to v1, stating "new vectors only,
   no format_version bump; the format stays v0/unstable". `conformance/v1.md:65` is not reworded.
3. **Stored fragments that already have extra bytes** read as damaged after this fix. No Wyrd
   writer makes them, but a D server accepted them from any other client. Reed-Solomon chunks can
   be rebuilt only if at least k other fragments are intact; a single-copy object becomes
   unreadable. This patch has no recovery tool.

## Refuting my own test

- **(a) Red without the fix? Yes.** `engine/scripts/run-verify.sh` reverted the production files
  and re-ran the test: 4 of 5 fail, 5 of 5 pass with the fix. All three shapes in the criterion
  (payload, empty payload, header extension) fail separately, each with `accepted` where
  `TrailingBytes` is required. The fifth is the corrupt-payload control and passes both ways.
  The second red also held: `cargo xtask conformance` on the unfixed decoder reported
  ``invalid vector `trailing-bytes` was accepted but must be rejected``.
- **(b) Production path? Yes.** The test calls the public `wyrd_chunk_format::decode`, which the
  filesystem store calls at `crates/chunkstore-fs/src/lib.rs:167`. The generator test calls the real
  `run_gen_vectors`. Neither uses a mock.
- **(c) Fixture includes the fault? Yes.** Each case is a fragment that is first shown to decode,
  then given one byte, 4096 zero bytes, or a complete second fragment.

I did not add a test through the filesystem store itself; the criterion is on `decode`.

## Alternatives rejected

- **Check in the filesystem store** (`crates/chunkstore-fs/src/lib.rs:166`). Also about 3 lines,
  but `crates/core/src/read.rs` and `crates/core/src/repair.rs:108`, `:125` call `decode` directly
  and would still accept the bytes. The rule belongs in the decoder.
- **`TrailingBytes(usize)` with a count.** Its mirror, `TruncatedPayload`, carries none, and nothing
  would read the number.

## Checks run

- `engine/xtask.sh ci` on the final tree: all checks passed (fmt, clippy, build, tests, typos,
  docs, cargo-deny, conformance 5 valid + 7 invalid, DST).
- `engine/scripts/run-verify.sh`: PASS. `engine/scripts/run-diff-cov.sh`: PASS.
- `patch.diff` is made with `git diff --binary` and applies cleanly on `e343dac`.
- gitleaks, with the flags of the repo's commit hook, on all 8 files in the patch: clean.
- Not run: the `host-tikv` row. No `tikv` code names `FragmentError`.
