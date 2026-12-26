# Adversarial review: issue 1282, metadata read value ceiling

The read-side fix holds: I could not break it. What it breaks is outside the stores. Writers can still commit a record that no read will return.

- NEEDS-HUMAN [human] — **One S3 PUT with a 100 KB `Content-Type` header now stops a bucket's listing and all garbage collection, on redb.** The gateway stores the header without a length check (`crates/gateway-s3/src/object.rs:701`). No inode publication weighs its record before committing (`crates/core/src/metadata/ops.rs:20`, `:65`, `:317`, `:646`). redb accepts the record and then refuses every read of it (`crates/metadata-redb/src/lib.rs:213`).

  I ran the same requests on the patched tree, and again with only `crates/metadata-redb/src/lib.rs` put back to base:

  | Step | Base redb | Patched redb |
  |---|---|---|
  | PUT an 8-byte object with a 100,100-byte `Content-Type` | 200 | 200 |
  | GET or HEAD that object | 200 | 500 |
  | LIST the bucket, which also holds a healthy object | 200 | 500 (`crates/server/src/lib.rs:1310`) |
  | Overwrite that object | 200 | 500 |
  | DELETE that object | 204 | 500 |
  | LIST again | 200 | 500 |
  | GC pass with a reclaimable orphan elsewhere (same record, created directly through core) | `Changed`, orphan reclaimed | `Blocked`, orphan kept |

  The object cannot be overwritten or deleted over S3, so a client cannot undo this. GC stays blocked while the record is there.

  No hostile client is needed. `wyrd put --chunk-size 1000` of a 900,000-byte file printed `put ok`, and `wyrd get` then failed on the 116,161-byte inode record. On base it round-trips. At the default 1 MiB chunk I calculate that this starts at a file of roughly 760 MiB (not run). `wyrd put` does not apply the gateway's 158-chunk limit (`crates/server/src/cli/put_get.rs:109`).

  T4's blocking finding is therefore correct, and it understates the reach. TiKV has the same shape by reading; I did not run it. FoundationDB refuses the write, so production is not exposed this way.

  **Decision:** the brief's scope covers the stores, not core's writers, so a guard needs your approval. Options:
  - Add the guard here, or in a child that merges first. The check already exists (`flat_value_ceiling_crossed`, `crates/core/src/metadata.rs:650`), and multipart create already refuses this case (`crates/core/src/multipart/create.rs:352`). I recommend this one.
  - Accept the risk for 0.1 on redb and TiKV. Then file an issue and correct two texts. `docs/design/architecture/14-threat-model.md:114` says a reader treats such a row as one damaged record, which LIST and GC do not. `crates/core/src/metadata.rs:614` mentions only that the object cannot be read back.

- **Low priority, no action required: the shared clauses do not pin "names every oversized row".** The contract says so at `crates/traits/src/lib.rs:1503` and `:1508`, and `:1529` says the two clauses pin it. Both clauses plant a single oversized row (`crates/metadata-conformance/src/lib.rs:1563`). I changed the test store in `demonstrated_red.rs` to name only the first refused row and silently drop the rest, and it passed the whole suite. The shipped stores are not affected: all three use `ReadRows`, and `crates/metadata-redb/tests/redb_v4_compat.rs` checks several oversized rows on redb. The brief specified one row, so this is a gap for a future hand-written backend.

## Attempted and could not refute

- **Red to green.** Re-run: `value_ceiling.rs` fails 4 of 5 with redb at base and passes 5 of 5 with the fix. It drives `RedbMetadataStore` itself, not a copy. The fifth test is the exact-ceiling round trip, which should pass on both.
- **Conformance.** The metadata-conformance and redb suites pass. The stores that use a contract freedom (short pages, unordered scans, refusal on write) are accepted, so the round-1 defects are fixed. `gate-logs/C4-ci.log` shows the three simulation conformance tests passing.
- **Readers from the earlier children.** Both `oversized_value_readers.rs` suites pass against the refusing redb (72 and 123 tests).
- **Updated tests.** The helpers that used to read an oversized value back now compare its exact bytes with a commit precondition. I found no weakened assertion.
- **Paging and cap edges.** By reading, the cursor on an oversized last row, the merged `limit` count, the cap taking precedence and the no-retry rule are right in all three stores.
- **FoundationDB build.** No gate row compiles it. I ran both FDB clippy commands from the brief and both finished without errors.
- **Not exercised:** no live TiKV or FoundationDB run. The TiKV test for refusals across chunks (`crates/metadata-tikv/tests/scan.rs:282`) skips without a cluster, so that path is checked by reading only. The C5 mutants row is still pending.

<!-- pdca:leaf-complete -->
