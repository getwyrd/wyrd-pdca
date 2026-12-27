# Build notes: issue 1282, no metadata read returns a value over the ceiling (iteration 3)

Base: `c3ef83f` on `main`. Line numbers are in the patched tree unless marked "base".

## Result

| Criterion | Result |
|---|---|
| (a) redb refuses 100,001 bytes on `get`, `scan`, `scan_page`; 100,000 bytes round-trips | Holds. 4 of 5 tests red without the fix, all 5 green with it |
| (b) both shared clauses on redb, and on redb, sim-TiKV and sim-FDB under madsim | Pass. sim-TiKV refuses on read, sim-FDB on write |
| (c) plain-redb legs of the two `oversized_value_readers.rs` files | Pass: core 72, custodian 123 |
| (d) `cargo xtask ci` | `xtask ci: all checks passed`, exit 0; 3,755 passed, 0 failed, 16 ignored |
| (e) the four feature-gated clippy commands | All exit 0, no warnings |
| Round 2's open finding: the TiKV read check had no live run | **It has one now.** Red without the fix, green with it, on a real TiKV 8.5.1 |

Criterion (e), on the final tree. Dependencies were already built, so the times are short.

| Command | Result line |
|---|---|
| `cargo clippy --tests -p wyrd-metadata-tikv --features tikv` | ``Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.50s``, exit 0 |
| `cargo clippy --tests -p wyrd-server --features tikv,etcd` | ``Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.58s``, exit 0 |
| `cargo clippy --tests -p wyrd-metadata-fdb --features fdb` | ``Finished `dev` profile [unoptimized + debuginfo] target(s) in 4.06s``, exit 0 |
| `cargo clippy --tests -p wyrd-server --features fdb,etcd` | ``Finished `dev` profile [unoptimized + debuginfo] target(s) in 12.90s``, exit 0 |

## What needs your decision

1. **On redb and TiKV, a write can succeed and never be readable again.** Those stores accept an oversized value and now refuse to return it, and nothing stops a writer from producing one.
   - Round 2 reproduced it with `wyrd put` of a 1 MiB file at `--chunk-size 1024`: `put ok`, then `wyrd get` failed on a 132,158-byte inode record. The base reads such an object back.
   - Round 2's adversary reports two more cases, which I have not repeated: a 900 MiB file at the default chunk size, and one S3 `PutObject` with a 100,500-byte `Content-Type`. The S3 case also makes listing that whole bucket fail.
   - TiKV was an assumption before. The live run shows it accepts the value and then refuses the read. FoundationDB refuses the write.
   - The writers are `crates/core/src/metadata/ops.rs:65` and `crates/server/src/cli/put_get.rs:109`. The existing check they could call is `flat_value_ceiling_crossed` (`crates/core/src/metadata.rs`).
   - The brief's scope covers no writer, so I did not patch this. Either land a writer bound before this merges, or accept it for alpha with a tracked issue. I would land the bound first.
2. **I added one test to the TiKV crate**, although the brief says to add nothing more there. It is test-only, and adapter code is unchanged from round 2. If you prefer the strict reading, drop the `crates/metadata-tikv/tests/scan.rs` hunk; nothing else depends on it.
3. **Follow-ups from the brief.** File the byte budget for `scan_page`, and decide whether `draining_servers` (`crates/custodian/src/desired_state.rs:168`) should report the rows it skips.
4. **Merge order.** Merge only after the other child PRs of #674; without them, readers stop at an oversized row.

## What changed since iteration 2

I started from iteration 2's patch, which the brief's carry-forward block cites. It passed every gate. Three files differ from it, and no production code does:

| File | Change |
|---|---|
| `crates/metadata-tikv/tests/scan.rs:282` | New live test, `an_oversized_row_counts_across_internal_chunks` |
| `crates/core/src/metadata.rs:612`, `:634` | Comment corrected: it called an over-wide record "a clean create failure" and "not a durability hazard", which this change makes false on redb and TiKV |
| `crates/core/tests/segmented_map_record.rs:629` | The same sentence, repeated in a test comment |

## The live TiKV run

`cargo xtask tikv-conformance` starts its cluster through the host's Docker daemon, which my sandbox is not given, so **I did not run that command**. Instead I downloaded PingCAP's own release binaries of the version the compose file pins (v8.5.1), checked both SHA-256 hashes against PingCAP's published manifest, and started them on loopback with the compose file's flags. I then ran the same four test binaries with the same arguments as `run_tikv_conformance_test` (`xtask/src/main.rs`), under a hard timeout.

| Run | Result |
|---|---|
| Shared suite, TiKV adapter at base | **Fails** on the new clause: "get met a value past the ceiling of 100000 bytes and answered Ok" |
| `conformance` (both shared runners, and the batch calibration) | 2 passed |
| `contention` | 3 passed |
| `scan`, the new test included | 3 passed |
| `deadline` | 1 passed |

None of them skipped.

**Why the new test is needed.** The shared clauses store a handful of rows, so they never cross TiKV's 1,024-key chunk. The brief (Design §2) requires the counting rule to hold across chunks, and nothing checked it. I broke the page loop so that it forgot, at each new chunk, the rows refused in earlier ones. The whole shared suite still passed live; only the new test failed. Two other mutants, a page and a scan that count only healthy rows, fail it too.

`cargo xtask ci` cannot run it: like the crate's other live tests it skips without a cluster. `cargo xtask tikv-conformance` picks it up with no further change.

**FoundationDB.** My sandbox cannot reach the cluster. Round 2's reviewer ran the shared contract live and it passed. The FDB store, `traits` and the shared clauses are byte-identical to that round, so the result still covers this patch. The PR's `fdb-conformance` run repeats it. The FDB and TiKV conformance tests that `cargo xtask ci` lists as passed are skips.

