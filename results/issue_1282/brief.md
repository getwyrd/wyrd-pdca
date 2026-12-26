- **Slug:** metadata-read-value-ceiling
- **Track:** alpha
- **Defect:** a `MetadataStore` read hands its caller a value of any size. FoundationDB refuses
  values over 100,000 bytes on write, but redb has no limit and TiKV's is far higher, so one corrupt
  or hostile row is copied whole into every reader's heap. No caller can prevent it: a length check
  can only run after the copy.
- **Success criterion:** (a) on redb, a value of 100,001 bytes is refused by `get`, by `scan` over
  its prefix and by `scan_page` over its prefix, each with the typed error naming the key, while a
  value of exactly 100,000 bytes round-trips byte-identically. RED on this child's base, GREEN with
  the change. (b) The two new conformance clauses (Design §3), one in `run_all` and one in
  `run_all_cap_scoped`, pass on every implementation those drive in `cargo xtask ci`: redb plain, and
  redb, sim-TiKV and sim-FDB under madsim. sim-TiKV passes by refusing on **read**. (c) The
  plain-redb legs of `crates/core/tests/oversized_value_readers.rs` and
  `crates/custodian/tests/oversized_value_readers.rs` (from child-1 and child-2) still pass, now that
  redb really refuses. (d) `cargo xtask ci` is green. (e) The real TiKV and FDB stores compile and
  lint with their features on. `cargo xtask ci` skips those bodies, so run these four and quote each
  result in `build-notes.md`: `cargo clippy --tests` with `-p wyrd-metadata-tikv --features tikv`,
  `-p wyrd-server --features tikv,etcd`, `-p wyrd-metadata-fdb --features fdb` and
  `-p wyrd-server --features fdb,etcd` (`xtask/src/lib.rs:81-137`).
- **Falsifiability:** (a) goes RED on the plain cargo runner against
  `RedbMetadataStore::in_memory()`: redb accepts the value on commit and today's reads copy it out
  with no length check (`crates/metadata-redb/src/lib.rs:205`, `:217`, `:282`). (c) goes red if any
  containing reader was missed. The live FDB and TiKV conformance runs are env-gated and skip without
  a cluster (`WYRD_FDB_CLUSTER_FILE`, `WYRD_TIKV_PD_ENDPOINTS`), so those legs are off-Check. (e)
  shows only that their code compiles: all four commands passed on `afb103d` on this host at Plan.
  Check's gating `host-tikv` row repeats the two TiKV ones; no Check row compiles the FDB ones. The
  live FDB run comes with the PR, whose `fdb-conformance` workflow triggers on
  `crates/metadata-fdb/**`. The TiKV read check has no live run; say so in `build-notes.md`.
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
  (follow-up issue); any write-side change to a shipped store (the simulated FDB store gains the
  write limit the real one has, Design §2); changing return types; redb's own transient page read;
  the coordination stores.
- **External dependencies:** `typos`, `docs-renderer`, `openssl dev (pkg-config + libssl)`, `cmake (tikv-client build dep)`, `protoc (protobuf compiler)`, `libfdb_c loadable`, `fdb headers (bindgen)`
  - (a) to (c) need only the base toolchain. The first two serve the doc edits inside
    `cargo xtask ci`, the rest the feature builds of (e). All were present on this host at Plan.
