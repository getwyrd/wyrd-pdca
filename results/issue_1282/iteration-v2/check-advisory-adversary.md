# Adversarial review: issue #1282

**Result:** the read-side change holds, and I could not refute it. The change as a whole has one serious defect. On redb, the writers still store records the store now refuses to return, so a write can succeed and never be readable again.

## Finding

- NEEDS-HUMAN [human] — **Acknowledged writes on redb can become permanently unreadable.** redb now refuses values over 100,000 bytes on read (`crates/metadata-redb/src/lib.rs:213`, `:241`, `:305`), but nothing stops core from writing one. `create_leased` puts `encode(record)` without weighing it (`crates/core/src/metadata/ops.rs:65`), and so does the overwrite commit (`ops.rs:646`). I ran both cases below on the patched tree and again with only `crates/metadata-redb/src/lib.rs` reverted. Every call that fails here succeeds on the reverted build.
  - **CLI, all defaults.** `wyrd put` of a 900 MiB file prints `put ok … chunks=900`. `wyrd get` then fails: `metadata read met 1 value(s) over the 100000-byte value ceiling … (first: inode:1, 118864 bytes)`. The reverted build returns identical bytes. 700 MiB still works, so the limit lies between 700 and 900 chunks. A 20 KB file with `--chunk-size 16` fails the same way. This path (`crates/server/src/cli/put_get.rs:109`) has no chunk-count limit, unlike the gateway's `admit_single_put`.
  - **S3, one signed request.** A 4-byte `PutObject` with a 100,500-byte `Content-Type` header answers 200, because the header is stored verbatim (`crates/gateway-s3/src/object.rs:701`).
    - GET and HEAD of that key then answer 500.
    - `ListObjects` of the **whole bucket** answers 500 (`crates/server/src/lib.rs:1310`).
    - Overwriting or deleting the key also answers 500, so an S3 client cannot repair it.
    - By the repo's own test, GC reclaims nothing in the fleet while such a root exists (`crates/custodian/tests/oversized_value_readers.rs:1195-1204`). I did not run GC on this object.
  - **Why it matters.** `crates/core/src/metadata/inode.rs:181-191` sets the rule "never persist what cannot be read back". The patch names the gap and leaves it open: "keeping a record under it is its **writer's** part" (`crates/traits/src/lib.rs:1570-1571`). The text at `crates/core/src/metadata.rs:612-616`, that an over-wide record is "a clean create failure" and "not a durability hazard", is now false on redb.
  - **Reach.** redb is confirmed. TiKV should behave the same, since it accepts the write and refuses the read, but I did not run it. FoundationDB, the production store, refuses the write, so there the PUT should fail cleanly.
  - **Decision needed.** The brief's scope covers neither core's writers nor the gateway. Either widen this PR, or land a writer bound first, as was done with #1326. The check already exists: `flat_value_ceiling_crossed` (`crates/core/src/metadata.rs:649`), used today only by placement moves and repairs. I advise against merging this without that bound.

## Claims I think are unwarranted

- The brief's "Stores in the field: none" covers old rows only. The finding above needs no old data: a new store reaches it with its first large `put`.
- No gate row can show this. `C4-verify` and the conformance clauses plant the oversized value directly through `commit`, and no test writes one through a real writer and reads it back.

## Attempted to refute, could not

- **Red to green.** Re-run in a scratch clone. With redb reverted, 4 of the 5 tests in `crates/metadata-redb/tests/value_ceiling.rs` fail and the exact-ceiling test passes. With the patch, all 5 pass. They call the shipped `RedbMetadataStore`, not a copy.
- **redb reads.** By reading: the length is checked on the borrowed bytes before any copy, an oversized row uses a page slot and counts towards the cap, and `ScanCapExceeded` is raised first.
- **Conformance clauses.** The two defects from iteration 1 are fixed. Short pages and unordered scans now pass the whole suite (`ShortPages`, `UnorderedScans` in `crates/metadata-conformance/tests/demonstrated_red.rs`), and the brief's four required broken stores each have a failing test.
- **Simulated FoundationDB.** By reading: the refusal is definite, comes before the resolver and the nemesis, and draws no randomness (`crates/dst/tests/support/mod.rs:834-850`).
- **Missed readers.** I read the direct `get`, `scan` and `scan_page` callers in the server and spot-checked core's. Those I read treat a refused row as they treat an undecodable one, so I have no missed reader to report.
- **FoundationDB builds.** No gate row compiles them, so I ran both clippy commands from criterion (e): `wyrd-metadata-fdb --features fdb` and `wyrd-server --features fdb,etcd`. Both exit 0.

## Not verified

- The live TiKV and FoundationDB read checks: no cluster here. The brief already records this.
- Surviving mutants: `C5-mutants` is still pending, and I ran no sweep of my own.

<!-- pdca:leaf-complete -->
