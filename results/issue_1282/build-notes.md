# Build notes: issue 1282, no metadata read returns a value over the ceiling (iteration 4)

Base: `c3ef83f` on `main`. Line numbers are in the patched tree unless marked "base".

## Result

| Criterion | Result |
|---|---|
| (a) redb refuses 100,001 bytes on `get`, `scan`, `scan_page`; 100,000 bytes round-trips | Holds. `value_ceiling`: 5 of 7 tests red without the fix, all 7 green with it |
| (b) both shared clauses on redb, and on redb, sim-TiKV and sim-FDB under madsim | Pass. sim-TiKV refuses on read, sim-FDB on write |
| (c) plain-redb legs of the two `oversized_value_readers.rs` files | Pass: core 72, custodian 123 |
| (d) `cargo xtask ci` | `xtask ci: all checks passed`, exit 0; 3,762 passed, 0 failed, 16 ignored |
| (e) the four feature-gated clippy commands | All exit 0, no warnings |
| **Round 3's blocking finding: an acknowledged object that nobody can read** | **Fixed.** Every commit of an object's record now refuses one past the ceiling |

Criterion (e), on the final tree. Dependencies were already built, so the times are short.

| Command | Result line |
|---|---|
| `cargo clippy --tests -p wyrd-metadata-tikv --features tikv` | ``Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.16s``, exit 0 |
| `cargo clippy --tests -p wyrd-server --features tikv,etcd` | ``Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.43s``, exit 0 |
| `cargo clippy --tests -p wyrd-metadata-fdb --features fdb` | ``Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.13s``, exit 0 |
| `cargo clippy --tests -p wyrd-server --features fdb,etcd` | ``Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.30s``, exit 0 |

## What needs your decision