- **Test file:** `crates/metadata-redb/tests/value_ceiling.rs` (NEW, `#![forbid(unsafe_code)]`, the
  patch's only added `*/tests/*.rs`). The error type and constant are already on this child's base,
  so the test may downcast. It must not name anything this child adds.
- **Difficulty:** high
- **Do model:** opus
- **Citations expected:** path:line on the target branch for every change. Peer for a shared clause:
  `contract_scan_page_limit_bounds_the_page` and `run_all`,
  `crates/metadata-conformance/src/lib.rs:1176`, `:1526-1548`.
- **Depends on:** 1280, 1281, 1311, 1312, 1303, 1326
- **Ordering note:** last of three, and the only one that changes production behaviour. Its PR must
  not merge before the other two: without them every containing reader stops on an oversized row.
  1326 goes first because both edit `crates/custodian/tests/vacated_mark_settlement.rs` (its `value`
  helper reads an oversized mark back through redb, which this change makes redb refuse) and
  `06-runtime-view.md`, and because it closes a loss of grace that starts from an unreadable mark.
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
- **Simulated stores** (`crates/dst/tests/support/mod.rs`): each refuses where the store it models
  does (`AGENTS.md:203`, test fidelity).
  - **sim-TiKV refuses on read** and still accepts the write, as TiKV does. That makes it the store
    that runs the mixed-read assertions of §3 beside redb. Two simulation fixtures also
    plant over-ceiling rows in it (`crates/dst/tests/custodian.rs:9183`, `:9471`), which a refusal on write
    would break.
  - **sim-FDB refuses on write**, as FDB does (`2103 value_too_large`): a definite error, never
    `CommitUnknownResult`, returned before the batch reaches the resolver or the nemesis and without
    drawing randomness, so existing seeds replay unchanged. This is a test model catching up with the
    store it models, not a new limit on a shipped one.

**§3. Conformance.** Two new clauses. The first goes in `run_all`, so every driver picks it up:

1. Commit keys A < B < C under one prefix in one batch. Then commit ceiling + 1 bytes under K, with
   A < K < B, **alone in its own batch**.
2. Whatever that commit returned, `get(K)` is `Ok(None)` or the typed error naming K, never
   `Ok(Some(_))`.
3. If it returned `Ok`: `get`, `scan` and `scan_page` are each the typed error naming K. `scan`
   carries exactly A, B, C. A `scan_page` with `limit` ≥ 4 carries A, B, C and the right `next`. A
   walk with `limit` = 2, resumed from each `next`, delivers A, B and C once each and names K once.
4. If it returned `Err`: that counts as a refusal only if it is **definite** and **about the size**.
   - An error that downcasts to `CommitUnknownResult` fails the clause, whatever `may_still_commit`
     says. No number of repeats or absent reads settles one: the batch may still land afterwards
     (`crates/traits/src/lib.rs:240-246`).
   - The same batch must return such a definite `Err` a second time, and the reads must show K absent
     (`scan` is A, B, C).
   - Step 5 then shows that the size was the reason.
5. On every store, the same batch with a value of exactly the ceiling under K then commits, and the
   value round-trips byte-identically through `get`, `scan` and `scan_page`.

The second goes in `run_all_cap_scoped`, which hands back a store whose cap is lowered to `cap`
(`LOWERED_SCAN_CAP`, 8), because `run_all` cannot lower one:

1. Commit `cap` − 1 small rows, then ceiling + 1 bytes under K, **alone in its own batch**, where K
   sorts before all of them. If the commit returns `Err`, hold it to step 4 above and stop there.
2. Exactly at the cap, `scan` is the typed value error naming K and carrying the `cap` − 1 rows, not
   `ScanCapExceeded`.
3. Commit one more small row. `scan` is now `ScanCapExceeded` with that `cap`, not the value error,
   though the admissible rows alone still fit.
4. A `scan_page` walk with `limit` = `usize::MAX` still delivers every small row once and names K
   once, with at most `cap` merged keys on each page.

Mark both clauses `PROVISIONAL(#674)` beside their definitions. ADR-0044 requires that of a shared
clause whose decision is not ratified, and these rest on the issue alone. The marker does not make
them optional.

Show that the clauses can fail, with deliberately broken stores in the suite's existing
`crates/metadata-conformance/tests/demonstrated_red.rs`, at least:

- one that returns oversized values;
- one that answers every oversized commit with `CommitUnknownResult { may_still_commit: true }` and
  never shows K to a read;
- one that counts only admissible rows toward the cap;
- one that reports the oversized value before it checks the cap.

**§4. Fallout to expect.**

- Existing tests that read an over-ceiling value back through redb now fail and must be updated. Two
  are known: `crates/core/src/metadata/placement_move.rs:457-480` takes a whole-store `scan(b"")`
  around an oversized row, and `crates/metadata-redb/tests/redb_v4_compat.rs:145-198`
  (`current_redb_reads_every_record_redb_v4_wrote`) reads back a dataset with 300,000-byte values
  (`:58`) through `get`, `scan` and `scan_page`. List each in `build-notes.md`. Never weaken what a
  test asserts.
- `crates/dst/tests/custodian.rs` reads the raw sim-TiKV store in its own assertions as well as
  through its refusing wrapper (`refuse_oversized`, `:9104`). Those raw reads now refuse too.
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

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Correct the conformance assertions before treating them as backend obligations — they reject legal unordered scans and short pages; three independent counterchecks reproduce the two defects (`crates/metadata-conformance/src/lib.rs:1742`, `crates/metadata-conformance/src/lib.rs:1753`, `crates/metadata-conformance/src/lib.rs:1841`; `reviewer-counterchecks.log:61`).; T3 Runtime — Decide whether simulation-only TiKV runtime evidence is sufficient for the stood-down fallback — no TiKV endpoint was configured, so native compilation does not establish live read refusal (`reviewer-environment.log:3`; `crates/metadata-tikv/tests/conformance.rs:27`; `brief.md:28`).; **The new shared clause fails a store the contract allows** (`crates/metadata-conformance/src/lib.rs:1751-1759`). This confirms T4's first blocking finding.; `crates/metadata-conformance/src/lib.rs:1752`: The new shared clause rejects legal short, non-terminal pages. With limit 4 or 5, a backend may return only `ceiling:a` with `next = Some(ceiling:a)`; the assertion at line 1753 fails before following that cursor. A page containing A and the oversized K also fails the subsequent whole-population comparison, although B and C remain reachable. The contract only imposes an upper bound (`crates/traits/src/lib.rs:1592`, `crates/traits/src/lib.rs:1621`), and the existing short-page regression explicitly preserves this freedom (`crates/metadata-conformance/tests/scan_page_demonstrated_red.rs:306`). Validate these limits through the existing `assert_walk_past` helper and add a ceiling-aware short-paging test double, so conforming backends remain accepted.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1282/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1282/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — T3 Runtime — Decide whether simulation plus native compilation sufficiently covers the retained TiKV fallback — no live TiKV endpoint was configured, so actual receipt and chunked-read refusal remain unexercised; live FDB conformance passed (`reviewer-environment.log:4`; `crates/metadata-tikv/tests/conformance.rs:27`; `reviewer-fdb-live.log:31`).. Deferred, not addressed here: 7 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — T3 Runtime — Decide whether simulation plus native compilation sufficiently covers retained TiKV — no live endpoint was configured, so actual receipt and internal-chunk refusal remain unexercised; live FDB conformance passed (`reviewer-environment.log:2`, `target/crates/metadata-tikv/tests/scan.rs:283`, `reviewer-fdb-live.log:43`).; `crates/metadata-redb/src/lib.rs:213` (also `crates/metadata-tikv/src/lib.rs:1168`): **Successful object publication can now leave an unreadable object.** `commit_create` builds a flat chunk map (`crates/core/src/write.rs:311`), and `create_leased` persists its encoding without checking its size (`crates/core/src/metadata/ops.rs:65`); publication validation checks shape only (`crates/core/src/metadata/inode.rs:212`). A valid large flat map can therefore commit successfully on redb/TiKV, while subsequent GET and DELETE fail at the newly introduced read ceiling. Guard the encoded inode before publication, reusing `flat_value_ceiling_crossed` (`crates/core/src/metadata.rs:650`), and cover successful publication followed by reading at the boundary. This confirms the frozen T4 finding; the brief's statement that no stores are deployed does not remove the failure for newly created objects.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1282/review-. Deferred, not addressed here: 7 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1282/review-
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
