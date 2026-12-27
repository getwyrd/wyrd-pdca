# Build notes: issue 1282, no metadata read returns a value over the ceiling (iteration 2)

Base: `c3ef83f` on `main`. Line numbers are in the patched tree unless marked "base".

## Result

| Criterion | Result |
|---|---|
| (a) redb refuses 100,001 bytes on `get`, `scan`, `scan_page`; 100,000 bytes round-trips | Holds. 4 of 5 tests red without the fix, all 5 green with it |
| (b) both shared clauses on redb, and on redb, sim-TiKV and sim-FDB under madsim | Pass. sim-TiKV refuses on read, sim-FDB on write |
| (c) plain-redb legs of the two `oversized_value_readers.rs` files | Pass: core 72, custodian 123 |
| (d) `cargo xtask ci` | `xtask ci: all checks passed`, exit 0; 3,754 passed, 0 failed, 16 ignored |
| (e) the four feature-gated clippy commands | All exit 0, no warnings |

Criterion (e), on the final tree. The times are short because the dependencies were already built.

| Command | Result line |
|---|---|
| `cargo clippy --tests -p wyrd-metadata-tikv --features tikv` | ``Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.15s``, exit 0 |
| `cargo clippy --tests -p wyrd-server --features tikv,etcd` | ``Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.47s``, exit 0 |
| `cargo clippy --tests -p wyrd-metadata-fdb --features fdb` | ``Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.07s``, exit 0 |
| `cargo clippy --tests -p wyrd-server --features fdb,etcd` | ``Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.14s``, exit 0 |

## What needs your decision

1. **`wyrd put` can acknowledge an object that nobody can read back.** I reproduced it with this patch: `wyrd put` of a 1 MiB file with `--chunk-size 1024` printed `put ok … chunks=1024` and exited 0. `wyrd get` then exited 1: `metadata read met 1 value(s) over the 100000-byte value ceiling … (first: inode:1, 132158 bytes)`. The adversary saw the same with an 800 MiB file at the default chunk size, and saw the base read such a store back.
   - The gateway refuses such an object up front (`crates/server/src/lib.rs:316`). The CLI path does not (`crates/server/src/cli/put_get.rs:37`).
   - The brief rules out write-side changes, so I did not patch it. I did correct the contract sentence that said `core`'s records stay "far inside" the limits (`crates/traits/src/lib.rs:1569`).
   - The options are to bound the CLI write before this merges, or to accept it for alpha with a tracked issue.
2. **The TiKV read check has no live run.** It compiles and lints, and sim-TiKV runs the same shared code. No TiKV cluster ran the clause.
3. **Follow-ups from the brief.** File the byte budget for `scan_page`, and decide whether `draining_servers` (`crates/custodian/src/desired_state.rs:168`) should report the rows it skips.
4. **Merge order.** Merge only after the other child PRs of #674; without them, readers stop at an oversized row.

## What changed since iteration 1

I started from iteration 1's patch, which the brief's carry-forward block cites. The store code is unchanged. The rework is in the shared conformance clause, its test stores and the contract text.

**Finding 1, the clause rejected legal short pages: correct, fixed.**
- At limits 4 and 5 the clause wanted all rows on one page. The contract only bounds a page from above.
- It now walks the cursor at limits 2, 4 and 5 and judges the walk (`crates/metadata-conformance/src/lib.rs:1786`, `:1645`).
- This departs from the wording of brief §3 step 3 ("a `scan_page` with `limit` ≥ 4 carries A, B, C"). The redb test still checks that redb puts them all on one page (`crates/metadata-redb/tests/value_ceiling.rs:103`).
- New test stores that stop after one or two rows must pass the whole suite (`crates/metadata-conformance/tests/demonstrated_red.rs:849`). They failed against iteration 1's clause.

**Finding 2, the clause rejected legal unordered scans: not correct, so I kept the check and made the rule explicit.**
- The rows a `scan` *returns* may come in any order, and the clauses sort those. The compared rows are the ones a *refusal* carries, and the base already documents those as "in key order" (base `crates/traits/src/lib.rs:361`, `crates/core/src/metadata/stored_value.rs:164`).
- A store whose scans come back in reverse order but whose refusals are in key order passed iteration 1's clause unchanged. It is now a permanent test (`demonstrated_red.rs:856`).
- Sorting before comparing would have hidden a breach of that rule. Two of iteration 1's reviews said the same.
- Clause 6 and `scan`'s own doc now state the rule (`crates/traits/src/lib.rs:1502`). The check has its own message and two stores that fail it (`assert_refused_scan`, `lib.rs:1577`).
- If a review raises it again, this line records the rejection in `review-rejected.md`:
  `crates/metadata-conformance/src/lib.rs:1586 | BUG | admissible rows | ValueCeilingExceeded::admissible is documented in key order for a scan too; only returned rows are unordered, and a store with unordered scans passes (demonstrated_red.rs:856)`

**Also new:**
- Five more broken stores, 16 in all. They cover a scan or a page that alone returns the value, a page that drops the row silently, a refusal out of order, and a page that claims the prefix ends at the oversized row.
- Tests that `run_all` and `run_all_cap_scoped` really drive the new clauses (`demonstrated_red.rs:863`). Mutation testing had shown that nothing proved it.
- Two rows in the threat model (`docs/design/architecture/14-threat-model.md:114`, `:153`), which the security review found missing.

## Refuting the test

