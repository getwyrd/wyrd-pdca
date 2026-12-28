# Build notes: issue 281, reject trailing fragment bytes (attempt 4)

`decode` now returns `TrailingBytes` for any buffer longer than its fragment. The new test is red on
the unfixed decoder and green with the fix, and `cargo xtask ci` passes. The prior-art check that sent
rounds 2 and 3 back is done below; it finds no earlier attempt on any affected path.

Line numbers are on `origin/main @ e343dac`.

## What changed

| Where | Change |
|---|---|
| `crates/chunk-format/src/codec.rs:129-131` | After the `TruncatedPayload` check, `checksum_end < buf.len()` returns `TrailingBytes`. Doc comment at `:66-70` updated. |
| `crates/chunk-format/src/error.rs:37`, `:74-76`, `:101` | New unit variant `TrailingBytes`: enum, `Display`, `variant_name`. |
| `docs/design/specs/chunk-format/v1.md:119` | New reader rule after the header-extension rule. |
| `xtask/src/vectors.rs:190`, `:232` | New invalid vector `trailing-bytes`: the base fragment plus one zero byte. |
| `docs/design/specs/conformance/invalid/v1/trailing-bytes.{fragment,reason.txt}` | Written by `cargo xtask gen-vectors`. Every existing vector file is byte-identical. |
| `xtask/src/vectors.rs:234`, `xtask/src/main.rs:1841-1864` | The code that renders the vector files moves from `run_gen_vectors` into `vectors::files()`, so a test can compare its output with the committed files. |
| `crates/chunk-format/tests/trailing_bytes.rs` | New test, named by the brief. |

## Choices

- **Length before payload checksum.** A payload that is corrupt and also has extra bytes reports
  `TrailingBytes`. The brief fixes the error only for a corrupt payload without extra bytes, which
  stays `PayloadChecksumMismatch` and is tested.
- **No byte count in the variant.** `TruncatedPayload`, its counterpart, has none either.
- **The generator refactor (`vectors::files()`).** Round 1 asked for a check that the generator and
  the committed files agree. The smaller option was a test that repeats the rendering code. That is
  about 15 duplicated lines that could drift from what `gen-vectors` really writes, which is the
  fault the test is for. Moving the code takes 24 lines out of `main.rs` and leaves one copy.
- **The vector is added to v1 with no version bump.** `conformance/v1.md:65` can be read against this,
  but its next sentence calls vectors append-only within a version, and `chunk-format/v1.md:163-168`
  asks for new vectors without a bump. Precedent: `6b25a80` (#97), "new vectors only, no
  format_version bump; the format stays v0/unstable". This is decision 2 for sign-off.

## Evidence

| Check | Result |
|---|---|
| `trailing_bytes` with the fix | 4 of 4 pass |
| `trailing_bytes`, decoder reverted | 3 fail (`decode` returned `Ok`), 1 passes (it covers the errors that must not change) |
| `cargo xtask conformance` with the fix | 5 valid + 7 invalid pass |
| `cargo xtask conformance`, decoder reverted | fails: `trailing-bytes` was accepted |
| Generator test, vector definition changed (`push(1)`), file kept | fails, naming `trailing-bytes.fragment` |
| `engine/xtask.sh ci` | all checks passed |
| Changed lines covered | 52 of 55, by my own count from `cargo llvm-cov`, not the gate's script |
| `cargo fmt --check`, `gitleaks` on the 8 files | clean |

I did not run `run-verify.sh`: it needs the `../wyrd-verify` worktree, which I may not write.

**Refuting the test**
- (a) Genuine red? Yes: reverted `codec.rs` and `error.rs` and re-ran; 3 of 4 tests failed.
- (b) Production path? Yes: it calls `wyrd_chunk_format::decode`, which every reader uses. Only the
  extension fixture is built by hand, because `encode` cannot write an extension.
- (c) Fixture includes the fault? Yes: real extra bytes (one zero byte, one 0xff, a second checksum,
  a second whole fragment) after an empty payload, a payload, and a header extension. Each fragment
  is first shown to decode without them.

## Carry-forward

**Prior art (rounds 1-3).** Checked for `crates/chunk-format/`, `xtask/` and `docs/design/specs/`:
- *Merged:* `xtask/src/vectors.rs` has two commits, `e051cbf` and `6b25a80`. `xtask/src/conformance.rs`
  has two, `e051cbf` and `5f875f8`. None is about trailing bytes.
- *Closed without merging:* 27 of the 573 closed PRs. None touches any of the three paths. Read from
  GitHub's public API; #1251 and #1257 over plain git, after the API rate limit.
- *Open PRs:* not re-checked (same rate limit). The brief says there are none.

The reviewer cannot see this file, and its checkout has no history, so it may raise this finding
again. Only the brief can carry the evidence to it.

**C5 mutants (rounds 1-3).** The failure is in the gate, not the patch. `cargo mutants` copies the
tree without `.git`, and two existing tests in `xtask/tests/advisory_db.rs` need a git repository
(`the_index_pins_the_rustsec_database_as_a_declared_submodule`, `a_real_clone_folder_is_reused`). Any
patch that touches `xtask/` fails there, so the row will be red again. For Act: `--copy-vcs=true` in
`scripts/mutants-in-diff` may fix it; I have not tried it.

I ran it per crate instead, with `xtask` limited to `--bins`: 14 mutants, 11 caught, 2 unviable,
1 missed. The missed one replaces `run_gen_vectors` with `Ok(())`. That function had no test before
either, and a test for it would write into the source tree.

## For the human

- The three sign-off decisions in the brief still stand: the reader rule, the vector without a version
  bump, and stored fragments with extra bytes that may become unreadable.
- Not changed: `decode` casts `payload_length` to `usize`, which would cut off a length over 4 GiB on
  a 32-bit build. It is outside this brief.
- One read of `docs/INTEGRATION.md` (§3 and §8) was denied, so I took the runner and hook details from
  `pdca.toml`, the engine scripts and `.pre-commit-config.yaml`.
