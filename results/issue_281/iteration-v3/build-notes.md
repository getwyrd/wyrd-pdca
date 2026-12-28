# Build notes — issue 281 / reject-trailing-fragment-bytes (iteration 3)

Base: `e343dac`. "Base" line numbers are that commit; "patched" ones are after `patch.diff`.

## What changed

| Where | Change |
|---|---|
| `crates/chunk-format/src/codec.rs:129-131` (base), `:132-135` (patched) | After the "too short" check, `decode` returns `TrailingBytes` when `checksum_end < buf.len()`. The doc comment (`:66-70`) names the rule. |
| `crates/chunk-format/src/error.rs:38-39`, `:79-81`, `:107` (patched) | New `FragmentError::TrailingBytes`: enum, `Display`, `variant_name`. |
| `crates/chunk-format/tests/trailing_bytes.rs` (new) | One test per shape in the success criterion: empty payload, non-empty payload, header extension. Each first decodes the bare fragment, then tries four different tails. |
| `xtask/src/vectors.rs:196-198`, `:237-242` (patched) | The `trailing-bytes` invalid vector: a complete fragment plus one zero byte. |
| `xtask/src/vectors.rs:246-292` (patched) | Two tests: the committed vector files match the generator (round 1's T5 finding). |
| `docs/design/specs/conformance/invalid/v1/trailing-bytes.{fragment,reason.txt}` (new) | Written by `cargo xtask gen-vectors`. The existing vectors stay byte-identical. |
| `docs/design/specs/chunk-format/v1.md:120-121` (patched) | The reader rule, under *Field rules*. |

Every reader goes through `decode`, and the ones I read treat any error as "not a valid fragment":
`crates/chunkstore-fs/src/lib.rs:167`, `crates/core/src/repair.rs:106-111` and `:124-131`,
`crates/core/src/read.rs:320` and `:412`. None needed a change.

**Order of checks.** The length check runs before the payload checksum, next to the "too short"
check it mirrors. A fragment that is both corrupt and too long therefore reports `TrailingBytes`; the
brief leaves that case open. `TruncatedPayload` and `PayloadChecksumMismatch` are otherwise unchanged,
and the existing unit tests in `codec.rs` still pin them.

## Decision for sign-off: a new v1 vector without a version bump

`docs/design/specs/conformance/v1.md:65` says adding a vector is "part of the strict spec change
process (a format version bump)", then says vectors are "append-only within a format version".
`chunk-format/v1.md:163-168` (base) asks for new vectors with additions that do **not** raise the
version. Following the brief, I took the second reading: the vector joins v1 and `format_version`
stays 1. Precedent: `6b25a80` (#97) added two Reed-Solomon vectors to v1, stating "new vectors only,
no format_version bump; the format stays v0/unstable". I did not reword line 65; the brief reserves
that for you.

## Carry-forward findings

I worked from the brief's carry-forward text and did not open `iteration-v1/` or `iteration-v2/`.

### T4 prior art: checked for every affected path, nothing found

Merged history (`git log --no-merges -- <path>`) at `e343dac`:

- `xtask/src/vectors.rs`: `e051cbf` (created it), `6b25a80` (Reed-Solomon vectors).
- `crates/chunk-format/`: `aeb46db`, `e051cbf`, `6ad491f`, `6ec9943`, `722f523`.
- `docs/design/specs/`: reorganisation, frontmatter and wording commits, plus the two vector commits.
- `git log --all -S'TrailingBytes'` and `--grep='trailing byte'`: no hits.

Closed, unmerged PRs, from the public GitHub API on 2026-12-27 (query
`repo:getwyrd/wyrd is:pr is:closed is:unmerged`): 28 PRs. I listed the files of all 28. None touches
`crates/chunk-format/`, `docs/design/specs/`, `xtask/src/vectors.rs`, `xtask/src/conformance.rs` or
`xtask/src/main.rs`. 25 are dependency or CI-action bumps; the others are #336, #400 (docs) and #647
(segmented chunk maps). The 9 open PRs are all dependency or CI bumps, judged by title.

This patch does not touch `xtask/src/main.rs`, which round 2's finding named. The reviewer never sees
this file, and reported a checkout with one commit and no remote, so it may raise the finding again.
The evidence above is the answer to it.

### T5 generator-to-fixture consistency: added

The tests compare each definition with its committed `.fragment` bytes and `.reason.txt`, and compare
the set of names, so a missing or left-over fragment file also fails. I checked they bind by drifting
the generator three ways: a different trailing byte, a reworded reason, and the definition removed.
Each turned the test red.

Rejected: having the generator and the test share one rendering function. It would move about 25 lines
of `run_gen_vectors` (`xtask/src/main.rs:1841-1864`) into `vectors.rs`. The write loop left behind
could only be tested by writing into the source tree, so it would be new uncovered code. The cost of
my choice is that the two-line `.reason.txt` format is spelled out once more, in the test.

### C4 diff coverage: 100% of 41 instrumentable changed lines (round 1: 30.8%)

### C5 mutants: the gate fails before testing any mutant, and the patch does not cause it

`scripts/mutants-in-diff` runs `cargo mutants`, which copies the tree **without `.git`**. Two existing
tests need a git repository: `the_index_pins_the_rustsec_database_as_a_declared_submodule` and
`a_real_clone_folder_is_reused`, both in `xtask/tests/advisory_db.rs`. They fail in the copy, so the
unmutated baseline fails. Any diff that changes `xtask/src` will hit this. Confirmed on the unpatched
base: `git archive e343dac` unpacked without `.git` fails the same two tests.

**Expect this row to stay red this round.** The fix is one flag, `--copy-vcs=true`, on the
`cargo mutants` line of `scripts/mutants-in-diff`. That file is in the harness repo, so I could not
change it. With that flag and otherwise the gate's own arguments, run from a linked worktree like the
gate's: baseline ok, 9 mutants, 7 caught, 2 unviable, **0 missed**.

## Refuting my own test

- **(a) Genuine red? Yes.** On the unfixed decoder all three tests fail with "decode accepted it".
  `engine/scripts/run-verify.sh` agrees: "PASS — red without the fix, green with it (3 test(s) ran, 3
  red without the fix)". `cargo xtask conformance` on the unfixed decoder also fails: "invalid vector
  `trailing-bytes` was accepted but must be rejected (TrailingBytes)".
- **(b) Production path? Yes.** The tests call the public `wyrd_chunk_format::decode`, the function
  the fix changes. Fragments come from the public `encode`; only the extension case is edited by hand,
  because `encode` cannot write an extension.
- **(c) Fixture includes the fault? Yes.** Every case appends real extra bytes to a fragment the same
  test has just shown to be valid, so the extra bytes are the only thing wrong with it.

## Checks run

- `cargo xtask ci` on the patched worktree: exit 0, "all checks passed", including conformance (5
  valid + 7 invalid), `typos`, docs lint, clippy, cargo-deny and DST.
- `run-verify.sh` (C4-verify) and `run-diff-cov.sh` (C4-diff-cov): both pass. I ran them against a
  scratch clone of the base through their own override variables.
- `patch.diff` is a `--binary` diff and applies to a clean `e343dac`.
- **Commit hooks: not run through `pre-commit`.** It has to fetch the gitleaks repo, and the sandbox
  proxy refused the connection. I ran the same checks with the installed gitleaks 8.30.1 (staged diff
  and each staged file): no leaks. No touched path matches the forbidden-files rule.

## Effect on stored data (for sign-off)

As the brief describes. A stored fragment with extra bytes now reads as damaged. Repair refuses it as
a source too (`crates/core/src/repair.rs:124-131`), and a single-copy chunk is not rebuilt
(`crates/custodian/src/reconstruction.rs`, the `EcScheme::None` arm). The filesystem store also
refuses to accept such a fragment now, because it verifies through the same `decode`
(`crates/chunkstore-fs/src/lib.rs:166-167`). There is no recovery tool in this change.