- **(a) Genuine red? Yes.** I put `crates/metadata-redb/src/lib.rs` back to base, kept everything else, and ran the tests:
  - `value_ceiling`: 4 failed, for example "get returned a value over the ceiling". The fifth is the exact-ceiling control, green on both sides.
  - `conformance`: `trait_contract` and `trait_contract_with_a_lowered_scan_cap` failed on the new clauses. `redb_v4_compat`: `current_redb_reads_every_record_redb_v4_wrote` failed.
  - The same with `crates/dst/tests/support/mod.rs`: the sim-TiKV and sim-FDB conformance tests failed, and three custodian simulation tests.
  - Both files were restored byte for byte, and the tests were green again.
- **(b) Production path? Yes.** The test drives the shipped `RedbMetadataStore` directly, with no wrapper.
- **(c) Fixture includes the fault? Yes.** Each case commits a real 100,001-byte value between healthy rows into the store it then reads.

Mutation testing on the diff (`wyrd-traits`, `wyrd-metadata-redb`, `wyrd-metadata-conformance`): 91 mutants, 87 caught, 1 did not build, 3 survived. Two only change the filler bytes of a fixture (`lib.rs:1535`). The third (`lib.rs:1631`, `<` to `<=`) differs only when a page returns a key twice, which the order check rejects either way.

**The live FoundationDB run could not be made here.** I tried it once. My sandbox cannot reach the cluster, and the first commit of an unrelated clause timed out (1031). Iteration 1's reviewer reports a live pass against the same store code. The clause has changed since, so the PR's `fdb-conformance` run is the check that counts. The FDB and TiKV conformance tests that `cargo xtask ci` lists as passed are skips.

## What the patch changes

- **One shared split in the seam** (`crates/traits/src/lib.rs:686`, `:712`): `admit_value` for `get`, `ReadRows` for `scan` and `scan_page`, used by all five implementations as `page_limit` and `page_start` are. The contract gains clause 6 (`:1502`) and the envelope prose names the ceiling (`:1563`).
- **redb** (`crates/metadata-redb/src/lib.rs:213`, `:221`, `:285`): the length is checked on the borrowed bytes, before any copy.
- **TiKV** (`crates/metadata-tikv/src/lib.rs:1168`, `:1197`, `:1320`): checked on receipt. An oversized row counts across the chunks of one page.
- **FDB** (`crates/metadata-fdb/src/lib.rs:1408`, `:1461`, `:1817`, `:1860`, `:1955`): the refusal is returned outside the retry arm.
- **Simulated stores** (`crates/dst/tests/support/mod.rs:234`, `:248`, `:288`, `:848`): sim-FDB refuses the write with 2103 before the resolver and the nemesis, and draws no randomness.
- **Conformance** (`crates/metadata-conformance/src/lib.rs:1752`, `:1837`, driven at `:1924`, `:1953`): the two clauses, both marked `PROVISIONAL(#674)`.
- **Docs**: `05-building-block-view.md:268`, `06-runtime-view.md:33`, and the threat model rows above.

**One rule is stricter than the brief.** A refusal on write must also classify as `Terminal`. An error that invites a retry says the size is not the reason. The contract text states this.

## Existing tests that had to change

Each read an over-ceiling value back through redb. None asserts less than before: where a test compared the oversized bytes, it still does, through a commit that requires exactly those bytes and writes nothing.

| Test | Change |
|---|---|
| `crates/core/src/metadata/placement_move.rs:476` | `snapshot` also compares the refused row's key and length; its bytes are checked before and after each move |
| `crates/metadata-redb/tests/redb_v4_compat.rs:195` | Dataset unchanged, 300,000-byte values included. Oversized records must be refused by key and length, then the current `redb` crate reads every record directly, byte for byte |
| `crates/custodian/src/vacated.rs:741` | Bytes compared by precondition |
| `crates/custodian/tests/oversized_value_readers.rs:774` | The helper that lists all rows compares each refused row's bytes by precondition |
| `crates/custodian/tests/unreadable_drain_record.rs:306` | The `stored` helper, the same way |
| `crates/custodian/tests/vacated_mark_settlement.rs:659` | The `value` helper, the same way |
| `crates/dst/tests/custodian.rs:9105`, `:9528`, `:9646` | `refuse_oversized` is gone, because the simulated store refuses by itself. The raw read at `:9646` treats a refused mark as one the mover does not replace, as it did an undecodable one |

Only comments changed in `resolve.rs`, `chunk_map.rs`, `crates/testkit/src/lib.rs`, `crates/core/tests/oversized_value_readers.rs` and `crates/core/tests/refused_value_outcomes.rs`.

## Findings to report, not patched

1. **No reader was missed, as far as the tests show.** I did not trace every `get` in the workspace.
2. **One error label differs.** `crates/core/src/staged_publication.rs:1121` reads a Complete's own segment group directly. A row there with wrong bytes ends as `SegmentMismatch`; an oversized one ends as the store's own error. Both take the same path afterwards.
3. **The paired reader legs now overlap.** "Plain redb" and "redb behind a refusing wrapper" now both refuse, so the wrappers could be removed later.

## Alternatives rejected

- **Split the rows by hand in each store.** The shared code is about 70 lines without comments. The hand-written split in the test store takes 27 lines for the answer alone, so about 135 lines over five stores, plus a count and a cursor in each. It would also allow the counting and cursor mistakes that `demonstrated_red.rs` shows.
- **Wrap every store in one refusing decorator** (roughly 50 lines). redb would have copied the value before the wrapper saw its length, which Design §2 rules out.
- **Lower the 300,000-byte size in `redb_v4_compat`.** A one-word change, but the test would no longer show that large redb 4 values survive.
