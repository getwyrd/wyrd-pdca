# Build notes — issue #1246 (687.2), round 3: a resolved id is used only while its name binds it

Withheld from the reviewer. For the human at sign-off.

## Base

- Worktree base `870e2b8` ("pdca-integrate: issue_1245") = the brief's `41ef9cf` plus child-1
  (#1245), per `stack-base` (`pdca-integration/main-racccbbf1a3ff`, tip `870e2b836359…`).
  `patch.diff` is `git diff 870e2b8` of the final tree, new files included. It applies cleanly
  to `870e2b8` (checked with `git apply --cached --check` against a scratch index). Every
  `path:line` below is on the patched tree.
- Started from round 2's patch (`iteration-v2/patch.diff`) and changed it for the round-2
  carry-forward. The structure stays the same: one core lookup (`resolve_named`), the named PUT
  commit, the gateway call sites, and the seeded DST race. Only what the findings asked for
  changed. It is listed below.

## The round-2 carry-forward, item by item

| Finding (round 2) | What this round does | Where |
|---|---|---|
| **A failed binding check released the unconfirmed error** (security review; C5) | The read lookup and the named overwrite now return the check's own error (`?`) when `NamePin::binds` fails. They never return the error or refusal the check was asked to confirm. Round 2 returned the record's error on `Err(_)`. | `crates/core/src/metadata/resolve.rs:949`, `crates/core/src/metadata/ops.rs:581` |
| **The PUT judged "no record" / "undecodable record" by the dirent alone** (T4 ×3, code review, security review, C5) | New `NamePin::prior` reads the id's raw bytes. A record that decodes is returned as before, and the commit pins it. When there is no record, or the bytes won't decode, one check-only commit asks whether the name's dirent held the bytes the pin read **and** the id held exactly those raw bytes (or `require_absent`), at one instant. Confirmed: no record gives `NamedPrior::Dangling` (gateway `DanglingDirent`), undecodable gives its decode error. Not confirmed: `NamedPrior::Moved` (gateway `Conflict`). The check fails: its own error. `binds` now takes `Option<&Bytes>` so it can state absence. The gateway PUT uses `prior` and no longer calls `holds`. | `resolve.rs:728` (`binds`), `:749` (`prior`), `:770` (`NamedPrior`); `crates/server/src/lib.rs:380-395` |
| **The #686 ownership guard watched a copy of the production closure** (adversary) | `resolve_named_chunk_map` is now a one-line call to `resolve_named_chunk_map_noting(…, \|_\| {})`. `resolve_named` takes a `decoded` observer, called right after `decode_root_record` and before `serve`. The unit test calls `resolve_named_chunk_map_noting`, which is the same function production runs, and notes the pointers at the decode. I checked both copies the reviewer named: `serve(record.clone(), …)` in `resolve_named` and `record.clone()` inside the `_noting` closure. **Both now turn the test red** (assert at `named_resolution.rs:65`). Round 2's test missed both. I used no `thread_local!`/`static` hook, because the ADR-0035 statics gate scans `crates/*/src` for `thread_local!` (`xtask/src/main.rs:1256`). | `resolve.rs:878-891`, `:899-905`, `:922`; `crates/core/src/metadata/named_resolution.rs:54` |
| **Threat-model row claimed more than the code does** (adversary: CompleteMultipartUpload) | Row narrowed to what is covered (GET, HEAD, PUT). It now lists what is not covered: the object listing (#1244), **and DELETE and CompleteMultipartUpload**. Both pin the dirent in their commits but report a missing, undecodable or unretirable record at the id without checking the name (`metadata::unlink`, `ops.rs:162-215`; `complete.rs` `read_target`, `:1961-1993`). I found DELETE while checking the reviewer's claim. Same narrowing in the runtime-view paragraph. Fixing either is outside this brief's scope (see "Not done"). | `docs/design/architecture/14-threat-model.md:108`, `:155`; `docs/design/architecture/06-runtime-view.md:31` |
| **`superseding_leased` had one caller** (code review, optional) | Inlined into `commit_chunk_map_superseding_leased`. `superseding_leased_batch`'s doc now says what `pins` carries. | `ops.rs:502-531`, `:590-597` |
| **T4 Contribution: no merged-history / closed-work review** (the reviewer's clone had one synthetic commit and no remote) | Done here, below ("Prior art"). This is a gap in the reviewer's environment, not in the patch. The harness may want to give the reviewer real history. | — |

Also changed, so the DST keeps meaning what it meant:

- The DST overwriter mirrors the gateway PUT, so it now uses `name.prior` too: `Record` →
  commit, `Moved` → counted as lost, `Dangling` → panic, since `unlink` and `commit_create`
  write name and record together (`crates/dst/tests/concurrency.rs:642`).
- The overwriter's `Jittered` wrapper now gets a throwaway tally (`concurrency.rs:709`). Its
  new absence checks would otherwise count toward `atomic_confirms`. That counter is the
  readers' evidence that they met an empty `x`, so counting the overwriter's checks would weaken
  the M1 coverage assertion from round 2.

## Design of the error path (why `prior` and `Option` in `binds`)

The reviewers asked to "preserve the raw inode observation (bytes or absence) and validate it
atomically with the name". `binds` already did that for bytes. A `None` arm (`require_absent`)
covers absence with the same one commit and no new API on the store trait. `prior` puts the
"read, decode, attribute" step in core, next to the pin, so the gateway and the DST overwriter
share it rather than each writing it again. Cost: the check-only commit runs **only** on the
PUT's error paths (no record, undecodable). The normal overwrite path still reads once and
commits once.

Rejected: a new error type for "check failed". The check's error is already neutral (it is the
store's own commit error, which names no object), and wrapping it adds a type the gateway would
have to map. `CommitUnknownResult` from the check passes through unchanged and is never turned
into `Conflict` (rubric: *Transactions*).

## The tests

### `crates/server/tests/name_binding_across_id_reuse.rs` (the brief's test; copy in this bundle)

30 tests (round 2: 23). In-process: redb in memory, `FsChunkStore` in a tempdir,
`MemCoordination`, Tokio. New this round:

- The wrapper can **fail binding checks**. `Hooked::fail_checks` (`:180`) makes `commit` answer
  `Err(CheckFailed)` for any batch with preconditions and no puts or deletes (`:274-284`).
  `CheckFailed` (`:146`) names no object.
- Fixture helpers: `bind_at_n` (`:483`), write at the freed id without an unlink; `raw`
  (`:528`), a raw batch as a step; `seq` (`:615`), steps in order. `reissue` is now
  `seq([unlink, bind_at_n])`, with the same behaviour as before.

| New leg | Line | Fix | Base | Round 2 |
|---|---|---|---|---|
| (H′) recreated over **no record**: unlink `bkt/a` before the PUT's record read; write `bkt/a` (A2) at N again after it, so the dirent reads back byte-equal | `:1532` | `Conflict` | red: `DanglingDirent` | red: `DanglingDirent` |
| (H′) recreated over an **undecodable record**: a raw batch binds `bkt/x` → N holding garbage, then removes it and writes `bkt/a` back | `:1548` | `Conflict` | red: decode error | red: decode error (`expected ident…`) |
| (H′) **control**: a missing, then undecodable, record the name *does* bind | `:1580` | `DanglingDirent`; a non-`GatewayError` decode error | green | green |
| (H) **control**: a segmented `bkt/a` with its own `seg:` rows removed | `:1626` | an error naming `NONCE_A` (not not-found) | green | green |
| (I) streamed GET, damaged `bkt/x` at N, check fails | `:1682` | `CheckFailed` | red: `seg:bbbb…` error about `bkt/x` | red: same |
| (I) PUT, unretirable segmented `bkt/x` at N, check fails | `:1701` | `CheckFailed`; `bkt/x` untouched | red: `SegmentedMapUnsupported` refusal about `bkt/x` | red: same |
| (I) PUT, record unlinked before the read, check fails | `:1730` | `CheckFailed` | red: `DanglingDirent` | red: `Conflict` (round 2 checked by a dirent read, so no check ran) |

The two controls are there so that a fix answering every finding with `Conflict`, or every
resolve error with not-found, fails.

Each (I) leg asserts the answer first (no `NONCE_X` in it, downcasts to `CheckFailed`), then
that a check was reached. On the base, the red therefore names the real defect, not "no check
ran".

### Ownership unit test: `crates/core/src/metadata/named_resolution.rs`

Runs `resolve_named_chunk_map_noting` (the function `resolve_named_chunk_map` is) with an
observer that records the decoded record's outer `Vec` pointer and first placement pointer.
The test asserts the answer carries those same pointers. Mutation results are in the
refutation section.

### Seeded DST: `crates/dst/tests/concurrency.rs`

Same race as round 2 (details in `iteration-v2/build-notes.md`). Measured totals over the 32
seeds on simulated TiKV, final tree:

- named: **0 foreign answers, 0 foreign overwrites**, 578 served, 4306 not-found, 0 unstable,
  165 overwrites committed, 131 lost, 63 readers' atomic confirmations;
- by id (the pre-#1246 composition): **188 foreign answers, 14 overwrites landed on `x`**.

I got these with a temporary `eprintln!` that I removed afterwards (the file was restored from a
saved copy and checked with `cmp`).

## Red → green

Runs used `timeout 1500 cargo test -p wyrd-server --test name_binding_across_id_reuse` in the
cycle worktree. I did not run `engine/scripts/run-verify.sh` (the bundle runner) myself: it
checks out the shared `../wyrd-verify` worktree, which is outside the roots I may write to, and
Check runs it.

- **Base `870e2b8`, production reverted (6 files), final test kept: 25 failed, 5 passed.** The 5
  are exactly the controls (D′ ×2, G′, the (H) control, the (H′) control). Each failure is an
  assertion showing `bkt/x`'s data or error under `bkt/a`, or `DanglingDirent` / a decode error
  where `Conflict` belongs. There were 0 `fixture:` panics and no compile errors.
- **Round 2's production code (`iteration-v2/patch.diff`, production files only), final test:
  5 failed, 25 passed.** The 5 are exactly the new non-control legs: both (H′)-recreated legs
  and all three (I) legs. So the new legs catch what round 2 missed.
- **Fix: 30 passed.** Core unit test 1/1, ownership integration test 4/4, DST `concurrency` 8/8
  (madsim, `MADSIM_TEST_NUM=50`).

## Refuting my own test (forced)

- **(a) Genuine red?** Yes. With the 6 production files reverted to `870e2b8` (test kept): 25
  red, and only the 5 controls green. With round 2's production code: the 5 new legs red. After
  each revert I restored the tree with `git apply` of the saved diff and checked that
  `git diff 870e2b8 | md5sum` equals `patch.diff`'s md5 (`6c544bf5…`). The test then passed
  30/30 again. Targeted mutations:

  | Mutation | Result |
  |---|---|
  | `serve(record.clone(), …)` in `resolve_named` (the adversary's probe) | ownership unit test red |
  | `record.clone()` in `resolve_named_chunk_map_noting`'s closure | ownership unit test red |
  | Round 2's error arms (report the record's error when the check fails; PUT judges by dirent alone) | (I) ×3 and (H′)-recreated ×2 red |
  | Round 2's M1–M7 (unchanged code paths) | as recorded in `iteration-v2/build-notes.md`; those paths are unchanged |

- **(b) Production path?** Yes. The server test drives `Gateway::put_object`,
  `ObjectGateway::get_object_streaming` and the other verbs over real redb and the real
  filesystem chunk store. The wrapper only runs fixture steps on the inner store before an
  armed read answers, or refuses check-only commits when told to. Everything else goes to redb.
  The unit test runs `resolve_named_chunk_map_noting`, which production calls through
  `resolve_named_chunk_map`. The DST overwriter calls `NamePin::prior` and
  `commit_named_overwrite`, as the gateway does.
- **(c) Fixture includes the fault?** Yes. Each new leg really deletes `bkt/a` and puts a real
  finding at N (nothing, garbage bytes, a segmented `bkt/x`). The recreated legs assert that
  `bkt/a`'s dirent reads back byte-equal, which is what defeats a dirent-only check. The (I)
  legs assert that a check was actually refused (`checks_failed() >= 1`). Each leg asserts its
  hook fired.

## Commit-readiness

- `cargo fmt --all`: it reflowed my edits; the gate's `cargo fmt --all -- --check` passes.
- `cargo clippy --workspace --exclude wyrd-dst --all-targets` and
  `RUSTFLAGS="--cfg madsim" cargo clippy -p wyrd-dst --all-targets`: clean.
- `typos` 1.48.0 over every changed file: clean. This is the brief's listed external
  dependency, and it is present.
- `cargo doc -p wyrd-core --no-deps`: the same 23 warnings as round 2, all on base text (for
  example `ops.rs:466`, `:745`, `:764`; `write.rs:410`, `:652`). None are on a line this patch
  adds.
- **Full gate `cargo xtask ci`** (via `engine/xtask.sh ci` with `PDCA_WORKTREE` set to this
  worktree), on the final tree: **exit 0, "xtask ci: all checks passed"**. It ran typos,
  `lint_docs`, `render_site --check`, the gitlink, unsafe and blackbox guards, fmt, workspace
  clippy, build, `cargo test --workspace --exclude wyrd-dst` (this test 30/30), cargo-machete,
  the three `cargo deny` checks, conformance vectors, statics, deploy-guard, then madsim clippy
  and `cargo test -p wyrd-dst` (`concurrency` 8/8).

## Prior art (the T4 Contribution item)

- Merged history on the touched paths (`git log 870e2b8 -- resolve.rs read.rs lib.rs`):
  `a802225` "core: move, don't copy, the chunk list on every streamed GET" (#686, PR #897). This
  patch keeps that move on the named path and pins it with the unit test above. `99c7fcf` "Add a
  shared resolver so segmented objects can be read": the restart this patch binds to the name.
  `938b4b3` (delete and overwrite of segmented objects): the retirement refusals the PUT now
  attributes. `3333bee` (child-1, #1245, PR #1250 open): the base of this worktree.
- Closed or rejected work (`gh search prs` for "inode id reuse", "dirent pin overwrite",
  "committed_inode", "re-issued inode"; `gh pr list` searching 687): no earlier attempt at name
  binding was found. #600 (HEAD) and #897 (#686) are merged and kept. #1244 (ListObjects) is open
  and deferred here as the brief directs (`lib.rs` ListObjects site, `// deferred: #1244`).

## Not done (out of this brief's scope), for the human

- **DELETE and CompleteMultipartUpload report a finding about the record at the name's id
  without checking the name.** Their commits pin the dirent, so neither can write over another
  object. But a decode error or a retirement refusal about a re-issued id can be reported under
  the old key. The docs now say so. A fix would reuse `NamePin::prior` / `binds`. For multipart
  it also needs a retry inside `read_target`, which sits in the publication-round state machine.
  I estimate about 40 lines plus multipart fixtures. **No tracking issue exists. I suggest
  opening one** (I did not, as it is tracker state).
- Deferred findings still held for the human, not changed: flat GET/HEAD under constant
  overwrite of the same key can end in `NameBindingUnstable` where the base served; that error
  maps to S3 500 (`crates/gateway-s3/src/error.rs:335-339`); an empty object's GET/HEAD costs one
  check-only commit.

## Size

`patch.diff` is about 160 KB against the brief's 60 KB aim (round 2: 142 KB). By file:
production about 51 KB (`resolve.rs` 22.1, `lib.rs` 14.0, `read.rs` 6.0, `ops.rs` 5.6,
`write.rs` 2.5, `inode.rs` 1.2); tests about 95 KB (server test 68.0, DST 22.9, unit test 3.5,
ownership header 1.1); docs about 13.6 KB, of which 9.9 KB is the runtime-view paragraph. That
paragraph is one long line, so the diff repeats it on both sides. The growth over round 2 is
the 7 new server legs and their fixture helpers (about 14 KB) and the `prior` API (about 3 KB).
