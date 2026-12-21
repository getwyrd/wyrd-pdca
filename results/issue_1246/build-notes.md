# Build notes — issue #1246 (687.2), round 6: a resolved id is used only while its name binds it

Withheld from the reviewer. For the human at sign-off.

## Base

- Worktree base `870e2b8` ("pdca-integrate: issue_1245") = the brief's `41ef9cf` plus child-1
  (#1245), per `stack-base` (`pdca-integration/main-racccbbf1a3ff`, tip `870e2b836359…`).
  Upstream `main` has not moved: `gh api repos/getwyrd/wyrd/compare/41ef9cf...main` reports 0
  ahead, 0 behind. `patch.diff` is `git diff 870e2b8` of the final tree, new files included
  (`git add -N`). Every `path:line` below is on the patched tree.
- Started from round 5's patch (`iteration-v5/patch.diff`), which applies cleanly to `870e2b8`.
  **This round changes no production code and no doc.** Only
  `crates/server/tests/name_binding_across_id_reuse.rs` differs from round 5: one helper, two
  legs, and three module-header lines. The other twelve files are byte-identical to round 5's.

## What the round-5 carry-forward asked, and why the code barely moves

Round 5's Check passed every gate (C4-ci, C4-verify 37 red-able, diff-cov 98.2%, T4 batch
review 0 blocking, host-tikv) and its reviewer found "no new builder-fixable defect"
(`iteration-v5/check-review.md`). The one item the auto-iterate sent back is:

> T4 Contribution — Confirm prior art for all 13 affected paths against merged history and
> closed/rejected work — the path-filtered investigation exposes only one synthetic commit and
> no remotes.

That is not a defect in the patch. The reviewer's copy of the target is a harness-built
snapshot with one synthetic commit and no remote, so the reviewer cannot run the audit there.
I ran it in round 5 too, but build notes are withheld from the reviewer, so it could not see
that either. Rebuilding the code cannot change what the reviewer's sandbox contains. So:

1. I re-ran the audit here, against the real history and the live tracker (below), and
   raise the reviewer's missing history as a NEEDS-HUMAN item so it reaches §6 instead of
   driving another rebuild.
2. I did **not** resubmit round 5 byte for byte. I added the one hardening the round-5
   adversary named as cheap and missing (next section). It closes a real gap in the
   in-process suite. It is not a response to a blocking finding.

**For the human, a harness bug:** the auto-iterate treats a reviewer NEEDS-HUMAN about the
reviewer's own environment as an "implementation-level finding" and rebuilds. Rounds 5 and 6
were both spent on it. Per the standing rule, this belongs upstream in `eduralph/pdca-harness`
(I did not file it; that is tracker state).

## The new legs: (E′), the order of the confirmation's two re-reads

A flat, non-empty root is confirmed by two separate reads: re-read the dirent, then re-read
the root (`crates/core/src/metadata/resolve.rs:935`). The argument for why two separate reads
are enough depends on that order: the root is read at read 1 and again at read 3, and since a
non-empty root's bytes never come back, it held the same root the whole time, including at
read 2, the dirent re-read. So the name bound that root at read 2. With the order swapped
(root re-read, then dirent re-read), the dirent read comes **after** the last root read, and
nothing pins what the id held at that moment.

The round-5 adversary ran that mutant (swap the two operands of the `&&` at `resolve.rs:935`)
and found it **survives all 37 server tests**. It is killed only by the seeded DST twin in
`crates/dst/tests/concurrency.rs`, at one seed, and that suite builds only under
`--cfg madsim`. `cargo mutants` would not have flagged the gap either: it does not generate
operand swaps, and `scripts/mutants-in-diff` passes no `--cfg madsim`. So the order was pinned
by one seed of one simulation and nothing else.

- **`arm_reissue_back_after_the_second_record_read`** (test `:1232`): two firings on the reads
  of `inode_key(N)` that follow a read of `bkt/a`'s dirent. Firing 1, before the first record
  read: unlink `bkt/a`, write `bkt/x` at N (`X`, `etag-x`). Firing 2, right **after** the second
  record read has read the store: unlink `bkt/x`, write a new `bkt/a` at N (`A2`, `etag-a2`).
  This is (E) with its second re-issue moved one read later.
