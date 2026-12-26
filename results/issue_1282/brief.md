- **Slug:** metadata-read-value-ceiling
- **Track:** alpha
- **Defect:** a `MetadataStore` read hands its caller a value of any size. FoundationDB refuses
  values over 100,000 bytes on write, but redb has no limit and TiKV's is far higher, so one corrupt
  or hostile row is copied whole into every reader's heap. No caller can prevent it: a length check
  can only run after the copy.
- **Success criterion:** (a) on redb, a value of 100,001 bytes is refused by `get`, by `scan` over
  its prefix and by `scan_page` over its prefix, each with the typed error naming the key, while a
  value of exactly 100,000 bytes round-trips byte-identically. RED on this child's base, GREEN with
  the change. (b) The new conformance clause (Design §3) passes on every implementation `run_all`
  drives in `cargo xtask ci`: redb plain, and redb, sim-TiKV and sim-FDB under madsim. (c) The
  plain-redb legs of `crates/core/tests/oversized_value_readers.rs` and
  `crates/custodian/tests/oversized_value_readers.rs` (from child-1 and child-2) still pass, now that
  redb really refuses. (d) `cargo xtask ci` is green.
- **Falsifiability:** (a) goes RED on the plain cargo runner against
  `RedbMetadataStore::in_memory()`: redb accepts the value on commit and today's reads copy it out
  with no length check (`crates/metadata-redb/src/lib.rs:205`, `:217`, `:282`). (c) goes red if any
  containing reader was missed. The live FDB and TiKV conformance runs are env-gated and skip without
  a cluster (`WYRD_FDB_CLUSTER_FILE`, `WYRD_TIKV_PD_ENDPOINTS`), so those legs are off-Check. Their
  code is built here; say in `build-notes.md` what exercised it.
- **Invariant to restore:** no read returns a value over the ceiling, on any implementation, and a
  healthy key beside an oversized one is still delivered exactly once. Source: the trait's operational
  envelope, which already says a backend's limits "surface as `Err`"
  (`crates/traits/src/lib.rs:1326-1335`), and `scan_page` clause 4.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** on in-memory redb, commit a 100,001-byte value under `p:k`, then `get`, `scan` and
  `scan_page` it. All three return the value.
- **Scope:** the contract clause, its implementation in every backend and simulated store, and the
  shared conformance clause (Design §1-§4). / out of scope: reader changes (child-1 and child-2; a
  reader they missed is a finding to report, not to patch quietly); a byte budget on `scan_page`
  (follow-up issue); any write-side change; changing return types; redb's own transient page read;
  the coordination stores.
