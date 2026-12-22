# Design proposal — issue 674 / metadata-read-value-ceiling

> The Plan artifact for a change to a public trait contract (`MetadataStore`) and every
> implementation of it. Authored interactively at Plan on 2026-12-21, revised the same day after
> the plan review. Do reads ONLY this file and implements it; Check runs the regular gated check
> on the code.

- **Slug:** metadata-read-value-ceiling
- **Track:** alpha
- **Kind:** enhancement (design proposal)
- **Goal:** no `MetadataStore` read hands its caller a value larger than the store's value
  ceiling (100,000 bytes, FoundationDB's limit). Such a value is a typed `Err` naming the key.
  The `Err` from a `scan` or `scan_page` also carries every other row of the same read, so a
  reader that wants to go on has everything it had before except the oversized value. Every
  reader in the tree then treats the oversized row **exactly as it already treats an
  undecodable value under the same key**: the same branch, the same containment, the same
  operator signal. A reader that `?`s the read stops, as it stops today on a store error.
- **Success criterion:** (a) On redb, a value of 100,001 bytes is refused by `get`, `scan` over
  its prefix, and `scan_page` over its prefix, each with an `Err` whose `Display` names the
  key, while a value of exactly 100,000 bytes round-trips byte-identically. RED on `origin/main`
  (all three reads return the value), GREEN with the change. (b) The new shared conformance
  clause (Design §3) passes on every implementation `run_all` drives in `cargo xtask ci` (redb
  plain; redb, sim-TiKV, sim-FDB under madsim). (c) The reader tests of Design §4 pass: every
  changed reader handles an oversized row as it handles an undecodable one, loses no healthy
  row on either side of it (in the same page or the same `scan`), and the recovery behaviours
  §4 names (inode floor, staged protection, cursor restart) hold on redb. (d) `cargo xtask ci`
  green.
- **Falsifiability:** (a) goes RED deterministically on the plain cargo runner against
  `RedbMetadataStore::in_memory()`. redb accepts a 100,001-byte value on commit, and today's
  reads copy it out whole: `crates/metadata-redb/src/lib.rs:205` (`get`), `:217` (`scan`),
  `:282` (`scan_page`), each `Bytes::copy_from_slice(v.value())` with no length check. (b) and
  (c) are green on `origin/main`: the clause is new, and on `origin/main` an oversized row whose
  value does not decode already takes each reader's undecodable branch, which is exactly the
  outcome (c) asserts. So they are not the red. They guard the contract and the readers against
  regression under C4-ci: a change that lets the typed `Err` escape a containing reader turns
  its (c) test red. The live FDB and TiKV conformance runs are env-gated and skip cleanly
  without a cluster (`crates/metadata-fdb/tests/conformance.rs:28-40`, `WYRD_FDB_CLUSTER_FILE`;
  `crates/metadata-tikv/tests/conformance.rs:14-27`, `WYRD_TIKV_PD_ENDPOINTS`), so their legs
  are off-Check.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** no `Depends on` / `Conflicts with`. 560 edits the buffered PUT paths in
  `crates/core/src/write.rs` (above `:752`). This proposal edits `sweep_expired_leases` in the
  same file (`write.rs:752+`), a different function, so it is not declared as a conflict. 1264
  touches only `crates/telemetry/**`.
- **Scope:** the contract clause, its implementation in every backend, the shared conformance
  clause, and the reader-side handling that keeps every reader's current rule for an unreadable
  row (Design §1-§4). **Departure from the tracker (sign-off item, not settled here).** #674's
  "Out of scope" lists "Any caller-side change". This proposal changes callers, because without
  that one oversized `inode:`, `orphan:`, `pending:` or cursor row would fail every GC, restore,
  backfill, rebalance and reconstruction pass forever, where today each contains and reports
  it (see Alternatives). The Plan session of 2026-12-21 chose this; the human confirms or
  declines it at sign-off, and `build-notes.md` opens with it. If declined, the route is
  `iterate-plan`, not a rebuild. No reader moves from `scan` to `scan_page` or back, so no
  reader's snapshot changes: a `scan` reader keeps its single consistent cut (clause 4). /
  out of scope: a **byte budget on `scan_page`** (bounding a page in bytes as well as rows; a
  follow-up issue); any **write-side** change (FDB already refuses, core already budgets
  encodes at `crates/core/src/metadata.rs:510-567`); changing `get` / `scan` / `scan_page`
  return types; caller-side changes beyond Design §4 (the #649/#650/#651 work-bounding stays as
  it is); the `get_config` / coordination stores; redb's own transient page read of a row (see
  Impact); whether `draining_servers` should start surfacing what it skips.