- **`head_never_answers_for_the_other_object_when_the_name_comes_back_after_the_root_reread`**
  (test `:1245`) and
  **`streamed_get_never_serves_the_other_object_when_the_name_comes_back_after_the_root_reread`**
  (test `:1259`). Both assert the hook fired, and that any answer has the new `bkt/a`'s size and
  ETag together, never `bkt/x`'s (`assert_new_a_framing`, test `:1158`); the GET also drains
  the body and requires `A2`.

What each order does with this hook:

| Order | Sequence | Answer |
|---|---|---|
| Fix: dirent, then root | dirent read → root read (firing 1: answers `bkt/x`'s root) → dirent re-read: `bkt/a` unbound → restart → dirent read: unbound | `Ok(None)` (firing 2 never runs) |
| Mutant: root, then dirent | dirent read → root read (firing 1) → root re-read: `bkt/x`'s root, unchanged (firing 2 then binds new `bkt/a`) → dirent re-read: byte-equal | `bkt/x`'s size 20, `etag-x` |
| Base `870e2b8` | `committed_inode` reads dirent, then root (firing 1) | `bkt/x`'s record |

The legs do not call `assert_dirent_reads_back_byte_equal`: with the fix, firing 2 never runs,
so `bkt/a` stays unbound, and that is the point.

## Red → green

Runs: `timeout 1500 cargo test -p wyrd-server --test name_binding_across_id_reuse` in the
cycle worktree, and the full gate through the project wrapper (`engine/xtask.sh ci`, with
`PDCA_WORKTREE` = this worktree, under `timeout 3000`). `cargo xtask` has no subcommand for one
test file, so the focused runs are plain `cargo test` under `timeout`. I did not run
`engine/scripts/run-verify.sh`: it creates the shared `../wyrd-verify` worktree, outside the
roots I may write to. Check runs it.

- **Fix: 39 passed, 0 failed** (round 5: 37).
- **Base `870e2b8`, the 7 production files reverted** (`chunk_map.rs`, `inode.rs`, `ops.rs`,
  `resolve.rs`, `read.rs`, `write.rs`, `crates/server/src/lib.rs`, each written from
  `git show 870e2b8:<path>`), test kept: **33 failed, 6 passed.** No compile errors and no
  `fixture:` panics. The 6 that pass are exactly the controls: D′ ×2, G′, the (H) GET control,
  the (H′) PUT control, and the (H) PUT refusal control. Both new (E′) legs are among the 33.
  After the run each file was copied back from a saved copy and checked with `cmp`; the
  restored tree passes 39/39.
- **The swapped-order mutant** (`resolve.rs:935`: `pin.holds(store).await? &&
  store.get(&root_key)… == Some(&root)` → `store.get(&root_key)… == Some(&root) &&
  pin.holds(store).await?`): **2 failed, 37 passed.** The 2 are the new (E′) legs, both at
  `assert_new_a_framing`'s first line (test `:1159`, "bkt/x's size answered for bkt/a"). The 37
  passing confirms what the adversary reported: before this round no in-process test pinned
  the order. Restored from a saved copy, `cmp` clean.

## Refuting my own test (forced)

- **(a) Genuine red?** Yes. With the 7 production files reverted to `870e2b8` and the test
  kept, 33 of 39 fail, including both new legs, and the 6 that pass are exactly the controls.
  The new legs are also red on the one production change they exist to guard: the swapped
  re-read order at `resolve.rs:935` turns both red, at the "bkt/x's size answered for bkt/a"
  assertion.
- **(b) Production path?** Yes. The legs call `ObjectGateway::head_object` and
  `ObjectGateway::get_object_streaming` on a real `Gateway` over in-memory redb and the real
  `FsChunkStore`. HEAD reaches `resolve_named` through `resolve_named_record`
  (`crates/server/src/lib.rs:873`); the streamed GET through `resolve_named_chunk_map`
  (`lib.rs:684`). The wrapper only runs the hook and forwards to redb. The mutant was applied
  to production `resolve.rs`, not to any copy.
- **(c) Fixture includes the fault?** Yes. Firing 1 really unlinks `bkt/a` and writes `bkt/x`
  at N with `write_new_object` before the record read answers; every fixture commit must
  answer `Committed` or the leg panics with `fixture:`. On the base and under the mutant the
  answer is `bkt/x`'s, so the fault is reached and served, not curated out.

## Commit-readiness

- `cargo fmt --all -- --check`: clean.
- `cargo clippy -p wyrd-server --tests -- -D warnings`: clean.
- `typos` on the changed test: clean. `typos` is the brief's listed external dependency, and
  it is installed.
- **Full gate `cargo xtask ci`** (`engine/xtask.sh ci`) on the final tree: see "Full gate
  result" at the end of this file.

## Prior art (the T4 Contribution item), re-run this round

Checked in this worktree, which has the full history (1312 commits to `870e2b8`), and against
the live tracker with `gh` (read-only).

**Upstream since the base.** `getwyrd/wyrd` `main` is still `41ef9cf` (compare: 0 ahead, 0
behind), so nothing has merged on any affected path since the brief was written.

**Path-filtered history** (`git log 870e2b8 -- <path>`), all 13 affected paths. Unchanged
from round 5, because nothing has merged since:

| Path | Commits | Most recent |
|---|---|---|
| `crates/core/src/metadata/chunk_map.rs` | 1 | `298afbc` split of `metadata.rs` into modules |
| `crates/core/src/metadata/inode.rs` | 1 | `298afbc` (same split) |
| `crates/core/src/metadata/named_resolution.rs` | 0 | new file |
| `crates/core/src/metadata/ops.rs` | 5 | `3333bee` child-1 (#1245), `384a44a` NoSuchBucket, `72000a9` UploadPart |
| `crates/core/src/metadata/resolve.rs` | 2 | `938b4b3` delete/overwrite of segmented objects, `298afbc` |
| `crates/core/src/read.rs` | 25 | `a802225` move-not-copy (#686), `9470de5`, `99c7fcf` the shared resolver |
| `crates/core/src/write.rs` | 18 | `218dd48` DeleteBucket fence, `384a44a`, `6a85eaa` |
| `crates/core/tests/streamed_read_chunk_map_ownership.rs` | 1 | `a802225` (#686) |
| `crates/dst/tests/concurrency.rs` | 8 | `384a44a`, `722f523`, `b3ae23f` |
| `crates/server/src/lib.rs` | 45 | `3333bee` child-1, `c135fc1`, `6e45fc3` (S3 bucket work) |
| `crates/server/tests/name_binding_across_id_reuse.rs` | 0 | new file |
| `docs/design/architecture/06-runtime-view.md` | 51 | `218dd48`, `384a44a`, `07e20ca` |
| `docs/design/architecture/14-threat-model.md` | 8 | `218dd48`, `9ffd2e6`, `b28c457` |

No commit mentions inode reuse, a re-issued id, a dirent pin, name binding, #687 or #1246.
This patch keeps `a802225`'s move on the named path, binds `99c7fcf`'s restart to the name,
attributes `938b4b3`'s retirement refusals, and keeps the `BucketPin` the S3 bucket commits
added.

**Closed or rejected work.** `gh pr list -R getwyrd/wyrd --state all --search` for "inode
reuse", "name binding", "committed_inode", "dirent pin", "687", "reissued", "re-issued",
"read_path", "resolve_current_chunk_map" and "commit_overwrite": every hit is MERGED or OPEN.
None is a closed attempt at this fix. Relevant hits: #1250 (open, child-1, the base of this
worktree); #897 (#686) and #600 (HEAD), merged and kept; #930 (staged publication committer,
merged: the dirent-pinned model the brief cites, `staged_publication.rs:1062-1064`); #675 (the
shared resolver whose restart this patch binds to the name). The full list of closed-unmerged
PRs (`--state closed --search is:unmerged`) is 26 PRs: 23 dependency or CI bumps, #400 and
#336 (docs), and **#647** ("segmented chunk maps beyond one value", closed 2026-07-30 by the
maintainer as "needs to be made smaller"). #647 touched `read.rs` and `write.rs` but predates
the resolver and says nothing about name binding; it is not prior art for this fix.