## Refuting the test

- **(a) Genuine red? Yes.** With `crates/metadata-redb/src/lib.rs` at base and everything else kept, `value_ceiling` has 4 failures, for example "get returned a value over the ceiling". The fifth test is the exact-ceiling control, green on both sides. I did the same for the TiKV adapter, live (above). Both files were restored and their hashes checked. Round 2 did it for the simulated stores, whose files have not changed since.
- **(b) Production path? Yes.** The named test drives the shipped `RedbMetadataStore` directly, and the live run drives the shipped `TikvMetadataStore` against a real server.
- **(c) Fixture includes the fault? Yes.** Each case commits a real 100,001-byte value between healthy rows into the store it then reads. The TiKV test puts one on each side of a chunk boundary.

Round 2's mutation sweep of the diff was not repeated, since no production code changed: 91 mutants, 87 caught, 1 did not build, 3 survived. Two survivors change only a fixture's filler bytes. The third differs only when a page returns a key twice, which another check rejects.

## What the patch changes

- **One shared split in the seam** (`crates/traits/src/lib.rs:686`, `:712`): `admit_value` for `get`, `ReadRows` for `scan` and `scan_page`, used by all five implementations as `page_limit` and `page_start` are. The contract gains clause 6 (`:1502`), and the envelope prose names the ceiling (`:1573`).
- **redb** (`crates/metadata-redb/src/lib.rs:213`, `:226`, `:293`): the length is checked on the borrowed bytes, before any copy.
- **TiKV** (`crates/metadata-tikv/src/lib.rs:1168`, `:1213`, `:1339`): checked on receipt. An oversized row counts across the chunks of one page (`:1325`, `:1347`).
- **FDB** (`crates/metadata-fdb/src/lib.rs:1417`, `:1472`, `:1817`, `:1860`, `:1955`): the refusal is returned outside the retry arm.
- **Simulated stores** (`crates/dst/tests/support/mod.rs:231`, `:243`, `:273`, `:848`): sim-FDB refuses the write with 2103 before the resolver and the nemesis, and draws no randomness.
- **Conformance** (`crates/metadata-conformance/src/lib.rs:1752`, `:1837`, driven at `:1924`, `:1953`): the two clauses, both marked `PROVISIONAL(#674)`. The broken stores are in `tests/demonstrated_red.rs`.
- **Docs**: `05-building-block-view.md:268`, `06-runtime-view.md:33`, `14-threat-model.md:114` and `:153`.

**Two departures from the brief, both from earlier rounds:**
- §3 step 3 asks that a `scan_page` with `limit` ≥ 4 carry A, B and C. The contract lets a page stop short, so the clause walks the cursor at limits 2, 4 and 5 instead (`:1786`). The redb test still checks that redb puts them all on one page.
- A refusal on write must also classify as `Terminal`. An error that invites a retry says the size is not the reason.

**One rejected finding.** If a review again says the clause rejects legal unordered scans: only the rows a *refusal* carries must be in key order, as `ValueCeilingExceeded::admissible` documents. Returned rows are sorted before comparison, and a store with unordered scans passes the whole suite (`demonstrated_red.rs:856`).

## Existing tests that had to change

Each read an over-ceiling value back through redb. None asserts less than before: where a test compared the oversized bytes, it still does, through a commit that requires exactly those bytes and writes nothing.

| Test | Change |
|---|---|
| `crates/core/src/metadata/placement_move.rs:33`, `:45` | `snapshot` also compares the refused row's key and length; its bytes are checked before and after each move |
| `crates/metadata-redb/tests/redb_v4_compat.rs:195` | Dataset unchanged, 300,000-byte values included. Oversized records must be refused by key and length, then the current `redb` crate reads every record directly, byte for byte |
| `crates/custodian/src/vacated.rs` | Bytes compared by precondition |
| `crates/custodian/tests/oversized_value_readers.rs`, `unreadable_drain_record.rs`, `vacated_mark_settlement.rs` | Their read-back helpers, the same way |
| `crates/dst/tests/custodian.rs` | `refuse_oversized` is gone, because the simulated store refuses by itself. The raw mark read treats a refused mark as one the mover does not replace, as it did an undecodable one |

Only comments changed in `resolve.rs`, `chunk_map.rs`, `crates/testkit/src/lib.rs`, `crates/core/tests/oversized_value_readers.rs` and `crates/core/tests/refused_value_outcomes.rs`.

## Findings to report, not patched

1. **No reader was missed, as far as the tests show.** I did not trace every `get` in the workspace.
2. **One error label differs.** `crates/core/src/staged_publication.rs:1121` reads a Complete's own segment group directly. A row there with wrong bytes ends as `SegmentMismatch`; an oversized one ends as the store's own error. Both take the same path afterwards.
3. **The paired reader legs now overlap.** "Plain redb" and "redb behind a refusing wrapper" now both refuse, so the wrappers could be removed later.

## Alternatives rejected

- **Extract TiKV's page loop so that the default gate can test it without a cluster.** It would move about 35 lines of a reviewed, stood-down adapter and still not show what a real server does. The live test took no adapter change.
- **Split the rows by hand in each store.** The shared code is about 70 lines without comments. The hand-written split in the test store takes 27 lines for the answer alone, so about 135 over five stores, plus a count and a cursor in each. It would also allow the counting and cursor mistakes that `demonstrated_red.rs` shows.
- **Wrap every store in one refusing decorator** (roughly 50 lines). redb would have copied the value before the wrapper saw its length, which Design §2 rules out.
- **Lower the 300,000-byte size in `redb_v4_compat`.** A one-word change, but the test would no longer show that large redb 4 values survive.