1. **The patch now changes writers in `core`, which the brief's scope does not list.** The carry-forward block asks for it, and it is not one of the brief's exclusions (those cover a shipped *store's* writes). It adds about 120 lines over three production files, comments included. If you want it as its own PR, that PR must merge before this one: without it, redb and TiKV report success for objects they can never return.
2. **What S3 answers.** A PUT whose `Content-Type` is too long now gets `500 InternalError` and publishes nothing. By reading, that is also what FoundationDB's write refusal already produces. S3's own code would be `400 MetadataTooLarge`, and SDKs retry a 500. Changing it needs a new gateway error, an arm in `classify` (`crates/gateway-s3/src/error.rs:218`) and a conversion at two commit calls, about 25 lines. I left it as a follow-up because it is a choice about the S3 contract.
3. **TiKV has no live run in this round.** The brief accepts that for a stood-down fallback. Iteration 3 reported one, against PingCAP's 8.5.1 binaries: red without the read check, green with it. I did not repeat it, and round 3's reviewer had no endpoint to confirm it. The adapter and its tests are byte-identical to that round. To confirm it, run `cargo xtask tikv-conformance` on a host with Docker.
4. **One TiKV test goes beyond the brief**, which says to add nothing more there: `an_oversized_row_counts_across_internal_chunks` (`crates/metadata-tikv/tests/scan.rs`), kept from iteration 3. Nothing depends on that hunk, so you can drop it.
5. **Follow-ups to file:**
   - the byte budget for `scan_page`;
   - whether `draining_servers` should report the rows it skips;
   - a second oversized row in the shared clauses. They plant one, so a hand-written store that names only the first would pass. All three shipped stores share code that names every row.
6. **Merge order.** Merge only after the other child PRs of #674; without them, readers stop at an oversized row.

## What changed since iteration 3

I started from iteration 3's patch, which the brief's carry-forward block cites. Its read side is unchanged: no reviewer found a defect in it, only the test gap listed under follow-ups.

**The defect.** redb and TiKV accept a record of any length and now refuse to return a long one. So a publication could answer `Committed` for an object that no GET, overwrite or DELETE could reach. One such S3 object also broke its bucket's listing and blocked GC.

**The fix.** `InodeRecord::encoded_for_commit` (`crates/core/src/metadata/inode.rs:227`) encodes the record and refuses one past the ceiling with the typed `InodeOverCeiling` (`:280`), using the existing `flat_value_ceiling_crossed`.

| Writer | Where |
|---|---|
| `create` | `crates/core/src/metadata/ops.rs:17` |
| `create_leased` (`wyrd put`, a new S3 object) | `:63` |
| `commit_chunk_map` (repair) | `:259` |
| `commit_chunk_map_superseding` | `:323` |
| both leased overwrites (S3 overwrite and copy) | `:651` |
| backfill, which lengthens a record it fills | `crates/custodian/src/backfill.rs:255` |

- **Order of checks.** Both leased paths weigh the record before they read the leases. No retry shortens a record, so it must not be answered with the `Conflict` that invites one.
- **Backfill** was not in the finding. A fill could have turned a readable object into an unreadable one. It now leaves the record alone, warns the operator, and answers `Blocked`.
- **Other record writers.** I went through the production `put` calls. The segmented publication, placement moves, staged-part repair, multipart sessions and retirement obligations already weigh their values. The rest write small records or records capped elsewhere; I read those and did not test them.
- **Docs.** Updated `05-building-block-view.md:268`, `14-threat-model.md:114` and `:153`, the contract prose in `crates/traits/src/lib.rs`, and two comments that said redb and TiKV would commit such a record.

**The reviewer's case, with the real binary** (2,500 bytes at `--chunk-size 1 --durability none`):

```
wyrd: refused to commit the record of inode 1: it encodes to 217559 bytes, past the 100000-byte value ceiling, so no read could return it; nothing was committed
put exit 1
wyrd: key `big` not found
```

The key stays free: the same file at `--chunk-size 100` then stored and came back identical.

## Refuting the tests

- **(a) Genuine red? Yes.**
  - All production files at base, `value_ceiling` kept: 5 of 7 fail, on assertions ("get returned a value over the ceiling", "published an object whose record is over the ceiling: Ok(Committed)"). The other two are exact-ceiling controls, green on both sides.
  - Read check kept, only the writer checks at base: the redb, core, custodian and S3 tests for them each fail. The S3 PUT answers 200.
  - Each of the five checks in `ops.rs` removed on its own: the core test fails every time and names that commit.
  - Files were restored after each run and their hashes checked.
- **(b) Production path? Yes.** The named test drives the shipped `RedbMetadataStore` and `core`'s own `create` and `unlink`. The S3 test (`crates/server/tests/s3_object_metadata.rs:384`) sends signed requests over a socket to the real gateway.
- **(c) Fixture includes the fault? Yes.** The read tests commit a real 100,001-byte value between healthy rows. The writer tests build a record of exactly 100,001 bytes, and its 100,000-byte twin, which must be published, read and deleted.

## The read side, unchanged from iteration 3

- **One shared split in the seam** (`crates/traits/src/lib.rs:686`, `:712`): `admit_value` for `get`, `ReadRows` for `scan` and `scan_page`, used by all five implementations. Contract clause 6 is at `:1502`.
- **redb** (`crates/metadata-redb/src/lib.rs:213`, `:221`, `:285`): the length is checked on the borrowed bytes, before any copy.
- **TiKV** (`crates/metadata-tikv/src/lib.rs:1168`, `:1197`, `:1320`): checked on receipt, counted across the chunks of one page.
- **FDB** (`crates/metadata-fdb/src/lib.rs:1817`, `:1860`, `:1955`): the refusal is returned, never retried.
- **Simulated stores** (`crates/dst/tests/support/mod.rs:234`, `:248`, `:288`, `:834`): sim-FDB refuses the write with 2103 before the resolver and the nemesis, and draws no randomness.
- **Conformance** (`crates/metadata-conformance/src/lib.rs:1752`, `:1837`, driven at `:1924`, `:1953`): both clauses marked `PROVISIONAL(#674)`; the broken stores are in `tests/demonstrated_red.rs`.

**Two departures from the brief, both from earlier rounds:**
- §3 step 3 asks that a `scan_page` with `limit` ≥ 4 carry A, B and C. The contract lets a page stop short, so the clause walks the cursor at limits 2, 4 and 5 instead. The redb test still checks that redb puts them all on one page.
- A refusal on write must also classify as `Terminal`. An error that invites a retry says the size is not the reason.

**If a review again says the clause rejects legal unordered scans:** only the rows a *refusal* carries must be in key order. Returned rows are sorted before comparison, and a store with unordered scans passes the whole suite (`demonstrated_red.rs:856`).

**Live FoundationDB.** I ran none. Rounds 2 and 3's reviewers both ran the shared contract live and it passed. The FDB store and the clauses are byte-identical since; `traits` changed by one comment. The PR's `fdb-conformance` run repeats it. The FDB and TiKV conformance tests that `cargo xtask ci` lists as passed are skips.

## Existing tests that had to change (from iteration 3)

Each read an over-ceiling value back through redb. None asserts less than before: where a test compared the oversized bytes, it still does, through a commit that requires exactly those bytes and writes nothing.

| Test | Change |
|---|---|
| `crates/core/src/metadata/placement_move.rs` | `snapshot` also compares the refused row's key and length; its bytes are checked before and after each move |
| `crates/metadata-redb/tests/redb_v4_compat.rs` | Dataset unchanged, 300,000-byte values included. Oversized records must be refused by key and length, then the current `redb` crate reads every record directly, byte for byte |
| `crates/custodian/src/vacated.rs` | Bytes compared by precondition |
| `crates/custodian/tests/oversized_value_readers.rs`, `unreadable_drain_record.rs`, `vacated_mark_settlement.rs` | Their read-back helpers, the same way |
| `crates/dst/tests/custodian.rs` | `refuse_oversized` is gone, because the simulated store refuses by itself |

No existing test had to change for the writer check.

## Findings to report, not patched

1. **No reader was missed, as far as the tests show.** I did not trace every `get` in the workspace.
2. **One error label differs.** `crates/core/src/staged_publication.rs:1121` reads a Complete's own segment group directly. A row there with wrong bytes ends as `SegmentMismatch`; an oversized one ends as the store's own error. Both take the same path afterwards.
3. **A refused `wyrd put` has already stored its data chunks**, because the record's length is known only at the commit. They stay under their pending leases, as after any failed commit. A check up front would need a second estimate of the record's size.

## Alternatives rejected

- **Refuse in redb's and TiKV's `commit`.** About 5 lines per store, and it would cover every writer. The brief rules out write-side changes to a shipped store, and sim-TiKV must keep accepting the write to exercise the read refusal.
- **Put the check in `checked_for_publication`.** It covers only the two creates (2 of 5 sites in `ops.rs`), and overwrites are where S3 clients replace a readable object.
- **Bound the `Content-Type` header at the gateway.** About 10 lines, but it misses the CLI case, where the chunk list alone passes the ceiling.
- **Split the rows by hand in each store.** The shared code is about 70 lines without comments; by hand it is roughly 135 over five stores, plus a count and a cursor in each.
- **Wrap every store in one refusing decorator** (roughly 50 lines). redb would have copied the value before the wrapper saw its length, which Design §2 rules out.