**Related issues** (all OPEN): #687 (parent), #1244 (ListObjects, deferred here as the brief
directs, `// deferred: #1244`, `crates/server/src/lib.rs:1164`), #1245/#1247/#1248 (siblings),
and #1249 (allocator vs a retirement obligation inside its read-to-commit window, child-3's
follow-up; not this child's surface).

NEEDS-HUMAN external dependency: target merged history in the reviewer's checkout — the reviewer's copy of the target is one synthetic commit with no remote, so it cannot confirm prior art across the 13 affected paths (T4 Contribution, rounds 1–5); confirm the audit above (real history, 1312 commits, plus the live tracker) at sign-off.

The auto-iterate then mistook that reviewer NEEDS-HUMAN for build work and rebuilt twice
(rounds 5 and 6).

```toml
[[doctor.checks]]
id    = "target merged history in the reviewer's checkout"
cmd   = "test \"$(git -C ../wyrd rev-list --count HEAD)\" -gt 1 && git -C ../wyrd remote get-url origin >/dev/null"
hint  = "the reviewer needs the target's real history and an origin remote for the T4 prior-art audit; if this passes but the reviewer still reports one synthetic commit, the harness is building the reviewer's copy without history — an eduralph/pdca-harness issue, not a local install"
level = "WARN"
```