- **External dependencies:** none
- **Test file:** `crates/metadata-redb/tests/value_ceiling.rs` (NEW, `#![forbid(unsafe_code)]`, the
  patch's only added `*/tests/*.rs`). The error type and constant are already on this child's base,
  so the test may downcast. It must not name anything this child adds.
- **Difficulty:** high
- **Do model:** opus
- **Citations expected:** path:line on the target branch for every change. Peer for a shared clause:
  `contract_scan_page_limit_bounds_the_page` and `run_all`,
  `crates/metadata-conformance/src/lib.rs:1176`, `:1526-1548`.
- **Depends on:** 1280, 1281, 1311, 1312, 1303
- **Ordering note:** last of three, and the only one that changes production behaviour. Its PR must
  not merge before the other two: without them every containing reader stops on an oversized row.
- **Disposition hint:** new-feature

## Design

**§1. The contract clause** (`crates/traits/src/lib.rs:1247-1294`, plus the envelope prose at
`:1326-1335`, which now states the ceiling as contractual beside the `scan` cap and termination). The
constant and the typed error exist already.

- `get` of an oversized value is the typed error naming the key.
- `scan` meeting oversized values is the typed error carrying every oversized key and every
  admissible row, all from the one consistent cut (clause 4). It stays complete or fails loudly
  (clause 5). The `scan` cap counts oversized rows as rows, and `ScanCapExceeded` takes precedence.
- `scan_page` is the typed error carrying the page's admissible rows, its oversized keys and its
  `next`. The page rules hold over the **merged** key sequence: at most `limit` keys, in order,
  strictly after `after`, `next` the last merged key or `None`. A walker resumes from the carried
  `next` and loses no healthy row.
- A backend may refuse the value on **write** instead. The read clause then holds with nothing to do,
  provided the refusal is definite (§3).

**§2. Per store.**

- **redb** (`crates/metadata-redb/src/lib.rs:200-291`): check the length on the borrowed bytes before
  copying, so an oversized value is never copied, returned or accumulated.
- **TiKV** (`crates/metadata-tikv/src/lib.rs:1155`, `:1183`, `:1275`): TiKV stores values this large,
  and the client has already received the bytes, so the check runs on receipt. It bounds what is
  returned and accumulated. `scan_page` fills one page from several chunks; the counting rule holds
  across them.
- **FDB** (`crates/metadata-fdb/src/lib.rs:1794`, `:1831`, `:1898`): it cannot store one. Add the read
  check anyway, so the store holds the clause itself and not through its server's configuration. The
  refusal is final, never retried.
- **Simulated stores** (`crates/dst/tests/support/mod.rs`): each holds the clause, by refusing on
  write or on read.

**§3. Conformance.** One new clause in `run_all`, so every driver picks it up:

1. Commit keys A < B < C under one prefix in one batch. Then commit ceiling + 1 bytes under K, with
   A < K < B, **alone in its own batch**.
2. Whatever that commit returned, `get(K)` is `Ok(None)` or the typed error naming K, never
   `Ok(Some(_))`.
3. If it returned `Ok`: `get`, `scan` and `scan_page` are each the typed error naming K. `scan`
   carries exactly A, B, C. A `scan_page` with `limit` ≥ 4 carries A, B, C and the right `next`. A
   walk with `limit` = 2, resumed from each `next`, delivers A, B and C once each and names K once.
4. If it returned `Err`: that counts as a refusal only if it is **definite**. The same batch must
   return `Err` a second time, and the reads must show K absent (`scan` is A, B, C) or the typed error
   as in step 3. A commit error alone proves nothing, since it can mean the write was applied.
5. A value of exactly the ceiling round-trips byte-identically wherever it is accepted.

Mark the clause `PROVISIONAL(#674)` beside its definition. ADR-0044 requires that of a shared clause
whose decision is not ratified, and this one rests on the issue alone. The marker does not make the
clause optional.

Show that the clause can fail: a deliberately broken store in the suite's existing
`crates/metadata-conformance/tests/demonstrated_red.rs`.

**§4. Fallout to expect.**

- Existing tests that read an over-ceiling value back through redb now fail and must be updated. Two
  are known: `crates/core/src/metadata/placement_move.rs:457-480` takes a whole-store `scan(b"")`
  around an oversized row, and `crates/metadata-redb/tests/redb_v4_compat.rs:145-198`
  (`current_redb_reads_every_record_redb_v4_wrote`) reads back a dataset with 300,000-byte values
  (`:58`) through `get`, `scan` and `scan_page`. List each in `build-notes.md`. Never weaken what a
  test asserts.
- Comments that say this bound is still missing need correcting: `crates/core/src/metadata/resolve.rs`
  `:24-32` and `:218-222`.
- The living architecture document changes in the same PR (`AGENTS.md`, "Docs currency"):
  `docs/design/architecture/05-building-block-view.md:262` describes the store's read surface and
  needs the refusal, and `06-runtime-view.md:31` says a value's size is bounded only by "each
  backend's native value limit", which stops being the whole story.
- TiKV is a stood-down fallback (ADR-0042, #443): keep it buildable and holding the clause, and add
  nothing more there. FoundationDB is the production store.
- Not bounded, and the contract text should say so: redb reads a row's pages before its length is
  visible, and the TiKV client receives the value first. One bad row costs one transient read, not a
  retained copy per reader.
- Stores in the field: none. 0.1 Alpha is not tagged.

At sign-off, file the `scan_page` byte budget as a follow-up issue, and ask whether
`draining_servers` should report the rows it skips.

## STOP discipline

Draft only until Check sign-off. A draft PR may be opened for CI. It must not be marked ready.
