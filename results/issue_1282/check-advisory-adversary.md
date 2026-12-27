# Adversarial review: issue 1282, metadata read value ceiling

**Bottom line:** I could not refute the core fix. No read I tried returned an oversized value, and red→green reproduces on the production path. I refuted one claim of the publish guard, found a hole in the shared conformance suite, and found one wrong client answer. Paths are relative to `$PDCA_TARGET`; the experiments ran in a scratch copy.

## Findings

- NEEDS-HUMAN [impl] — `crates/core/src/metadata/inode.rs:227`: **the publish guard still admits objects that can never be deleted or overwritten.**
  - **Why:** the guard admits a record of up to 100,000 bytes. Once the orphan-identity marker is valid, removing a flat map that is too large for inline marks needs a `retire:bytes:g:` obligation of at most `RETIRE_VALUE_CEILING` (99,931 bytes, `crates/core/src/metadata/retirement.rs:421`). That obligation carries the same chunk list and is only about 10 bytes shorter than a record with no ETag or timestamp. So such records from about 99,942 to 100,000 bytes are published and then stuck.
  - **Failing case, run:** `write::write_new_object` (the core of `wyrd put`), RS(6,3), chunk size 6, 793 chunks, on redb holding a valid marker. It answers `Committed` with a 99,977-byte record. `unlink` then answers `refused to retire inode 7 version 1: its retirement obligation would be 99967 bytes, past the 99931-byte ceiling`. A 99,994-byte record written through `metadata::create` also refuses `commit_chunk_map_superseding`.
  - **Unwarranted claim:** `inode.rs:223-224` says the guard prevents objects no "overwrite or DELETE could reach again", and `crates/core/src/metadata.rs:707` says one of exactly the ceiling is "published, read and deleted".
  - **Why the tests miss it:** `crates/core/src/metadata/inode_ceiling.rs:152` and `crates/metadata-redb/tests/value_ceiling.rs:190` use a store with no marker, and pad with `content_type`, which the obligation does not carry.
  - **Reach:** the refusal itself predates this patch; the guard and the claim are new. Gateway PUTs do not reach it: they cap the chunk count, and in my run records with an ETag and timestamp deleted normally.
  - **Fix:** have the guard also weigh a flat map's obligation, or narrow the claim. Either way, test a chunk-dominated record under a valid marker.

- NEEDS-HUMAN [impl] — `crates/metadata-conformance/src/lib.rs:1752` (and `:1837`): **a store that silently hides oversized rows passes the whole shared suite.**
  - **Why:** clause 6 says a refusal "names every oversized row it met" and calls itself pinned by these two clauses (`crates/traits/src/lib.rs:1503`, `:1529`). Both clauses only ever plant one oversized row.
  - **Failing case, run:** a store that truncates `oversized` to its first entry passes `run_all` and `run_all_cap_scoped`. With oversized values at `p:a` and `p:b`, its `scan` names only `p:a`, so `p:b` vanishes without a word. Readers would take that answer as complete.
  - **Reach:** this is a gap in the suite, not in a shipped store. redb, TiKV, FDB and the simulated stores share `ReadRows`, and `redb_v4_compat.rs` checks several oversized rows on redb.
  - **Fix:** plant a second oversized row in the first clause, and add the matching broken store to `demonstrated_red.rs`.

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_object_metadata.rs:402`: **the new test pins `500 InternalError` for a request only the client can fix.**
  - **Why:** `InodeOverCeiling` has no arm in the S3 error mapping and falls to the default (`crates/gateway-s3/src/error.rs:335`). The refusal's own doc says no retry can succeed, but S3 SDKs normally retry a 500. The check also runs only at commit (`crates/server/src/lib.rs:720`), after the whole body is staged (`:684`).
  - **Failing case, run:** a 32-byte PUT with a 100,105-byte `Content-Type` answered 500 and left 36 fragment files behind. Every retry stages the body again.
  - **Precedent:** `CreateMultipartUpload` answers the same header `400 MetadataTooLarge` before writing anything (`crates/gateway-s3/src/multipart.rs:725`, pinned by `crates/server/tests/s3_multipart_sessions.rs:990`).
  - **Fix:** map the refusal to the same 400. Ideally, refuse a `Content-Type` that alone passes the ceiling before the body is read.

## Attempted and could not refute

- **Red→green evidence.** Reproduced: 7 of 7 pass with the patch and 5 of 7 fail on the base. The two that pass on both are the exactly-at-the-ceiling cases. The tests drive the real `RedbMetadataStore`.
- **FoundationDB build, which no Check row compiles.** I ran `cargo clippy --tests` for `-p wyrd-metadata-fdb --features fdb` and `-p wyrd-server --features fdb,etcd`. Both finish clean. This shows only that the code compiles.
- **An unweighed inode write.** I traced every production `put` of an inode record: create, repair, overwrite, segmented flip, placement move and backfill. All are weighed.
- **Page, cursor and cap rules.** By reading, the redb, TiKV, FDB and simulated stores all count oversized rows toward `limit` and the cap, check the cap first, and take the cursor from the merged keys.
- **Simulated FDB write refusal.** It returns before the nemesis and draws no randomness, and an already failed precondition still answers `Conflict`, as the real driver does.

## Limits of this review

- I ran nothing against a live FDB or TiKV cluster, and this round's gate logs contain no live run. The new `an_oversized_row_counts_across_internal_chunks` (`crates/metadata-tikv/tests/scan.rs`) has therefore only been compiled here. The brief already accepts that for TiKV.
- `C5-mutants` is still `pending` in `check-gates.json`, so there is no mutation evidence for this diff yet. I did not run a sweep.
<!-- pdca:leaf-complete -->
