# Build notes: issue 281, reject trailing fragment bytes (attempt 5)

`decode` now returns `TrailingBytes` for any buffer longer than its fragment. The new test is red on
the unfixed decoder and green with the fix, and `cargo xtask ci` passes. The prior-art check that
sent rounds 1 to 4 back is redone below for every affected path. It finds no earlier attempt.

**The reviewer cannot see that evidence**, because this file is withheld from it. It will probably
raise the finding again until the search is recorded in the brief's *Prior-art check* field, which
only names `crates/chunk-format/**` and `docs/design/specs/**` today.

Line numbers are in the patched tree; the base is `origin/main @ e343dac`.

## What changed

| Where | Change |
|---|---|
| `crates/chunk-format/src/codec.rs:132-135` | After the `TruncatedPayload` check, `checksum_end < buf.len()` returns `TrailingBytes`. Doc comment at `:69-70` updated. |
| `crates/chunk-format/src/error.rs:39`, `:79`, `:107` | New unit variant `TrailingBytes`: enum, `Display`, `variant_name`. |
| `docs/design/specs/chunk-format/v1.md:120-122` | New reader rule after the header-extension rule. |
| `xtask/src/vectors.rs:193`, `:238` | New invalid vector `trailing-bytes`: the base fragment plus one zero byte. |
| `docs/design/specs/conformance/invalid/v1/trailing-bytes.{fragment,reason.txt}` | Written by `cargo xtask gen-vectors`. The existing vector files are byte-identical. |
| `xtask/src/vectors.rs:248`, `xtask/src/main.rs:1841` | The code that renders the vector files moves from `run_gen_vectors` into `vectors::files()`, so a test can compare its output with the committed files (`vectors.rs:287`). |
| `crates/chunk-format/tests/trailing_bytes.rs` | New test, named by the brief. |

I read `iteration-v4/patch.diff` and its build notes, which the carry-forward block points at. The
fix is the same, because no finding was against it. One thing differs: the generator test now lists
only the files that disagree. Before, it printed both full file lists.

## Prior art

| Source | What I checked | Result |
|---|---|---|
| Merged, `xtask/src/vectors.rs` | all 2 commits | `e051cbf` (first version), `6b25a80` (Reed-Solomon vectors) |
| Merged, `xtask/src/main.rs` | history of `run_gen_vectors`, out of 47 commits on the file | `aeb46db`, `e051cbf`: never changed since it was written |
| Merged, `xtask/src/conformance.rs` | all 2 commits | `e051cbf`, `5f875f8` (collects failures) |
| Merged, `crates/chunk-format/`, `docs/design/specs/`, `xtask/` | any diff containing "trailing bytes" | none |
| Closed without merging | file lists of all 28 pull requests | none touches `crates/chunk-format/`, `xtask/` or `docs/design/specs/` |
| Open | file lists of all 9 pull requests | none touches them; all are dependency bumps |

The pull requests come from GitHub's public API on 2026-12-28, without a login.

## Choices

- **Length before payload checksum.** A payload that is corrupt and also has extra bytes reports
  `TrailingBytes`. The brief fixes the error only for a corrupt payload without extra bytes. That
  one stays `PayloadChecksumMismatch` and is tested.
- **No byte count in the variant.** `TruncatedPayload`, its counterpart, has none either.
- **Moving the rendering code.** Round 1 asked for a check that the generator and the committed files
  agree. The smaller option was a test that repeats the rendering, about 15 duplicated lines that
  could drift from what `gen-vectors` writes, which is the fault the test is for.
- **The vector is added to v1 with no version bump.** `conformance/v1.md:65` can be read against
  this, but its next sentence calls vectors append-only within a version, and
  `chunk-format/v1.md:163-168` (base) asks for new vectors without a bump. Precedent: `6b25a80`
  (#97), "new vectors only, no format_version bump; the format stays v0/unstable".

## Evidence

| Check | Result |
|---|---|
| `trailing_bytes` on the base | 3 of 4 fail because `decode` returned `Ok`; the fourth covers errors that must not change |
| `trailing_bytes` with the fix | 4 of 4 pass |
| `cargo xtask conformance`, decoder unfixed | fails: `trailing-bytes` was accepted |
| `cargo xtask conformance` with the fix | 5 valid + 7 invalid pass |
| Generator test with a changed definition, a missing file, a stray file | fails each time and names the file |
| `engine/xtask.sh ci` | all checks passed |
| Mutants on the changed lines | 14: 11 caught, 2 unviable, 1 missed |
| `cargo fmt --check`, `typos`, `gitleaks` on the 8 files | clean |

- The missed mutant replaces `run_gen_vectors` with `Ok(())`. It had no test before either, and a
  test for it would write into the source tree.
- I ran `cargo mutants` with `--in-place`, one crate at a time, not through
  `scripts/mutants-in-diff`. In my sandbox its copy step stops at `.claude/settings.local.json`.
- I did not run `run-verify.sh` (the C4 gate): it needs a worktree I may not write to.

**Refuting the test**
- (a) Genuine red? Yes. It fails on the base, and again with only the new check disabled.
- (b) Production path? Yes. It calls `wyrd_chunk_format::decode`, which every reader uses. Only the
  extension fixture is built by hand, because `encode` cannot write an extension.
- (c) Fixture includes the fault? Yes. Real extra bytes (a zero byte, a 0xff byte, a second checksum,
  a second whole fragment) follow an empty payload, a payload, and a fragment with a header
  extension. Each fragment is first shown to decode without them.

## For the human

- The brief's three sign-off decisions still stand: the reader rule, the vector without a version
  bump, and stored fragments with extra bytes that may become unreadable.
- On the second one, the precedent is weaker than the brief suggests. `6b25a80` added *valid* vectors
  that needed no reader or format change. This vector comes with a stricter reader rule.
- Not changed: `decode` casts `payload_length` to `usize`, which would cut off a length over 4 GiB on
  a 32-bit build. It is outside this brief.
