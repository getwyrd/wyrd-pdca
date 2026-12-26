# Build notes: issue 1282, no metadata read returns a value over the ceiling

Base: `c3ef83f` on `main`. Unless marked "new", line numbers are on that base.

## Result

| Criterion | Result |
|---|---|
| (a) redb refuses 100,001 bytes on `get`, `scan`, `scan_page`; 100,000 bytes round-trips | Holds. 4 of 5 tests red on base, all 5 green now |
| (b) two shared clauses on redb, and redb, sim-TiKV, sim-FDB under madsim | Pass. sim-TiKV refuses on read, sim-FDB on write |
| (c) plain-redb legs of the two `oversized_value_readers.rs` files | Pass. The custodian file's own inspection helper had to change (below) |
| (d) `cargo xtask ci` | `xtask ci: all checks passed`, exit 0; 3,744 tests passed, 0 failed, 16 ignored |
| (e) four feature-gated clippy commands | All exit 0 (below) |

Criterion (e), run on the final tree. Each ended with ``Finished `dev` profile [unoptimized + debuginfo] target(s)``, exit 0, no warnings:

| Command | Result |
|---|---|
| `cargo clippy --tests -p wyrd-metadata-tikv --features tikv` | finished in 0.54s, exit 0 |
| `cargo clippy --tests -p wyrd-server --features tikv,etcd` | finished in 2.53s, exit 0 |
| `cargo clippy --tests -p wyrd-metadata-fdb --features fdb` | finished in 0.44s, exit 0 |
| `cargo clippy --tests -p wyrd-server --features fdb,etcd` | finished in 2.25s, exit 0 |

The times are short because an earlier run the same day had built the dependencies.

The first `cargo xtask ci` run failed two checks for lack of network: `render_site.py` fetches Mermaid from `cdn.jsdelivr.net`, and `cargo deny fetch db` clones from `github.com`. I declared those two hosts and ran the whole gate again. The result above is that second run.

## What was not verified

- **The TiKV read check has no live run.** It compiles and lints, and sim-TiKV runs the same shared split. No TiKV cluster ran the clause.
- **The FoundationDB store has no live run here.** The `fdb-conformance` workflow triggers on `crates/metadata-fdb/**`, so it comes with the PR. It is also the first check that a real server answers an oversized put with a definite, terminal error, as the clause requires.

## Refuting the test

- **(a) Genuine red? Yes.** I put `crates/metadata-redb/src/lib.rs` back to base, kept everything else, and ran the tests:
  - `value_ceiling`: 4 failed, for example "get returned a value over the ceiling". `a_value_of_exactly_the_ceiling_round_trips` passed; it is the control and is green on base too.
  - `conformance`: `trait_contract` and `trait_contract_with_a_lowered_scan_cap` both failed on the new clauses.
  - `redb_v4_compat`: `current_redb_reads_every_record_redb_v4_wrote` failed.
  - Before any production edit, `value_ceiling` alone on the untouched base gave the same 4 failures.
  - I did the same with `crates/dst/tests/support/mod.rs`. `sim_tikv_backend_passes_shared_contract` and `sim_fdb_backend_passes_shared_contract` failed, and so did three custodian simulation tests that need the store to refuse.
- **(b) Production path? Yes.** The new test drives the shipped `RedbMetadataStore` and `wyrd-traits` directly, with no wrapper.
- **(c) Fixture includes the fault? Yes.** Each case commits a real 100,001-byte value, between healthy rows, into the store it then reads.

## What changed

- **One shared split in the seam** (`crates/traits/src/lib.rs:652`): `admit_value` for `get`, `ReadRows` for `scan` and `scan_page`. This follows `page_limit`, `page_start` and `page_is_full`: one decision, shared by five implementations. The contract gains clause 6 (`:1384`), and the envelope prose (`:1417`) names the ceiling as contractual and says what is not bounded.
- **redb** (`crates/metadata-redb/src/lib.rs:205`, `:217`, `:282`): the length is checked on the borrowed bytes, before any copy.
- **TiKV** (`crates/metadata-tikv/src/lib.rs:1163`, `:1207`, `:1329`): checked on receipt, after the transaction is rolled back. An oversized row counts across the chunks of one page.
- **FDB** (`crates/metadata-fdb/src/lib.rs:1408`, `:1457`, `:1800`, `:1840`, `:1928`): the refusal is returned outside the retry arm.
- **Simulated stores** (`crates/dst/tests/support/mod.rs:227`, `:257`, `:367`, `:792`): sim-TiKV refuses on read. sim-FDB refuses the write with 2103 before the resolver and the nemesis, and draws no randomness.
- **Conformance** (`crates/metadata-conformance/src/lib.rs:1510`, `:1545`, `:1573`): the two clauses, both marked `PROVISIONAL(#674)`. `tests/demonstrated_red.rs:543` has 11 broken stores, each caught, and shows that they pass ten of the clauses that store only small values.
- **Architecture docs**: `05-building-block-view.md:268` and `06-runtime-view.md:33`. The brief gave `:262` and `:31`; the lines had moved.

