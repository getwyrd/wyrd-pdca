# Build notes — issue #1246 (687.2), round 4: a resolved id is used only while its name binds it

Withheld from the reviewer. For the human at sign-off.

## Base

- Worktree base `870e2b8` ("pdca-integrate: issue_1245") = the brief's `41ef9cf` plus child-1
  (#1245), per `stack-base` (`pdca-integration/main-racccbbf1a3ff`, tip `870e2b836359…`).
  `patch.diff` is `git diff 870e2b8` of the final tree, new files included (`git add -N`). It
  applies cleanly to `870e2b8` (`git apply --cached --check` against a scratch index read from
  `870e2b8`). Every `path:line` below is on the patched tree.
- Started from round 3's patch (`iteration-v3/patch.diff`), applied unchanged. **This round
  changes no production code.** Per file, against round 3's patch: only
  `crates/server/tests/name_binding_across_id_reuse.rs` and one table cell in
  `docs/design/architecture/14-threat-model.md:155` differ. The other ten files are
  byte-identical (`inode.rs`, `named_resolution.rs`, `ops.rs`, `resolve.rs`, `read.rs`,
  `write.rs`, `lib.rs`, the ownership test, the DST test, the runtime-view doc).

## The round-3 carry-forward, item by item

| Finding (round 3) | What this round does | Where |
|---|---|---|
| **Two "name comes back" error cases were covered only by accident.** With the GET's error-arm check (`resolve.rs:949`) or the PUT's refusal-arm check (`ops.rs:581`) weakened to `holds` (dirent bytes alone), only the (I) check-failure legs failed, and only because the weakened code never sends the commit the wrapper fails. | Three new legs of exactly the shape the reviewer named: `bkt/a`'s id re-issued to `bkt/x` before the record read, then `bkt/x` removed and a new `bkt/a` bound at N after it, so the dirent reads back byte-equal when the check runs. Two GET legs (streamed, whole-object) and one PUT leg. Each mutant is now caught by its own property legs, not only by the (I) leg. Numbers below. | test `:1475`, `:1502`, `:1704` |
| **T4 Contribution: no merged-history / closed-work review** (the reviewer's clone had one synthetic commit and no remote) | Not a patch defect: the reviewer's environment had no history. This worktree has the full history (1312 commits to `870e2b8`). Re-checked below ("Prior art"). | — |

## The new legs

### GET: (H) recreated, streamed and whole-object

Fixture (`arm_error_about_x_then_a_comes_back`, test `:1440`). Two firings of the hook on
reads of `inode_key(N)` after the dirent read:

1. On `bkt/a`'s record read, before it answers: one raw batch deletes `bkt/a`, puts a
   **damaged** segmented `bkt/x` root at N (group `NONCE_X`, no `seg:` rows) and binds
   `bkt/x → N` (`delete_a_and_reissue_to_damaged_segmented_x`, the existing (H) fixture). The
   read answers `bkt/x`'s root.
2. The lookup then reads `NONCE_X`'s empty range, and the resolver re-reads N's root to judge
   the anomaly (`root_dropped`, `resolve.rs:135`). The second firing lets that read answer
   `bkt/x`'s root (so the resolve raises `bkt/x`'s own `SegmentAbsent`), and right **after**
   it removes `bkt/x` and writes `bkt/a` at N again (`remove_x_and_bind_a_again`, test
   `:1587`; bytes `A2`, ETag `etag-a2`).

When the lookup weighs the error, `bkt/a`'s dirent is byte-equal to the one it read, but N holds
new-`a`'s record, not the `bkt/x` root the error was raised on. Placing the swap after the
second read (not in the first firing's `after`) matters. If N already held new-`a`'s flat
record at the anomaly re-read, the resolver would decide "superseded" and restart without any
error, and the error arm would never run.

Accepted outcomes: new-`a` (bytes `A2` with new-`a`'s size and ETag together), or not-found.
Any error fails the leg.

Evidence the leg ran the path (`assert_error_about_x_weighed_with_a_bound_again`, test `:1454`),
checked after the answer so the base's red names the real defect:

- both firings ran (`fired() >= 2`);
- after `NONCE_X`'s range read, a read of N answered a root naming `NONCE_X`
  (`root_read_after_range`, test `:986`). The resolver therefore judged the anomaly on `bkt/x`'s
  root and raised `bkt/x`'s fault, not "superseded";
- a binding check was sent (`checks() >= 1`; new wrapper counter, test `:189`, `:288`). With
  the fix, a non-empty flat answer is confirmed by reads, not a commit, so the only check this
  leg can send is the error arm's (`resolve.rs:949`);
- `bkt/a`'s dirent reads back byte-equal.

### PUT: (H) recreated

`a_put_never_reports_a_refusal_about_the_other_object_when_the_name_comes_back` (test `:1704`).
It reuses the round-3 helper `put_over_a_finding_the_name_never_bound`. Before the PUT's record
read answers, `bkt/a` is deleted and N re-issued to a segmented `bkt/x` **with** rows and no
routing marker (`delete_a_and_reissue_to_segmented_x`). After the read, `remove_x_and_bind_a_again`.
The overwrite judges the record it read (`bkt/x`'s) and refuses it with
`SegmentedMapUnsupported` (`retirement.rs:266`). That refusal is judged on the in-memory record
and reads N no more. The PUT must answer `GatewayError::Conflict` and leave new-`a`'s record at
N as written.

The helper now also asserts `checks() >= 1`. This holds for all three recreated PUT legs (the
round-3 missing-record and undecodable-record legs too). With the fix, the PUT's record path
sends no check, so a check proves that the finding or refusal arm ran (`NamePin::prior` or
`ops.rs:581`).

### Other test changes

- `Hooked` counts every binding check it is sent (`checks`), run or failed. `checks_failed`
  is unchanged.
- `assert_superseded_decision_seen` now calls the shared `root_read_after_range`. Its meaning
  is the same: it still fails when `NONCE_A`'s range was never read.
- The round-3 undecodable leg uses `remove_x_and_bind_a_again`. It is the same two steps it
  wrote inline before.
- Module header: the (H) bullet names the recreated legs.

## Red → green

Runs: `timeout 1500 cargo test -p wyrd-server --test name_binding_across_id_reuse` in the cycle
worktree, and the full gate through the project runner (`engine/xtask.sh ci`). I did not run
`engine/scripts/run-verify.sh` myself: it checks out the shared `../wyrd-verify` worktree,
which is outside the roots I may write to. Check runs it.

- **Fix: 33 passed, 0 failed** (round 3: 30).
- **Base `870e2b8`, the 6 production files reverted, final test kept: 28 failed, 5 passed.**
  The 5 that pass are exactly the controls (D′ ×2, G′, the (H) control, the (H′) control).
  There were no compile errors and no `fixture:` panics. The three new legs fail on the base
  for the real defect:
  - streamed GET, `:1483`: "must answer for bkt/a, never fail with the error about bkt/x's
    damaged root: `seg:bbbb…:1:000000` is absent while the root still names this generation";
  - whole-object GET, `:1510`: same, `seg:bbbb…` absent;
  - PUT, `:1639`: "must lose as a Conflict, not report it under bkt/a:
    commit_chunk_map_superseding_leased met a segmented chunk map, which this build cannot yet
    resolve" (left `None`, right `Some(Conflict)`).
- **The reviewer's two mutants, applied to the fix:**

  | Mutant | Round 3: failing tests | Round 4: failing tests |
  |---|---|---|
  | M-GET: `resolve.rs:949` `pin.binds(store, Some(&root))` → `pin.holds(store)` | 1: the (I) check-failure leg only | **3**: the (I) leg, plus both new GET legs, each reporting `seg:bbbb…` (bkt/x's group) under `bkt/a` |
  | M-PUT: `ops.rs:581` `name.binds(store, Some(&encode(prior)))` → `name.holds(store)` | 1: the (I) check-failure leg only | **2**: the (I) leg, plus the new PUT leg, reporting `SegmentedMapUnsupported` about `bkt/x` under `bkt/a` |

  Each mutated file was restored from a saved copy and checked with `cmp` before the next run.

## Refuting my own test (forced)

- **(a) Genuine red?** Yes. With the 6 production files reverted to `870e2b8` (test kept),
  28 of 33 fail, and the 5 that pass are exactly the controls. The 3 new legs fail with the
  messages quoted above. The two dirent-only mutants of the fix each turn the new legs red
  (table above). After each revert the files were copied back and checked with `cmp`. The
  final tree passes 33/33, inside the full gate too.
- **(b) Production path?** Yes. The new legs call `ObjectGateway::get_object_streaming`,
  `Gateway::get_object` and `Gateway::put_object` over real redb (in memory) and the real
  `FsChunkStore`. The wrapper only runs fixture steps on the inner store around one armed read,
  and counts the check commits it passes to redb. It does not answer for the store. The GETs
  reach `resolve_named` (`resolve.rs:949`) through `resolve_named_chunk_map` (`lib.rs:684`,
  `read.rs:619`). The PUT reaches `commit_named_chunk_map_superseding_leased` (`ops.rs:581`)
  through `commit_written` (`lib.rs:375-395`).
- **(c) Fixture includes the fault?** Yes. The id really is re-issued: a damaged (GET) or
  unretirable (PUT) segmented `bkt/x` is committed at N, and the read answers it. `bkt/a` is
  then really bound again (`write_new_object` at N). Each leg checks this: the dirent reads
  back byte-equal; for the PUT, N holds new-`a`'s record; for the GETs, the resolver judged
  `bkt/x`'s root after its range read. Each leg also checks that a binding check was sent and
  that the hook fired.

## Commit-readiness

- `cargo fmt --all -- --check`: clean.
- `cargo clippy -p wyrd-server --all-targets -- -D warnings`: clean.
- `typos` over the tree: clean. It is the brief's listed external dependency, and it is
  present.
- **Full gate `cargo xtask ci`** (`engine/xtask.sh ci` with `PDCA_WORKTREE` set to this
  worktree), on the final code: **exit 0, "xtask ci: all checks passed"**. This test ran 33/33
  inside it, and `wyrd-dst` `concurrency` 8/8 (madsim). The gate's doc steps (typos,
  `lint_docs.py`, `render_site.py --check`) ran before my one-cell edit to `14-threat-model.md`.
  I re-ran those three by hand afterwards with the gate's own commands: typos clean,
  `lint_docs: OK`, `render_site: link audit OK`. No other gate step reads that file.

## Prior art (the T4 Contribution item)

Carried over from round 3 and re-checked in this worktree, which has the full history (1312
commits to `870e2b8`):

- Merged history on the touched paths (`git log 870e2b8 -- resolve.rs read.rs lib.rs ops.rs`):
  `a802225` "core: move, don't copy, the chunk list on every streamed GET" (#686, PR #897). This
  patch keeps that move on the named path and pins it with the unit test in
  `named_resolution.rs`. `99c7fcf` "Add a shared resolver so segmented objects can be read":
  the restart this patch binds to the name. `938b4b3` (delete and overwrite of segmented
  objects): the retirement refusals the PUT now attributes. The newest commits on these paths
  are the S3 bucket work (`263dbf0` … `c135fc1`, the `BucketPin` this patch's PUT keeps
  requiring) and `3333bee` (child-1, #1245): the base of this worktree.
- Closed or rejected work (round 3's `gh search prs` for "inode id reuse", "dirent pin
  overwrite", "committed_inode", "re-issued inode"; `gh pr list` searching 687): no earlier
  attempt at name binding was found. #600 (HEAD) and #897 (#686) are merged and kept. #1244
  (ListObjects) is open and deferred here as the brief directs (`// deferred: #1244`).

## Not done (out of this brief's scope), for the human

Unchanged from round 3:

- **DELETE and CompleteMultipartUpload report a finding about the record at the name's id
  without checking the name.** Their commits pin the dirent, so neither can write over another
  object. But a decode error or a retirement refusal about a re-issued id can be reported under
  the old key. The docs say so (`14-threat-model.md:108`, `06-runtime-view.md:31`). A fix would
  reuse `NamePin::prior` / `binds`. For multipart it also needs a retry inside `read_target`,
  which sits in the publication-round state machine. I estimate about 40 lines plus multipart
  fixtures. **No tracking issue exists. I suggest opening one** (I did not, as it is tracker
  state).
- Deferred findings still held for the human, not changed: flat GET/HEAD under constant
  overwrite of the same key can end in `NameBindingUnstable` where the base served; that error
  maps to S3 500 (`crates/gateway-s3/src/error.rs:335-339`); an empty object's GET/HEAD costs one
  check-only commit.

## Size

`patch.diff` is about 167 KB against the brief's 60 KB aim (round 3: 160 KB). Production code
is unchanged at about 51 KB. The growth this round is the three new legs, their two fixture
helpers, the check counter and the evidence helper: about 6.4 KB, all in the server test.
