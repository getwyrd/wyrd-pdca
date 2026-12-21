# Build notes — issue #1246 (687.2): a resolved id is used only while its name binds it

Withheld from the reviewer. For the human at sign-off.

## Base

- Worktree base: `870e2b8` ("pdca-integrate: issue_1245") = `41ef9cf` (the brief's base) plus
  child-1 (#1245) folded in by the stack (`stack-base` = `pdca-integration/main-racccbbf1a3ff`,
  tip `870e2b836359…`). `patch.diff` is against that tree; every `path:line` below is on it.
  Child-1 touched `lib.rs` and `ops.rs` (chunk-id minting docs only); no conflict with this patch.

## What changed (and where)

**Write side — the flat overwrite pins the dirent (leg A).**
- `crates/core/src/metadata/resolve.rs:678-713` — new `NamePin`: a dirent's key, its bytes **as
  read**, and the id they name. `require(batch)` adds `require(dirent_key, bytes_as_read)`.
  Bytes as read, not `encode(DirentRecord{..})`, for the reason `BucketRecord`'s doc gives
  (`metadata.rs` BucketRecord doc): a dirent in another spelling would fail every commit. The
  peer `staged_publication.rs:1063` pins `encode(&DirentRecord { inode: id })`; I chose the
  as-read form because `BucketPin` is the newer, documented rule for the same thing.
- `crates/core/src/metadata/ops.rs:502-528` — `commit_chunk_map_superseding_leased` keeps its
  signature and now delegates to the shared body `superseding_leased` (`ops.rs:567`), which takes
  the starting precondition batch (`pins`) instead of building `in_bucket(..)` itself
  (`ops.rs:598`). Same batch as before for every existing caller.
- `crates/core/src/metadata/ops.rs:529-560` — new `commit_named_chunk_map_superseding_leased`:
  `pins = name.require(in_bucket(bucket, ..))`, id from the pin. The pin goes into the batch
  **before** `retirement::retire`, so it counts toward the inline-marks budget (`retire` measures
  the batch it is given, `retirement.rs:320`).
- `crates/core/src/write.rs:367-389` — new `write::commit_named_overwrite` (the named form of
  `commit_overwrite`); `commit_overwrite`'s doc now says it is id-addressed and points
  name-addressed callers at the new one (`write.rs:324-328`).
- `crates/server/src/lib.rs:371-387` — `commit_written` reads a `NamePin` (was `read::resolve`)
  and commits through `commit_named_overwrite`. Doc at `lib.rs:338-356`.

**Read side — one core lookup holds the binding, restarts included (legs B–F, D′).**
- `crates/core/src/metadata/resolve.rs:795-830` — `resolve_named`, the one loop: read the
  dirent (`NamePin::read`), read `inode_key(id)`, decode, `Committed` check, `serve` the snapshot
  with **no** id-keyed restart, then re-read the dirent and the root and return only if both are
  byte-identical to the first reads (`resolve.rs:823`). `Superseded` and a failed re-check both
  `continue` from the **name**; `Gone`/unbound/absent/non-committed answer `Ok(None)` as before.
  Bounded by `MAX_RESOLVE_RESTARTS` (3, `resolve.rs:66`), then `NameBindingUnstable`.
- `resolve.rs:743` `resolve_named_record` (HEAD: record only, no chunk-map read) and
  `resolve.rs:780` `resolve_named_chunk_map` (GETs: owned chunk list + framing). Both are thin
  wrappers over the one loop, so "exactly one place turns a name into a served generation"
  (maintainer decision 2026-12-17) holds.
- `resolve.rs:571` `resolve_snapshot_owned` — the per-snapshot owned step (flat list **moved**
  out of the record, #686), extracted from `resolve_chunk_map_owned` (`resolve.rs:540`), which
  now calls it and keeps its id-keyed restart for whoever still uses it. Behaviour of
  `resolve_chunk_map_owned` unchanged (its existing tests, `streamed_read_chunk_map_ownership.rs`,
  still drive it).
- `resolve.rs:722` `NameBindingUnstable { attempts }` — **the fix's own typed error for a binding
  that moved** (the brief asks this be named here). It is a standalone error type, not a
  `ChunkMapError` variant: it is churn of a name, not a fault of an object's map.
- `crates/core/src/read.rs:613-625` — `read_path` takes its generation from
  `resolve_named_chunk_map`; the byte half of `read_object` is now `read_resolved`
  (`read.rs:548`), shared by both. `read_object` (id-addressed) still uses the id-keyed
  `resolve_chunk_map`. This covers `Gateway::get_object` (`lib.rs:471`), `cluster_store_get`
  (`cli/store.rs:407`) and the local `wyrd get` (`cli/put_get.rs:196`).
- `read.rs` — **removed `committed_inode`.** It returned `(InodeId, InodeRecord)` so callers could
  resolve by id; that is exactly how the restart escaped round 1's pin. No callers remain
  (`grep committed_inode` → only an unrelated local fn in `custodian/tests/staged_scrub.rs`).
- `crates/server/src/lib.rs:675` (streamed GET) and `:763` (ranged GET) call
  `resolve_named_chunk_map`; this replaces the two direct `inode_key` resolver calls
  (`lib.rs:660`, `:753` on `41ef9cf`). `lib.rs:864` HEAD calls `resolve_named_record`.
- `lib.rs:1151-1155` — ListObjects keeps its by-id read, marked `deferred: #1244`.
- Docs: `docs/design/architecture/06-runtime-view.md:31` (read path, step 2) gains the
  name-binding rule; doc fixes in `inode.rs:70-73`, `read.rs:29-35`, `resolve.rs` (resolver
  docs naming their callers), `lib.rs` HEAD/streamed/ranged comments, and one sentence of
  `crates/core/tests/streamed_read_chunk_map_ownership.rs:4-7` that claimed the gateway's streamed
  read goes through `resolve_chunk_map_owned`.

**Invariant check (brief: "a record is served or overwritten for name N only if N was bound to
that record's id when the record was read, on every path including a resolver restart").**
- Overwrite: the commit's own batch requires both `dirent(name) == bytes read` and
  `inode(id) == prior`. The store checks those atomically at the commit
  (`traits/src/lib.rs` commit contract), so at the commit instant the name binds the record being
  replaced. Exact.
- Reads: the store offers only `get`/`scan`/`scan_page`/`commit` (`traits/src/lib.rs:1347-1452`),
  no snapshot read. The lookup reads dirent → root → (segments) → dirent → root. If both
  re-reads match, the root held the same bytes at both root reads, and the dirent read sits between
  them. Root bytes do not repeat once replaced (every write names fresh chunk ids, ADR-0019, or a
  fresh segment group; overwrites raise the version). So the root was unchanged across that window,
  and the name bound it at the dirent re-read: the answer is linearizable at that instant.
  Restarts go back to the name (`continue` in `resolve_named`), never to `inode_key` alone.
- **Residual, stated in the code doc (`resolve.rs:766-773`):** a record that names no chunk (an
  empty object) can be byte-repeated by another empty object written at the same id. A read-only
  check cannot tell those apart. Hitting it needs the id issued again at least twice more inside
  one lookup, with byte-identical empty records. Closing it needs either an atomic validation
  (see "ruled out" 1) or a per-write unique field in the record (a persisted-format change, which
  is outside this slice). Judge whether that needs a follow-up issue.

**STOP rule:** no new key namespace or record kind; write phases (intent → fragments → commit)
not reordered. Satisfied — nothing returned to Plan.

## Cost of the read-side check

A flat GET or HEAD went from container + 2 metadata gets to container + 4 (the two re-reads). A
segmented GET adds the same 2 gets on top of its existing settle read. No commits on the read
path. HEAD's doc (`lib.rs:851-858`) now says "a fixed few metadata reads" instead of "one
metadata round-trip".

## What I ruled out (with the cost)

1. **Validate with a require-only commit** (`WriteBatch::new().require(dirent, d).require(inode, r)`
   then `commit`) — about 4 lines and exact (closes the empty-object residual too). Ruled out:
   it turns every GET and HEAD into a write transaction. On redb, the default single-node store,
   write transactions are serialized, so every read would queue behind every write and every
   other read. Two extra `get`s are cheaper and keep reads read-only.
2. **Change `write::commit_overwrite` to take the pin** instead of adding
   `commit_named_overwrite`. Cost: 25 test call sites pass a bare id today
   (`core/tests/stream_lease_lapse.rs` ×5, `core/tests/multipart_complete.rs:3185`,
   `custodian/tests/orphan_identity_cleanup.rs:1500`, `custodian/tests/retirement_routing.rs:958`,
   `custodian/src/orphan_identity/tests.rs:106`, `dst/tests/concurrency.rs:106`,
   `dst/tests/commit_ambiguity.rs` ×5, `dst/tests/tikv_await_commit_interleaving.rs:140`,
   `dst/tests/network.rs:532`, `server/tests/erasure_path.rs` ×2, `server/tests/write_path.rs` ×2,
   `server/tests/read_path.rs:106`, `server/tests/dst_commit.rs` ×3), each needing its name looked
   up and a pin built. The added function is 23 lines (`write.rs:362-389`). The id-addressed one
   now has no production caller; its doc says so and names the right entry.
3. **Keep `committed_inode`**, re-implemented on the lookup. Ruled out: it hands out the id,
   which invites the by-id resolve that escaped in round 1.
4. **Dirent-only re-check** — fails (E) and (F); proven by mutation 1 below.
5. **Check the binding right after the root read, then resolve with the id-keyed restart**
   (round 1's shape) — fails (D); proven by mutation 2 below.

## The test

`crates/server/tests/name_binding_across_id_reuse.rs` (copy in this bundle). In-process: redb
in-memory, `FsChunkStore` in a tempdir, `MemCoordination`, Tokio tests. A `MetadataStore`
wrapper (`Hooked`) around the real redb store runs a hook against the inner store **before** the
armed read answers, logs every `get`/`scan_page`, and counts firings. Re-issue uses
`write::write_new_object` at `N` directly (not the allocator), as the brief requires. Every leg
creates `bkt` through `ContainerGateway::create_container`, writes `bkt/a` at `N = 7`, checks it
reads back (`fixture:` panics on any setup failure), and asserts its hook fired. 15 tests:

| Leg | Tests | Answer on the fix (debug run) |
|---|---|---|
| A flat PUT | 1 | `Err(Conflict)`; `bkt/x` record and bytes untouched |
| B whole GET | `get_object`, `cluster_store_get` | `Ok(None)` |
| C | streamed, ranged, HEAD | `Ok(None)` |
| D segmented restart | streamed, ranged | `Ok(None)` (the only answer the test accepts) |
| D′ control | streamed, ranged | serves `A2`, `etag-a2`, range `[2,10)` |
| E twice re-issued | HEAD, streamed, whole GET | serves the new `bkt/a` (16 bytes, its size and ETag) |
| F never settles | HEAD, streamed | `Err(NameBindingUnstable { attempts: 3 })` after 6 hook firings |

(D) accepts only `Ok(None)`, narrower than the brief's "not-found or the fix's own typed
error": the test may name only API public on the base, and `NameBindingUnstable` does not exist
there, so naming it would make the base fail to compile rather than fail an assertion.

**What proves the restart path ran in (D)** (the brief asks both be named):
1. `assert_superseded_decision_seen` (test file): after the `scan_page` of `bkt/a`'s group range
   (`NONCE_A`), the wrapper logged a `get` of `inode_key(N)` that answered `bkt/x`'s root
   (group `NONCE_X`) — the read `root_dropped` makes that returns `Superseded`, where the base
   restarts. It passes on both the base and the fix.
2. On the base, both (D) tests fail with `ETag Some("etag-x")` served for `bkt/a`
   (`segmented_restart_*` at the `assert_ne!(... "etag-x")` line). Only the restart can produce
   that: the first pass reads group `NONCE_A` only.
(D′) proves the restart directly: it needs a `scan_page` of `NONCE_A2`, which only the restart
performs; it passes on base and fix.

## Red → green (through the target's test, built in the worktree's `target/`)

`cargo xtask` has no single-test subcommand, so the red/green runs used
`timeout <s> cargo test -p wyrd-server --test name_binding_across_id_reuse` inside the worktree
(bounded by `timeout`), and the full gate ran through `./engine/xtask.sh ci`.

- **Base (`870e2b8`, test file added, no fix): 13 failed, 2 passed.** The 2 passing are the
  (D′) controls, green on the base by design. Every failure is an assertion showing `bkt/x`'s
  data under `bkt/a`: A — `bkt/x`'s record replaced by the PUT's (`size 8, version 2`); B/C/E/F —
  `bkt/x`'s bytes (`XXXX the x object XX`) or size 20 served for `bkt/a`; D — `etag-x`. No fixture
  panic, no compile error.
- **Fix: 15 passed.**

## Refuting my own test (forced)

- **(a) Genuine red?** Yes. On the final patch I reverted every tracked change (`git checkout`),
  kept the new test, and re-ran it: 13 red, the 2 (D′) controls green; then `git apply` of the
  saved diff restored the tree byte for byte (`cmp` of `git diff` before/after). Targeted
  reverts, each restored afterwards (`cmp` against the saved fixed file):
  - Mutation 1, re-check the dirent only (drop the root re-read at `resolve.rs:823`): 5 red —
    exactly E ×3 and F ×2.
  - Mutation 2, check the binding before resolving and serve through the id-keyed
    `resolve_chunk_map_owned`: 2 red — exactly D ×2 (serving `etag-x`); D′ stays green.
  - Mutation 3, PUT commits through `commit_overwrite` (no dirent pin): 1 red — exactly A.
- **(b) Production path?** Yes. The tests drive `Gateway::put_object`, `Gateway::get_object`,
  `ObjectGateway::{get_object_streaming, get_object_range, head_object}` and
  `cli::cluster_store_get` — the production code the fix changes — over the real redb store and
  the real filesystem chunk store. The only stand-in is the wrapper, and it only delays a read to
  run fixture writes on the real inner store; it answers every read from that store.
- **(c) Fixture includes the fault?** Yes. Each leg actually deletes `bkt/a` and writes a real
  `bkt/x` (real fragments) at the same id before the armed read answers; the hook-fired assertion
  fails the leg if the interleaving never ran; (E) also asserts the dirent reads back
  byte-equal, the premise that defeats a dirent-only check.

## Commit-readiness

- `cargo fmt --all -- --check`: clean (I ran `cargo fmt --all`; it touched only my files).
- `cargo clippy --workspace --exclude wyrd-dst --all-targets` (the gate's invocation): clean.
- `typos` (the brief's external dependency; installed at `~/.cargo/bin/typos`) over every changed
  file: clean.
- `cargo doc -p wyrd-core -p wyrd-server`: no new rustdoc warnings from my lines (the existing
  ones, e.g. private-item links at `write.rs:410`, `:652`, predate this patch and only shifted).
- Full gate `./engine/xtask.sh ci` (`cargo xtask ci` in this worktree): **`xtask ci: all checks
  passed`, exit 0.** Every step ran, none skipped: `typos`, docs lint and render (covers the
  runtime-view edit), the repo guards, fmt, clippy, build, `cargo test --workspace`, machete,
  `cargo deny` (advisories with all features too), conformance, statics, deploy-guard, and
  `wyrd-dst` clippy + tests under `--cfg madsim`. After the gate I made one doc-only reflow in
  `lib.rs` (the `commit_written` doc paragraph), then re-ran `cargo fmt --check`,
  `cargo clippy -p wyrd-core -p wyrd-server --all-targets` (clean) and the new test (15 passed).
- `patch.diff` = `git diff` of the tracked changes plus the new test file;
  `git apply --check -R patch.diff` passes on the final tree (it matches base + fix exactly).
  Size: about 89 KB, of which about 38 KB is the new test file.

## Points a reviewer may raise

- **Rubric "Test fidelity": no seeded Tier-0 DST for the new lookup.** The brief specifies the
  in-process hook test, which drives each interleaving class (single re-issue, double re-issue,
  never-settling, segmented restart) deterministically rather than by seed. I did not add DST.
- **`NameBindingUnstable` maps to S3 `500 InternalError`** (the default arm,
  `crates/gateway-s3/src/error.rs:335-339`), the same as `MapResolutionUnstable` today. A `503`
  could fit churn better; out of this slice's scope.
- **Read cost**: +2 metadata gets per name-addressed read (above).
- **Empty-object residual** (above).
- `write::commit_overwrite` now has no production caller (tests only).