This row has a limit I should state: it checks the checkout the harness copies **from**,
which here has full history and a remote, so it passes. The one-commit snapshot is built by the
harness when it hands the reviewer its target, after any doctor check runs. No `pdca.toml` row
can see that copy. The real fix is upstream: keep history (or at least `git log` over the
affected paths) in the reviewer's target, or hand the reviewer the builder's audit.

## Not done (out of this brief's scope), for the human

Unchanged from round 5:

- **DELETE and CompleteMultipartUpload report a finding about the record at the name's id
  without checking the name.** Their commits pin the dirent, so neither can write over another
  object. But a decode error or a retirement refusal about a re-issued id can be reported under
  the old key. The docs say so (`14-threat-model.md:108`, `06-runtime-view.md:31`). **No
  tracking issue exists. I suggest opening one** (I did not, as it is tracker state), and then
  citing it in those two doc lines the way #1244 is cited. The round-5 adversary raised the
  same point.
- **Empty-object reads now cost a commit, and on the TiKV sim model concurrent readers of one
  empty object can make each other fail** (round-5 adversary: 18 of 5,120 reads answered
  `NameBindingUnstable` with no writer). That is the price of the atomic check for empty roots
  (`resolve.rs:932-933`, `NamePin::binds` at `:728`). The options touch the store interface, so
  it is a human call, held with the other deferred findings.
- The 6 deferred design findings in `deferred-findings.json` (flat reads under constant
  same-key overwrite, empty-object reads costing a commit, seeded DST scope, the
  DELETE/CompleteMultipartUpload gaps, and brief-level items).

## Existing intermittent hang in `request_capacity_planes.rs` (from round 5, still open)

Round 5 measured an existing deadlock in `crates/server/tests/request_capacity_planes.rs`: about
6% of runs hang, on the base as well as the patch (150-run loops: base 10 hangs, patched 8).
It makes `cargo xtask ci` hang until its outer timeout about once in 16 runs. The patch does not
touch that file. **I suggest opening an issue for it.**

## Size

`patch.diff` is 176,008 bytes against the brief's 60 KB aim (round 5: 173,809 bytes). It applies
cleanly to `870e2b8` (`git apply --cached --check` against a scratch index read from `870e2b8`). Production
code is unchanged from round 5 (about 51 KB). The growth this round is the (E′) helper and its
two legs, about 2 KB.

## Full gate result

`engine/xtask.sh ci` (`cargo xtask ci`, `PDCA_WORKTREE` = this worktree, under
`timeout 3000`) on the tree before one last comment-only edit (below): **exit 0, "xtask ci: all checks
passed"**, first run, no hang this time. It covered typos, `lint_docs` (OK), `render_site
--check` (link audit OK), the gitlink/unsafe/blackbox guards, `cargo fmt`, `cargo clippy`,
`cargo build`, `cargo test --workspace --exclude wyrd-dst` (this test file: "running 39 tests",
39 passed), `cargo-machete`, `cargo deny` (including the all-features advisories check), the
conformance vectors (5 valid + 6 invalid), the statics gate, the deploy guard, and the madsim
DST step (`tests/concurrency.rs`: 8 passed). The log has 257 `test result: ok` lines and no
`FAILED`.

Scratch: the saved file copies, the red-run and gate logs, and a scratch git index sit under
`$PDCA_SCRATCH/pdca-builder-1246-mutant`. I left them for the harness to reclaim, per the
harness's no-`rm` rule. The worktree keeps intent-to-add index entries for the two new files
(`git add -N`), as in earlier rounds, so `git diff` shows them.

**One edit after the gate.** After the gate finished I changed one doc-comment line in the new
helper (test `:1227`: "A flat root" → "A non-empty flat root", since an empty flat root is
confirmed by the atomic check, not two re-reads). No code changed. I re-ran `cargo fmt --check`,
`typos`, `cargo clippy -p wyrd-server --tests -D warnings` (clean) and the focused test file
(39/39) on the final tree, and regenerated `patch.diff`. I did not re-run the full gate for a
comment.
