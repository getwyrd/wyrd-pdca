## Summary
**User impact:** one corrupt or hostile metadata entry of any size is loaded whole into the memory of everything that reads it, and nothing that asks for it can stop that. On the redb and TiKV stores there is no practical limit on how large such an entry can be.

This PR makes every metadata store refuse to return a value over 100,000 bytes, the limit FoundationDB already enforces on writes. It also refuses to save an object whose record would be over that limit, so an upload cannot succeed and then be impossible to read back.

Reported in #1282.

## What to look at
- **Reads:** asking for one oversized entry gives an error naming it. Listing a range that contains one gives the same error, but it still carries all the normal entries, so a caller can skip the bad one and continue.
- **Writes:** an upload whose record would be too large now fails and the object is not created or replaced. This can happen through a very long `Content-Type` header, or a very large file split into very small chunks.
- **Try it:** `wyrd put` a 2,500-byte file with `--chunk-size 1 --durability none`. It is refused and the key stays free. The same file with `--chunk-size 100` stores and reads back.

Known limits:
- An S3 PUT refused for this reason answers `500 InternalError`. `400 MetadataTooLarge` would be the better answer and is left for a follow-up.
- A refused upload has already written its data chunks. They stay under their pending leases, as after any failed commit.
- The limit is per value. A page of many values has no byte budget yet. redb and TiKV still read one bad row once before refusing it.
- A record within about 60 bytes of the limit, made large by its chunk list, can still be saved and then refused on delete or overwrite, on a store with the orphan-identity marker. That delete-side refusal predates this PR.
- TiKV's refusal is covered by simulation and compilation, not by a run against a live TiKV cluster.

## Root cause
The `MetadataStore` contract put no size bound on what a read returns, and only FoundationDB's server limits writes. A caller can only check a length after the value has already been copied to it.

## Fix
- **Contract** (`crates/traits/src/lib.rs`): a read of a value over `MAX_VALUE_BYTES` is a typed error. `admit_value` and `ReadRows` apply the same size, counting and cursor rules in every store. Oversized rows count toward the page limit and the scan cap, and the cap error takes precedence.
- **Stores:** redb checks the length before copying. TiKV checks on receipt, counting across the internal chunks of one page. FoundationDB checks too, and does not retry the refusal. The simulated TiKV store refuses on read; the simulated FoundationDB store refuses on write, as the real one does.
- **Publication** (`crates/core`): `InodeRecord::encoded_for_commit` refuses an oversized record with `InodeOverCeiling`. It is used by both creates, repair, both kinds of overwrite, and backfill. Without it, redb and TiKV would report success for an object that no read returns.
- **Conformance:** two new shared clauses, marked `PROVISIONAL(#674)`, with deliberately broken stores showing that they can fail.
- **Existing tests** that read oversized values back through redb now check them by commit precondition or by reading redb directly. None asserts less than before.
- **Docs:** the building-block view, runtime view and threat model describe the refusal.

## Verification
- **Claim:** redb refuses 100,001 bytes on `get`, `scan` and `scan_page`, and 100,000 bytes round-trips unchanged.
  - **Checked:** `crates/metadata-redb/src/lib.rs:213`, `:221`, `:285`
  - **Test:** `crates/metadata-redb/tests/value_ceiling.rs`: 5 of 7 tests fail without the fix, all 7 pass with it. The other two are exact-limit controls.
- **Claim:** no object is published with a record that cannot be read back, apart from the delete-side limit above.
  - **Checked:** `crates/core/src/metadata/inode.rs:227`; `crates/core/src/metadata/ops.rs:17`, `:63`, `:259`, `:323`, `:651`; `crates/custodian/src/backfill.rs:255`
  - **Test:** `crates/core/src/metadata/inode_ceiling.rs`, and the S3 case in `crates/server/tests/s3_object_metadata.rs:384` (the bucket still lists and the object still reads after a refused PUT).
- **Claim:** the shared read rules hold on redb, and on redb, sim-TiKV and sim-FDB under simulation.
  - **Checked:** `crates/metadata-conformance/src/lib.rs:1752`, `:1837`
  - **Test:** the conformance suite and `crates/metadata-conformance/tests/demonstrated_red.rs`.
- **Claim:** the feature-gated TiKV and FoundationDB code builds, and FoundationDB passes the contract live.
  - **Checked:** `cargo clippy --tests` passes for `wyrd-metadata-tikv` and `wyrd-server` with the TiKV features, and for `wyrd-metadata-fdb` and `wyrd-server` with the FDB features. The FDB conformance, connection and calibration tests passed against a real cluster.
- **Whole workspace:** `cargo xtask ci` passes.

Fixes #1282