- **Difficulty:** high (a public trait contract; three production backends and two simulated
  ones; the shared conformance suite; and about twenty readers across `wyrd-core` and
  `wyrd-custodian`)
- **Do model:** opus
- **External dependencies:** none for the binding criterion or the C4-ci legs. A live
  FoundationDB cluster and a live TiKV are needed only for the off-Check conformance legs
  (no detect command at Plan; optional, not required for accept).
- **Test file:** `crates/metadata-redb/tests/value_ceiling.rs` (NEW file,
  `#![forbid(unsafe_code)]`). It is the C4-verify discriminator for (a). It must call only API
  that exists on `origin/main`: assert `is_err()` and that the error's `Display` names the key,
  and write the sizes as literals (100,000 / 100,001), not the new constant or error type.
  C4-verify's red leg reverts every changed file except an added `*/tests/*.rs`, and a test
  naming a symbol the change adds cannot compile there (scored UNVERIFIABLE). Make it the
  patch's **only** added `*/tests/*.rs` file. Append the reader tests of (c) to the readers'
  existing test files instead (both `wyrd-core` and `wyrd-custodian` already have
  `wyrd-metadata-redb` as a dev-dependency). They are green on `origin/main`, so as added files
  they would muddy the red leg.
- **Citations expected:** Do must cite path:line on the target branch for every change. Peer
  for the typed error: `ScanCapExceeded`, `crates/traits/src/lib.rs:296-326` (a typed, downcastable
  error carrying the operator-facing context, defined once in `wyrd-traits` so every backend
  raises the same type, #516). Peer for a shared conformance clause wired into every driver:
  `contract_scan_page_limit_bounds_the_page` and `run_all`, `crates/metadata-conformance/src/lib.rs:1176`,
  `:1526-1545`. Peer for a reader's undecodable branch, which the oversized key must reach:
  `referenced_fragments`, `crates/custodian/src/gc.rs:1388-1406`.
- **Invariant to restore:** two parts, both over every implementation and every reader, not one
  module.
  1. **No read returns a value over the ceiling.** Source: the trait's own operational envelope,
     which already makes FoundationDB's 100 KB value limit the de-facto ceiling and says a
     backend's limits "surface as `Err`" (`crates/traits/src/lib.rs:1326-1335`). redb has no
     native limit, so today the envelope holds on write for FDB/TiKV and not at all on read.
  2. **An oversized row never turns a contained row into a stall, and never hides a healthy
     row.** C-1 (`docs/principles.md` §5; every state has an actor that exits it in bounded
     time) and ADR-0045 decision 3 as the custodian applies it: "a `?` here would fail the
     whole pass ... over one record — the stall decision 3 rules out"
     (`crates/custodian/src/gc.rs:1991-1996`). And `scan_page`'s no-skip clause
     (`crates/traits/src/lib.rs:1390-1398`): a healthy key beside an oversized one is still
     returned exactly once.

  Plan-exit gate: Scope names no mechanism. Guarding one module cannot satisfy part 1 (five
  implementations) or part 2 (readers in two crates).
- **Disposition hint:** new-feature
- **Plan-review response:** all six findings were taken and the brief revised in place. The
  error now carries the rest of the read (findings 2, 3, 6: no healthy row lost, the key
  reaches each reader's own branch, no `scan`→paging migration and so no snapshot question);
  §4 reclassifies the five `inode:` walks as containing readers (finding 1) and adds the `get`
  cursor readers (finding 4); the conformance clause no longer counts an unexplained commit
  error as success (finding 5); the tracker departure is now a named sign-off item (finding 6).

## Motivation

A `MetadataStore` read returns values already materialized: `get` → `Option<Bytes>`, `scan` /
`scan_page` → `Vec<(Vec<u8>, Bytes)>`. A caller sees a value's size only after the backend has
copied it out, so no caller can bound what one corrupt or hostile row makes it hold.
`MAX_VALUE_BYTES` (`crates/core/src/metadata.rs:510`) is an encode-side budget only; no reader
checks a length, and none could check before the copy. FoundationDB refuses values over
100,000 bytes on write. redb has no limit at all, so a bad `inode:`, `seg:`, `orphan:` or
`pending:` row on the embedded backend reaches every reader. #649's batched review hit this
three times ("`scan_page` materializes each full value before the later length check") and
correctly left it out of #649's scope: a per-caller check guards one function and leaves the
same hole in every other read. The bound has to live where the bytes are produced.

The 0.1 Alpha has not been tagged, so no deployed store needs migrating (see Impact).

## Design

**§1. One ceiling, defined once.** `wyrd-traits` defines the ceiling as a public constant,
100,000 bytes. A value of **exactly** the ceiling is admissible; one byte over is not (the
comparison core already uses, `crates/core/src/metadata.rs:563-567`). `wyrd_core::metadata::MAX_VALUE_BYTES`
becomes that same constant, so the encode-side budget and the read-side refusal cannot drift.
The trait's "Operational envelope" prose (`crates/traits/src/lib.rs:1326-1335`) is reworded to
state it as a contractual property alongside the `scan` cap and termination.

**§2. One typed error, defined once, carrying the rest of the read.** `wyrd-traits` defines a
typed error for an oversized value, modelled on `ScanCapExceeded`. Every backend raises this
same type, so one downcast works whatever store is wired in. It carries:
- every oversized key the read met, as **full key bytes** in key order, each with its value's
  length, and the ceiling;
- for `scan` and `scan_page`: every **admissible row** of the same read, in key order, the rows
  the read would have returned had the oversized keys been absent. For `scan` they come from
  the same consistent cut (clause 4);
- for `scan_page`: the page's `next`, computed with each oversized row **counted as a row of the
  page**. It uses up a slot of `limit`, and `next` is exactly what the page would have carried
  had the value been small. This matters: a short page means the prefix is exhausted
  (`crates/metadata-redb/src/lib.rs:274-295`, `page_cursor`), so an oversized row that did not
  count could end a walk early, which is a skip.

Its `Display` names the first oversized key, rendered lossily and injectively for operators
(e.g. `escape_ascii`, as `crates/core/src/metadata/paging.rs:36-42` does), and how many there
were. The carried rows are no more than the read would have returned anyway; the oversized
values themselves are never copied.

**§3. The contract clause, implemented in every backend.** A new numbered clause in the
`MetadataStore` contract (`crates/traits/src/lib.rs:1247-1294`):
- `get(key)` of an oversized value → `Err(<typed error>)` naming the key.
- `scan(prefix)` meeting one or more oversized values → `Err(<typed error>)` carrying every
  oversized key and every admissible row of the one cut. `scan` stays complete-or-fail-loud
  (clause 5): a caller that `?`s it stops, and the `Ok` result never silently lacks a row. The
  `scan` cap counts oversized rows as rows, and `ScanCapExceeded` takes precedence.
- `scan_page(prefix, after, limit)` meeting one or more oversized values → `Err(<typed
  error>)` carrying the page's admissible rows, its oversized keys and its `next`. Clauses 1-4
  of `scan_page` hold over the **merged** key sequence (admissible and oversized together): at
  most `limit` keys, ordered, strictly after `after`, `next` = the last merged key or `None`. A
  walker continues from the carried `next`, and no healthy row of the page is lost.
- A backend may instead refuse the value on **write** (FDB does). Then the read clause holds
  vacuously, provided the refusal is definite (see Conformance).

Per backend (read sites: redb `crates/metadata-redb/src/lib.rs:200-290`; FDB
`crates/metadata-fdb/src/lib.rs:1794`, `:1831`, `:1898`; TiKV `crates/metadata-tikv/src/lib.rs:1155`,
`:1183`, `:1275`; sim-FDB / sim-TiKV `crates/dst/tests/support/mod.rs`):
- **redb:** check the length on redb's borrowed `&[u8]` before copying it into `Bytes`, so
  the oversized value is never copied, returned, or accumulated into a `scan` result.
- **TiKV:** TiKV accepts values up to its raft entry limit (8 MiB by default), so oversized
  values are possible. The client has already received the bytes, so the check runs on
  receipt. What it bounds is what is returned and accumulated.
- **FDB:** a value over the limit cannot be stored. A read-side check is still added, so the
  backend holds the clause by itself rather than by its server's configuration.
- **Simulated stores:** each holds the same clause, whichever way it picks (write-refusal or
  read-refusal).

**Conformance.** A new clause in `crates/metadata-conformance/src/lib.rs`, added to `run_all`
(so every driver picks it up with no per-driver list):
1. Commit three ordinary keys A < B < C under one prefix in one batch, then commit a value of
   ceiling + 1 under a key K with A < K < B, **alone in its own batch** (so a refused batch
   cannot take the ordinary rows with it).
2. **Whatever that commit returned, the reads decide.** `get(K)` must be `Ok(None)` or an `Err`
   that downcasts to the typed error naming K. It must never be `Ok(Some(_))`.
3. If the commit returned `Ok`: `get`, `scan` and `scan_page` over the prefix must each be the
   typed error naming K. `scan`'s carried rows must be exactly A, B, C. A `scan_page` with
   `limit` ≥ 4 must carry A, B, C and `next` per §2. A `scan_page` walk with `limit` = 2,
   resumed from each carried or returned `next`, must deliver A, B and C each exactly once and
   name K exactly once.
4. If the commit returned `Err`: it counts as a write refusal only if it is **definite**.
   Committing the same single-put batch a second time must also return `Err`, and the reads must
   show K absent (`get` = `Ok(None)`, `scan` = `Ok([A, B, C])`) or the typed error as in step 3.
   An `Err` that does not repeat, or reads that show anything else, fail the clause. (A
   single-key put is idempotent, so the second commit is safe even if the first was an
   unknown-result that applied; `crates/traits/src/lib.rs:1301-1312`.)
5. Separately, a value of exactly the ceiling round-trips byte-identically on every
   implementation that accepts it.

**§4. Readers keep their rule.** The one rule: **an oversized row takes the branch an
undecodable value under the same key takes today**, and every admissible row of the read is
handled as before. The key is always in hand (§2), so every reader can apply its own key-based
logic. Three reader classes, as found at Plan:
- **Readers that `?` the read and stop.** Unchanged: the typed `Err` stops them as a store error
  does today.
- **Containing readers.** They decode each row, and on a decode failure they record or report
  that key and go on. On the typed error they handle the carried rows as usual and send each
  oversized key to that same branch. Found at Plan:
  - the five `inode:` walks, each a whole `scan`: `referenced_fragments`
    (`crates/custodian/src/gc.rs:1388-1406`, into `unresolvable`), restore's `committed_chunks`
    (`restore.rs:1399-1409`, upgraded in place "to contain it and keep reporting"),
    `backfill.rs:127` (`emit_unresolvable`, `incomplete += 1`), `rebalance.rs:343`
    (`contain`), `reconstruction.rs:686` (`reading.contain`);
  - the whole-`scan` `pending:` readers: `expired_pending_chunks` (`gc.rs:2003-2020`),
    restore's `pending_chunks` (`restore.rs:1546-1562`, which also **holds** the key's chunk),
    and `sweep_expired_leases` (`crates/core/src/write.rs:752-782`, into `skipped`);
  - the paged walks through the two `checked_page` helpers, which today pass the store's error
    straight up (`crates/custodian/src/gc.rs:2261-2290`; `crates/core/src/metadata/paging.rs:25-44`).
    A helper that logs and skips is **not** enough, because the consumers need the key for
    their own state. Each helper must hand the oversized keys to its caller in place in the
    walk, and check its page contract over the merged key sequence. The consumers, with what
    they must still do:
    - startup recovery's inode walk (`crates/core/src/metadata/ops.rs:795-835`): it reads the
      KEY "first and unconditionally" into the inode floor. An oversized `inode:<id>` must
      still raise the floor to `id`, and is named as an unaccounted row;
    - the staged protection class (`gc.rs:1500-1598`): an oversized owned entry whose key names
      its chunk **holds that chunk whole**. An oversized owned entry whose key does not parse,
      or an oversized `part:` record, makes the class **incomplete**, which protects the whole
      fleet (`gc.rs:1508-1511`);
    - every other custodian `checked_page` consumer: the `orphan:` ledger walk (`gc.rs:2245`),
      the orphan-identity walks (`orphan_identity.rs:1101`, `:1347`, `:1487`, `:1629`), the
      reaper's walks (`reaper.rs:755`, `:844`, `:1229`, `:1289`, `:1334`) and the retirement
      walks (`retirement.rs:789`, `:905`, `:1280`, `:1293`, `:1312`). Each takes the branch it
      already takes for an entry it cannot read, whether that is containing it or stopping;
      `build-notes.md` says which, per walk;
  - `crates/custodian/src/desired_state.rs:162-176` (`draining_servers`), which skips silently
    today. It keeps skipping.
- **`get` readers that recover from an unusable value.** The GC orphan cursor
  (`gc.rs:2083-2104`) and the retirement ledger cursor (`retirement.rs:873-885`) read with
  `get(...).await?`, then treat a damaged or oversized cursor as unusable: they name it,
  restart from the head, and rewrite it (`record_resume_point`, `gc.rs:2143-2154`, a blind
  put). With the new refusal the `?` would fire first and every later pass would fail the same
  way. On the typed error each must take its unusable-cursor branch instead.

  Do re-audits every `get`, `scan` and `scan_page` caller in `crates/core/src`,
  `crates/custodian/src` and `crates/server/src` whose code today does anything with an
  unreadable or unusable value other than `?`. `build-notes.md` lists each with its class and
  how it now handles the typed error. Any reader that fits none of the three classes is a
  NEEDS-HUMAN item in `build-notes.md`, not a silent choice.

  **Tests**, appended to each changed reader's existing test file, on
  `RedbMetadataStore::in_memory()`. The oversized value is 100,001 bytes that do not decode (so
  on `origin/main` it takes the undecodable branch, and the test is green there; see
  Falsifiability):
  - **equivalence:** for each changed containing reader, the run with an oversized row under
    key K gives the same classification as the run with a short undecodable value under K
    (same contained / unresolvable / held / skipped membership and counters; messages may
    differ), and the ordinary rows are handled as before;
  - **no healthy row lost:** for each paged consumer, one page with `limit` ≥ 3 holding healthy
    A, oversized B, healthy C handles A and C and names B. For each `scan` reader, healthy rows
    sit on both sides of the oversized one;
  - **startup floor:** an oversized `inode:<id>` with the highest id still sets the recovered
    floor to that id;
  - **staged protection:** an oversized owned entry under a parsing key holds that chunk; an
    oversized `part:` record makes the class incomplete;
  - **cursors:** an oversized GC orphan cursor and an oversized retirement cursor each restart
    the walk from the head and are rewritten. This mirrors leg H of
    `crates/custodian/tests/gc_ledger_walk.rs:954-979`, which runs on the `LedgerMeta` test
    double and so never meets the ceiling; leg H itself stays as it is.

## Alternatives considered

- **Per-caller length checks (status quo direction).** Rejected in #649 and here: the check
  runs after the allocation it is meant to prevent, and every other reader keeps the hole.
- **Return the oversized row in-band** (a per-row `Result` or an "unreadable" marker in the
  `scan` / `scan_page` item type). It gives walkers the same information §2's error carries,
  but it changes the return type of three trait methods across 153 `impl MetadataStore` blocks
  and every caller, and a caller that ignores the marker silently reads on. §2 keeps the
  signatures and makes ignoring it fail loud.
- **A bare `Err` with no carried rows** (this proposal's first draft). Rejected at plan review.
  `scan_page` would drop the healthy rows before the oversized one in the same page (resuming
  with `after = K` skips them), and a whole-`scan` reader could not step past K at all. Its only
  ways out were to stall or to move to paging, which gives up `scan`'s consistent cut.
- **Truncate or blank the value.** Rejected. It breaks clause 1 (values are stored and returned
  byte-identically), and a full-value precondition built from it would be wrong.
- **Omit the row from `scan` / `scan_page`.** Rejected. That is silent truncation, which clause
  5 forbids, and it breaks `scan_page`'s no-skip clause.
- **`Err` with no reader changes (the issue's literal scope).** Rejected at Plan on
  2026-12-21, subject to sign-off (see Scope). One bad `inode:`, `orphan:` or `pending:` row, or
  one bad cursor, would fail every GC, restore or retirement pass forever, where today it is
  contained and reported. That trades a memory risk for the permanent stall ADR-0045 decision 3
  and C-1 rule out.
- **Bound `scan_page` in bytes as well as rows.** It bounds a page's total, not one row's.
  Kept as a follow-up so this change stays one logical step.

## Impact & compatibility

- **Behaviour change:** a read of a value over 100,000 bytes, which today succeeds on redb and
  TiKV, now fails with the typed error. FDB is unchanged (it cannot store one). Readers in the
  tree see the same outcome as for an undecodable row.
- **Stores in the field:** none. 0.1 Alpha is not tagged. A pre-existing redb store holding an
  oversized row (only possible through corruption or a bypass of core's encode budget) would see
  that row refused, and each reader would handle it under §4.
- **Tests that write over-ceiling values through redb and read them back** will now fail and
  must be updated. C4-ci surfaces them; Do lists each one in `build-notes.md`.
  `crates/core/src/metadata/placement_move.rs:409-475` writes exactly `MAX_VALUE_BYTES`, which
  stays admissible.
- **What is not bounded:** redb reads a row's pages into memory before the length can be seen,
  and the TiKV client receives the value before the check. The seam bounds what is copied,
  returned and accumulated, which is what makes one bad row cost one transient read rather than
  a retained allocation per reader. A hard bound on redb's own page read would need redb
  changes and is out of scope.
- **Risk:** the main risk is a reader missed in §4's audit, whose `?` now turns a contained row
  into a stall. That is why the audit list is a required `build-notes.md` output and each
  changed reader gets an equivalence test.
- **Size:** this is a large slice (trait, five implementations, the suite, about twenty
  readers). If the driver's size guard holds it, the natural split is (1) §1-§3 plus the
  conformance clause and (2) §4's readers. They would have to land together (`Merges with`):
  (1) alone makes every containing reader stall on an oversized row.

## Open questions

1. Should `draining_servers` (`desired_state.rs:162-176`) start surfacing rows it skips? Out
   of scope here; raise a follow-up if the maintainer wants it.
2. The `scan_page` byte budget: file as a follow-up issue at sign-off.

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a
draft PR MAY happen during the cycle (useful for CI feedback). The PR MUST NOT be
marked ready before sign-off accepts.