**One rule is stricter than the brief.** A refusal on write must also classify as `Terminal`. The brief asks for "definite and about the size", and an error that invites a retry says the size is not the reason. The contract text states this.

## Existing tests that had to change

Each of these read an over-ceiling value back through redb. None asserts less than before. Where a test compared the oversized bytes, it still does: a commit that only requires those exact bytes, and writes nothing, succeeds only if the store holds them.

| Test | Change |
|---|---|
| `crates/core/src/metadata/placement_move.rs:457` | `snapshot` also compares the refused row's key and length; the row's exact bytes are checked before and after each move |
| `crates/metadata-redb/tests/redb_v4_compat.rs:145` | Dataset unchanged, 300,000-byte values included. Smaller records are compared byte for byte as before; oversized ones must be refused by key and length; then the current `redb` crate reads every record directly, byte for byte |
| `crates/custodian/src/vacated.rs:737` | Bytes compared by precondition |
| `crates/custodian/tests/oversized_value_readers.rs:780` | The helper that lists all rows after a run compares each refused row's bytes by precondition |
| `crates/custodian/tests/unreadable_drain_record.rs:304` | The `stored` helper, the same way |
| `crates/custodian/tests/vacated_mark_settlement.rs:657` | The `value` helper, the same way |
| `crates/dst/tests/custodian.rs:9104`, `:9675` | `refuse_oversized` is gone, because the simulated store refuses by itself. The wrappers still log a refused read. The raw read at `:9675` treats a refused mark as one the mover does not replace, as it did an undecodable one |

Only comments changed in `crates/core/src/metadata/resolve.rs:25` and `:225`, `crates/core/src/metadata/chunk_map.rs:324`, `crates/custodian/src/vacated.rs:68`, `crates/testkit/src/lib.rs`, `crates/core/tests/oversized_value_readers.rs` and `crates/core/tests/refused_value_outcomes.rs`.

## Findings to report, not patched

1. **No reader was missed, as far as the tests show.** I also searched `core`, `custodian` and `server` for reads that bypass the shared `value_at` / `rows_under` / `page_under` helpers, and read the direct scans plus a sample of the `get`s. They fail on a refused value as they fail on an undecodable one. I did not trace every `get`.
2. **One error label differs.** `crates/core/src/staged_publication.rs:1130` reads a Complete's own segment group directly. A row there with wrong bytes ends as `Stop::Publication(SegmentMismatch)`; an oversized one ends as `Stop::Store` (`crates/core/src/multipart/complete.rs:1713`). Both take the same path: no other round, and one release.
3. **The paired legs now overlap.** In the reader tests, "plain redb" and "redb behind a refusing wrapper" now both refuse. No test drives a reader with oversized bytes that a store *returned* any more, for example the first over-ceiling arm of `segment_value` in `resolve.rs`. No shipped store can do that now. The wrappers could be removed later.
4. **`test_double_scan_page`** (`crates/testkit/src/lib.rs:871`) pages over a double's `scan`, so a refusal carries the whole scan's rows with no cursor. No test relies on it. I documented it and did not change it.

## Alternatives rejected

- **Split the rows by hand in each store.** The shared code is about 70 lines without comments. The hand-written split in the conformance suite's own test store is 27 lines for the answer alone, so about 135 lines over five stores, plus a count and a cursor in each. It would also make possible the counting and cursor mistakes that `demonstrated_red.rs` shows.
- **Wrap every store in one refusing decorator.** About the size of the test wrappers (roughly 50 lines), but redb would have copied the value before the wrapper saw its length, which Design §2 rules out.
- **Lower the 300,000-byte size in `redb_v4_compat`** (`:58`). A one-word change, but the test would no longer show that large redb 4 values survive.
- **One shared "holds exactly these bytes" helper in `wyrd-testkit`.** It would replace five local helpers of 4 to 20 lines, but that crate is linked into the shipped `wyrd` binary (`crates/testkit/src/lib.rs:849`), so I kept them local.

## For sign-off

- File a follow-up issue for a **byte budget on `scan_page`**. A page can still hold up to its row limit in values of 100,000 bytes each.
- Decide whether **`draining_servers`** (`crates/custodian/src/desired_state.rs:168`) should report the rows it skips. It returns only readable records. The rebalance loop does name the unreadable ones.
- Merge only after the other child PRs of #674: without them, readers stop at an oversized row.
