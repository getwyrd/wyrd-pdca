# Build notes — issue #1246 (687.2), round 5: a resolved id is used only while its name binds it

Withheld from the reviewer. For the human at sign-off.

## Base

- Worktree base `870e2b8` ("pdca-integrate: issue_1245") = the brief's `41ef9cf` plus child-1
  (#1245), per `stack-base` (`pdca-integration/main-racccbbf1a3ff`, tip `870e2b836359…`).
  `patch.diff` is `git diff 870e2b8` of the final tree, new files included (`git add -N`). It
  applies cleanly to `870e2b8` (`git apply --cached --check` against a scratch index read from
  `870e2b8`). Every `path:line` below is on the patched tree.
- Started from round 4's patch (`iteration-v4/patch.diff`), applied unchanged. **This round
  changes no production logic.** Against round 4's patch, two files differ:
  - `crates/server/tests/name_binding_across_id_reuse.rs`: four new legs, two helpers, one
    import, and two module-header sentences.
  - `crates/core/src/metadata/chunk_map.rs:354-371`: the doc comment on
    `ChunkMapError::RootRecordUndecodable` only (see below). No code in that file changes.

  The other eleven files are byte-identical to round 4's.

## The round-4 carry-forward, item by item

| Finding (round 4) | What this round does |
|---|---|
| **Three new arms are untested; a mutant of each survives the full `wyrd-core` + `wyrd-server` suites** (`resolve.rs:928` → `Err(_) => return Ok(None)`; `resolve.rs:919` → raw `decode::<InodeRecord>`; `ops.rs:582` → `Ok(CommitOutcome::Conflict)`) | Four new control legs, exactly the shape the reviewer named: HEAD, streamed GET and whole-object GET over a bound `bkt/a` whose root is undecodable bytes, asserting the typed `RootRecordUndecodable`; and a PUT over a bound, unretirable segmented `bkt/a` with no change to the store, asserting the typed refusal and not `Conflict`. Each mutant now fails its own legs (numbers below). |
| **C4 Verification: frozen full CI timed out after 7200 s** | Not a patch defect: the frozen run stalled in tests that never touch the changed code (round 4's reviewer said the same). I ran the full gate here through the project wrapper on the final tree (result below). |
| **T4 Contribution: no merged-history / closed-work review across the affected paths** (the reviewer's clone had one synthetic commit and no remote) | Re-done path by path for all 13 affected files in this worktree, which has the full history (1312 commits to `870e2b8`). See "Prior art". |

The 7 deferred findings in `deferred-findings.json` are design calls held for the human (flat
reads under constant same-key overwrite, empty-object reads costing a commit, seeded DST scope,
the DELETE/CompleteMultipartUpload gaps, and brief-level items). This round does not touch
them.

## The new legs

All four sit in the "(H) control" section of the test, after the existing GET control.

- **`a_bound_root_that_will_not_decode`** (test `:1802`): the fixture. `World::flat()`, then one
  raw commit puts `UNDECODABLE` (`b"not an inode record"`, test `:1676`) at `inode_key(N)`.
  `bkt/a`'s dirent is untouched, so `bkt/a` still binds N. The hook is a no-op armed on the
  record read, only so each leg can assert its read went through the wrapper.
- **`assert_undecodable_root_reported`** (test `:1818`): the answer must be an error that
  downcasts to `ChunkMapError::RootRecordUndecodable` (test `:1828`). `Ok(None)` (not-found) and
  `Ok(Some(_))` (served) each panic with their own message. It also asserts a binding check was
  sent (`checks() >= 1`): with the fix, a decode error reaches the error arm (`resolve.rs:948-952`),
  which weighs it with `NamePin::binds` before reporting it.
- **`head_reports_a_root_its_name_binds_that_will_not_decode`** (test `:1844`),
  **`streamed_get_reports_…`** (`:1854`), **`whole_object_get_reports_…`** (`:1868`). HEAD reaches
  `resolve_named` through `resolve_named_record` (`lib.rs:873`). The streamed GET reaches it
  through `resolve_named_chunk_map` (`lib.rs:684`). The whole-object GET reaches it through
  `read::read_path` (`read.rs:619`).
- **`a_put_reports_a_refusal_to_retire_the_object_its_name_binds`** (test `:1882`):
  `World::segmented()` (group `NONCE_A`, its `seg:` rows present, no routing marker). The PUT of
  `bkt/a` reads `bkt/a`'s own record. `retirement::judge` refuses it with
  `SegmentedMapUnsupported` (`retirement.rs:266`). The binding check at `ops.rs:581` confirms the
  name bound that record, so `ops.rs:582` returns the refusal. The leg asserts the error
  downcasts to `ChunkMapError::SegmentedMapUnsupported` (test `:1900`), and that N's record is
  byte-identical to what it was before the PUT.

### Why the PUT control does not assert a binding check

My first version did assert `checks() >= 1`. On the base it then failed only on that line, not on
the behaviour: the base reports the same typed refusal and sends no check. A control should be
green on the base (the module header says so for every control), so I dropped that one line. The
leg still proves it reaches `ops.rs:582`: the M3 mutant of that line turns it red (below).

### The doc change in `chunk_map.rs`

`ChunkMapError::RootRecordUndecodable`'s doc said it covers "only the re-reads the resolver makes
underneath it" and that "the caller's own first decode of a root is its own to classify". Since
round 1, the name-addressed lookup decodes its first read of the root itself with
`decode_root_record` (`resolve.rs:919`), and no caller decodes that root first. The new legs pin
that typed first read, so the doc would now contradict a tested behaviour. The new text
(`chunk_map.rs:354-358`, `:368-370`) names the lookup by name as one more place the variant is
raised, and limits the "caller classifies its own first decode" clause to by-id callers. I
checked with `cargo doc -p wyrd-core` with `rustdoc::broken_intra_doc_links` as a warning: no
warning mentions the two new links (`resolve_named_chunk_map`, `resolve_named_record`). The
runtime doc (`06-runtime-view.md`, step 2) already says "every fault a resolve raises about an
object's own bytes is typed", so it needs no change.

## Red → green

Runs: `timeout 1500 cargo test -p wyrd-server --test name_binding_across_id_reuse` in the cycle
worktree, and the full gate through the project wrapper (`engine/xtask.sh ci` with
`PDCA_WORKTREE` set to this worktree). `cargo xtask` has no subcommand that runs one test file,
so the focused runs are plain `cargo test` under `timeout`. I did not run
`engine/scripts/run-verify.sh`: it checks out the shared `../wyrd-verify` worktree, which is
outside the roots I may write to. Check runs it.

- **Fix: 37 passed, 0 failed** (round 4: 33).
- **Base `870e2b8`, the 6 production files reverted (`inode.rs`, `ops.rs`, `resolve.rs`,
  `read.rs`, `write.rs`, `lib.rs`), final test kept: 32 failed, 5 passed.** No compile errors
  and no `fixture:` panics. The 5 that pass are the old controls: D′ ×2, G′, the (H) GET control,
  the (H′) PUT control.
  - The 3 new read legs **fail on the base**, for a real difference: the base's
    `committed_inode` → `read_inode` (`870e2b8:crates/core/src/read.rs:46-54`) decodes the root
    raw, so HEAD and both GETs answer the decoder's untyped error. Message, all three: "bkt/a's
    own record will not decode: the error must be typed as that root's fault, not expected
    ident at line 1 column 2". The module header now says so.
  - The new PUT control **passes on the base** (after dropping the check assertion, above): the
    base also reports the typed refusal. Its job is to catch the M3 mutant, not to be red on
    the base.
- **The reviewer's three mutants, applied one at a time to the fix:**

  | Mutant | Round 4 | Round 5: failing tests |
  |---|---|---|
  | M1 `resolve.rs:928` `Err(err) => Err(err.into())` → `Err(_) => return Ok(None)` | survived | **3**: HEAD, streamed and whole-object undecodable legs, each "bkt/a is bound and its record will not decode: report it, never not-found" |
  | M2 `resolve.rs:919` `decode_root_record(&root)` → `decode::<InodeRecord>(&root)` | survived | **3**: the same three legs, each "must be typed as that root's fault, not expected ident at line 1 column 2" |
  | M3 `ops.rs:582` `Err(refusal)` → `Ok(CommitOutcome::Conflict)` (with `refusal` renamed `_refusal` at `:580`, since the build denies unused variables) | survived | **1**: the PUT control, "the PUT must report that refusal, not put rejected: a concurrent writer won the commit" |

  Each mutated file was copied back from a saved copy and checked with `cmp` before the next
  run. M1 and M2 ran before I dropped the PUT leg's check assertion; that edit touches only the
  PUT leg. M3 failed on the downcast assertion, which comes before the dropped line, so the
  edit does not change that result. I re-ran M3 against the final test anyway, after the gate:
  1 failed (the PUT control, at the downcast assertion, test `:1897`), 36 passed; restored,
  `cmp` clean, 37/37 again.

## Refuting my own test (forced)

- **(a) Genuine red?** Yes. With the 6 production files reverted to `870e2b8` (test kept),
  32 of 37 fail, and the 5 that pass are exactly the old controls. The three new read legs are
  among the 32, failing on the untyped decode error. The new PUT leg is a control and is green on
  the base by design. What binds it is the M3 mutant: with `ops.rs:582` answering `Conflict`, it
  goes red. M1 and M2 likewise turn the three read legs red. After every revert or mutant the
  files were copied back and checked with `cmp`; the final tree passes 37/37.
- **(b) Production path?** Yes. The legs call `ObjectGateway::head_object`,
  `ObjectGateway::get_object_streaming`, `Gateway::get_object` and `Gateway::put_object` over
  real redb (in memory) and the real `FsChunkStore`. The wrapper's hook here is a no-op; the
  wrapper only counts the reads and checks it passes to redb. The mutants prove the legs run the
  lines in question: each of `resolve.rs:919`, `resolve.rs:928` and `ops.rs:582` was changed in
  production code, and the matching legs went red.
- **(c) Fixture includes the fault?** Yes. The undecodable root is really committed at
  `inode_key(N)` while `bkt/a`'s dirent still names N, and the hook firing shows the lookup read
  it. The PUT's segmented `bkt/a` really has no routing marker, so the real
  `retirement::judge` refuses it; the leg also checks nothing was written to N.

## Commit-readiness

- `cargo fmt --all -- --check`: clean.
- `cargo clippy -p wyrd-server -p wyrd-core --all-targets -- -D warnings`: clean.
- `typos` on the two changed files: clean. `typos` is the brief's listed external dependency,
  and it is installed.
- **Full gate `cargo xtask ci`** (`engine/xtask.sh ci`, `PDCA_WORKTREE` = this worktree) on the
  final tree: **exit 0, "xtask ci: all checks passed"**, on the second run (the first hung in
  `request_capacity_planes.rs`; see the section above). That run covered typos, `lint_docs`
  (OK), `render_site --check` (link audit OK), the gitlink/unsafe/blackbox guards, `cargo fmt`,
  `cargo clippy`, `cargo build`, `cargo test --workspace --exclude wyrd-dst` (this test 37/37;
  `request_capacity_planes` 7/7), `cargo-machete`, `cargo deny` (including the all-features
  advisories check), conformance vectors, the statics gate, the deploy guard, and the madsim
  DST step (`cargo clippy` and `cargo test -p wyrd-dst --cfg madsim`; `concurrency` 8/8). Across
  every test step the log has 257 `test result: ok` lines and no `FAILED`. Every source edit
  was made before that run started.

## Why the full gate times out: an existing deadlock in `request_capacity_planes.rs`

My first full-gate run this round hung, in the same file round 4's frozen C4 run hung in
(`crates/server/tests/request_capacity_planes.rs`). The test process used **zero CPU** for
10 minutes; every thread was parked on a futex, and its loopback sockets were idle with empty
queues. Five tests were stuck. Three of them (`the_capacity_plane_reports_a_forced_load_shed`,
`…_a_request_cut_by_the_request_timeout`, `…_admission_and_the_in_flight_gauge_returns_to_zero`)
only talk gRPC to a D server over `FsChunkStore`; they never reach the metadata store or any
code this patch changes. They also sit inside 5-second `tokio::time::timeout` guards
(`request_capacity_planes.rs:977`, `:1026`) that never fired. The patch does not touch that file.

To settle whether the patch causes it, I ran the compiled test binary alone in a loop, 150 runs
each, 20 s timeout per run:

| Build | Passed | Hung | Failed |
|---|---|---|---|
| Patched (the gate's binary) | 142 | **8** | 0 |
| Base `870e2b8` (6 production files and `chunk_map.rs` reverted, test binary rebuilt, then files restored and checked with `cmp`) | 140 | **10** | 0 |

Every hung run, on both builds, has the same shape: exactly 2 tests finish, then the other 5
freeze together. So this is an **existing intermittent deadlock, about 6% per run, present on
the base**. My guess is a lock held across tests in the shared telemetry exporter, since three
of the frozen tests share nothing with the gateway, but I did not prove that (`ptrace_scope=1`
blocks attaching a debugger). It is out of this brief's scope. **I suggest opening an issue for
it**: it makes `cargo xtask ci` hang until its outer timeout about once in 16 runs. The frozen
C4 logs fit: round 1's run stopped in this same file (`iteration-v1/gate-logs/C4-ci.log`, 5
tests frozen). Round 4's stopped in `crates/custodian/tests/custodian_day_one.rs` with 13 tests
frozen at once, several of them telemetry tests (`a_raised_log_level_does_not_starve_the_durability_metrics`,
`the_data_loss_audit_line_reaches_the_log_sink_naming_the_chunk`): the same shape, though I did
not loop that file. Round 2's run passed ("xtask ci: all checks passed").

I stopped my own hung gate run (its process ids only) and ran the gate again (result under
"Commit-readiness").

## Prior art (the T4 Contribution item)

Checked in this worktree, which has the full history (1312 commits to `870e2b8`).

Path-filtered history (`git log 870e2b8 -- <path>`) for all 13 affected paths:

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

No commit on these paths, or anywhere in history, mentions inode reuse, a re-issued id, a dirent
pin, name binding, #687 or #1246 (`git log 870e2b8 -i -E --grep=…`: no hits). This patch keeps
`a802225`'s move on the named path, binds `99c7fcf`'s restart to the name, attributes
`938b4b3`'s retirement refusals, and keeps the `BucketPin` the S3 bucket commits added.

Closed or rejected work: `gh pr list -R getwyrd/wyrd --state all --search` for "inode reuse",
"name binding", "committed_inode", "dirent pin" and "687". No closed or rejected attempt at this
fix. Hits: #1250 (open, child-1, the base of this worktree); #897 (#686) and #600 (HEAD), both
merged and kept; #930 (staged publication committer, merged: the dirent-pinned model the brief
cites, `staged_publication.rs:1062-1064`); the rest are unrelated. #1244 (ListObjects) is open
and deferred here as the brief directs (`// deferred: #1244`, `lib.rs:1164`).

## Not done (out of this brief's scope), for the human

Unchanged from round 4:

- **DELETE and CompleteMultipartUpload report a finding about the record at the name's id
  without checking the name.** Their commits pin the dirent, so neither can write over another
  object. But a decode error or a retirement refusal about a re-issued id can be reported under
  the old key. The docs say so (`14-threat-model.md:108`, `06-runtime-view.md:31`). **No
  tracking issue exists. I suggest opening one** (I did not, as it is tracker state), and then
  citing it in those two doc lines the way #1244 is cited.
- The 7 deferred design findings in `deferred-findings.json`.

## Size

`patch.diff` is 173,809 bytes against the brief's 60 KB aim (round 4: 166,921). Production code
is unchanged at about 51 KB, plus the 14-line doc-comment change in `chunk_map.rs`. The growth
this round is the four new legs and their two helpers in the server test.
