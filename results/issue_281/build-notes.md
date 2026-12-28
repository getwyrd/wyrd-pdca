# Build notes — issue 281 / reject-trailing-fragment-bytes

Base: `origin/main @ e343dac`. Line numbers are post-patch unless marked "base".

`decode` now rejects a buffer that continues past the payload checksum, with a new
`TrailingBytes` error. The full project gate passes on the final tree.

## Decisions for the human at sign-off

This patch changes a normative on-disk spec. It needs three decisions:

1. **The new reader rule.** `docs/design/specs/chunk-format/v1.md:120-122`: a fragment ends where
   its payload checksum ends, and a reader MUST reject bytes after it.
2. **A new v1 vector without a version bump.** The two specs disagree.
   - `conformance/v1.md:65` says adding a vector is "a format version bump", then calls vectors
     "append-only within a format version".
   - `chunk-format/v1.md:166-171` requires new vectors for additions that do **not** raise the
     version.
   - I followed the brief's reading: append to v1, no bump. The precedent is `6b25a80` (#97), which
     added two Reed-Solomon vectors to v1: "new vectors only, no format_version bump; the format
     stays v0/unstable". One difference: #97 covered a code point that was already specified, while
     this vector comes with a new reader rule.
   - The alternative is to reword line 65 in this PR. I did not touch it.
3. **Stored fragments that already carry extra bytes read as damaged after this.** No Wyrd writer
   makes them, but a D server accepted them from any other client. There is no recovery tool here.
   - Reed-Solomon with at least k other intact fragments: rebuilt, if a server is free to take it.
   - Fewer than k intact: reported as data loss (`crates/custodian/src/reconstruction.rs:1618-1637`).
   - Single copy (`EcScheme::None`): not rebuilt (`reconstruction.rs:995-1004`), so its object can no
     longer be read.

## What changed

| Where | Change |
|---|---|
| `crates/chunk-format/src/codec.rs:133-136` | reject `checksum_end < buf.len()` with `TrailingBytes` |
| `crates/chunk-format/src/codec.rs:66-71` | doc comment names the new rule |
| `crates/chunk-format/src/error.rs:38-39, 79-81, 107` | the variant, its message, its `variant_name()` |
| `xtask/src/vectors.rs:196-197, 236-241` | the `trailing-bytes` invalid vector |
| `xtask/src/vectors.rs:245-289` | test: committed vector files equal their definitions |
| `docs/design/specs/chunk-format/v1.md:120-122` | the reader rule |
| `docs/design/specs/conformance/invalid/v1/trailing-bytes.{fragment,reason.txt}` | written by `cargo xtask gen-vectors` |
| `crates/chunk-format/tests/trailing_bytes.rs` | the new test |

The check sits after the too-short check and before the payload checksum. A short buffer is still
`TruncatedPayload` and a corrupt payload without extra bytes is still `PayloadChecksumMismatch`; the
test pins both. A fragment that is corrupt **and** too long now reports `TrailingBytes`.

`gen-vectors` left every existing vector byte-identical (`git diff` on the conformance directory
shows only the two new files).

Ruled out: checking in the filesystem store instead (`crates/chunkstore-fs/src/lib.rs:164-172`).
Every reader goes through `decode`, so a store check would leave the other readers accepting these
bytes.

## Refute your own test

- **(a) Genuine red? Yes.** On the unpatched base, and again with only the `codec.rs` check removed,
  the three `rejects_bytes_after_*` tests fail because `decode` returns `Ok`. The fourth test
  (truncation and corruption keep their errors) passes in both states by design; it is a regression
  guard. Second red: with the check removed, `cargo xtask conformance` exits 1 with "invalid vector
  `trailing-bytes` was accepted but must be rejected (TrailingBytes)".
- **(b) Production path? Yes.** The test calls the public `wyrd_chunk_format::decode` and `encode`.
  Only the header extension is built by hand, because `encode` cannot write one.
- **(c) Fixture includes the fault? Yes.** Each case appends real bytes (one zero byte, four `0xff`
  bytes, a whole second fragment) to a fragment it first proves decodes. It covers an empty payload,
  a non-empty payload, and a 9-byte extension (`header_length` 53).

## Gates I ran

- `engine/xtask.sh ci`: exit 0 on the final tree ("all checks passed", 5 valid + 7 invalid vectors).
- Commit hooks: `cargo fmt` clean; `gitleaks`, run by hand per file, found no leaks; `typos` clean.
  I did not run the installed `pre-commit` hook itself, because I made no commit.
- `patch.diff` applies to `e343dac` and gives exactly the tree I tested.
- Not run: `run-verify.sh` and `run-diff-cov.sh`. They create worktrees and branches outside the
  directories I may write to. Red and green above are from `cargo test` under `timeout`.

### C5-mutants: why it errored in rounds 1-3

"cargo test failed in an unmutated tree" comes from how the gate runs, not from this patch.
`cargo mutants` copies the tree without `.git`, and two existing tests in `xtask/tests/advisory_db.rs`
(`:39` and `:211`) need a git checkout. I reproduced it. It should hit **any** bundle that changes
`xtask`, so expect C5 to error on this one again. Adding `--copy-vcs=true` to
`scripts/mutants-in-diff` avoids it; that is an Act change, not mine to make.

With that flag, in a scratch clone: 9 mutants, 7 caught, 2 unviable, 0 missed. The first run missed
one: my generator test still passed if `invalid_vectors()` returned nothing. The test now compares
the whole directory with the definitions, so a missing, extra or changed file fails it.

## Carry-forward

**Prior art for every affected path (T4, rounds 1-5).** The brief's search left out `xtask`. I
searched the real history and GitHub's public API on 2026-12-28:

- Merged, on the source and spec files this patch edits:
  - `xtask/src/vectors.rs`: `e051cbf` (created it) and `6b25a80` (#97, the precedent above).
  - `codec.rs` and `error.rs`: `e051cbf` and `6ec9943` (#225, mutant tests).
  - `chunk-format/v1.md`: `81e95dc` (frontmatter) and earlier documentation commits.
  - None of them deals with trailing bytes.
- Closed without merging: 28 PRs in the whole repo. I listed the files of each one; **none** touches
  `crates/chunk-format`, `docs/design/specs`, or `xtask/src/{vectors,main,conformance}.rs`.
- Open: 9 PRs, all dependency or CI version bumps by title. No PR has "trailing" in its title.

`xtask/src/main.rs` is not changed by this patch, so it is no longer an affected path.

The reviewer cannot see this file, so it may raise the same finding again. No rebuild can fix that:
the evidence has to go into the brief's *Prior-art check* field, which I cannot write.

**Generator-to-fixture check (T5, round 1).** Added: `xtask/src/vectors.rs:245-289`. It does not
compare `.expected.json`, because `cargo xtask conformance` already checks those against a decode.

I built from the brief alone and did not open the `iteration-v*` directories, so some of this may
match an earlier attempt.
