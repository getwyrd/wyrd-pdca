# Adversarial review: issue 1282 (advisory)

Two findings stand. I built the server binary on the pre-fix base and with `patch.diff` applied, in a scratch clone, and ran both.

## Findings

- NEEDS-HUMAN [human] — **`wyrd put` can now acknowledge an object that can never be read back.** The change is at `crates/metadata-redb/src/lib.rs:211`; the unbounded writer is at `crates/server/src/cli/put_get.rs:44-49`.
  - **Cause:** `wyrd put` takes any `--chunk-size` and has no size limit. It goes through `write::write_new_object` (`crates/core/src/write.rs:553`), which writes one flat `inode:` record however many chunks there are. Only the gateway calls `admit_single_put` (`crates/server/src/lib.rs:316`, `:677`). redb still accepts the oversized write, and after this patch refuses to read it. The record is valid, not corrupt or hostile.
  - **Default flags:** `wyrd put` of an 800 MiB file prints `put ok … chunks=800` and exits 0. `wyrd get` then exits 1: `metadata read met 1 value(s) over the 100000-byte value ceiling … (first: inode:1, 105664 bytes)`. The base binary reads the same store back byte for byte.
  - **Small file:** a 1 MiB file with `--chunk-size 1024` fails the same way (132,158 bytes). On the base binary, put then get round-trips.
  - **Effect beyond that object:** I ran both custodians on one store holding a 182,334-byte root. The base one raised no warning. The patched one logged `unresolvable-chunk-map` for `inode:1`, and `marked reclamation stays stopped until the lap certifies`. An incomplete reference set also blocks all GC (`crates/custodian/src/gc.rs:1550-1555`, `:2742`). So one ordinary large `wyrd put` stops reclamation for the whole store.
  - **Unwarranted claim:** the envelope prose this patch rewrites still says the metadata model in `core` "writes small records and stays far inside" the limits (`crates/traits/src/lib.rs:1562-1563`). The brief treats an over-ceiling row as "corrupt or hostile". Neither holds for this path.
  - **Decision needed:** the brief puts write-side changes to a shipped store out of scope and does not mention this writer. Options: apply `max_single_put_bytes` in `write_new_object` or the CLI before this merges; or accept the gap for alpha with a tracked issue and corrected prose. I found no deferral marker for it in `write.rs`, `cli/store.rs` or `cli/put_get.rs`.

- NEEDS-HUMAN [impl] — **The new shared clause fails a store the contract allows** (`crates/metadata-conformance/src/lib.rs:1751-1759`). This confirms T4's first blocking finding.
  - **Problem:** at `limit` 4 and 5 the clause requires one `scan_page` call to return the oversized row and all three healthy rows. The same file says a page need not be full: "a short page carrying a cursor is conforming", and asserting otherwise "would fail a conforming store" (`:1213-1216`).
  - **Failing case:** redb behind a wrapper that caps each page at 2 rows. It passes `contract_scan_page_orders_by_raw_bytes`, `_cursor_is_exclusive`, `_limit_bounds_the_page` and `_no_skip_for_stable_keys`. It fails the new clause with `expected: [a, c, d] got: [a]`, although its cursor is correct.
  - **Fix:** use `assert_walk_past` at limits 4 and 5, as the next line already does at 2. Brief §3 step 3 words this as one page carrying A, B and C, so record the departure in `build-notes.md`.

## Gate adjudication

- **T4's second blocking finding is not warranted** (`crates/metadata-conformance/src/lib.rs:1742`, and `:1841` in the cap clause). It says `scan` order is unspecified, so the refusal's rows must be sorted before comparing. The clause compares `ValueCeilingExceeded::admissible`, which is documented as "in key order" for a `scan` as well (`crates/traits/src/lib.rs:362-363`). Where the clause compares a plain `scan` result it does sort (`:1687-1688`, `:1788-1789`). Reject it with that reason.

## Attempted and not refuted

- **Red→green** (`crates/metadata-redb/tests/value_ceiling.rs:75-141`): I re-ran it. With the patch, 5 of 5 pass. With only `crates/metadata-redb/src/lib.rs` reverted, 4 of 5 fail, each because the read returned the value, which matches `gate-logs/C4-verify.log`. They drive the real `RedbMetadataStore`. The fifth is the exact-ceiling boundary and is rightly green on both sides.
- **Simulated stores:** the redb, sim-TiKV and sim-FDB conformance tests all ran and passed in `gate-logs/C4-ci.log`, and each calls both runners (`crates/dst/tests/conformance.rs:35-80`).
- **sim-FDB write refusal** (`crates/dst/tests/support/mod.rs:838-850`): it returns before the resolver and the nemesis and draws no randomness. Checking preconditions first matches the real driver (`crates/metadata-fdb/src/lib.rs:1499-1514`).
- **Cap precedence and cursors:** redb, TiKV and FDB all count oversized rows towards both the cap and the page, and check the cap before raising the refusal. I found no input that skips a healthy row.
- **FDB feature build:** no Check row compiles it, so I ran clippy with `-D warnings` on `wyrd-metadata-fdb --features fdb` and `wyrd-server --features fdb,etcd`, both with `--tests`. Both are clean. The live FDB and TiKV legs remain unrun, as the brief states.
- **C5 mutants:** still pending in `check-gates.json`. I ran no sweep.

<!-- pdca:leaf-complete -->
