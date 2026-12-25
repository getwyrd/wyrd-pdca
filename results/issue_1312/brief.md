# Brief — issue 1312 / refused-value-answers-as-damaged

- **Slug:** refused-value-answers-as-damaged
- **Track:** alpha
- **Defect:** a store may refuse to return a value over 100,000 bytes. Four readers give that a
  different outcome from a value they can read but not decode, although both mean "this row is
  damaged". Each reads with a plain `get` or `scan` and passes the refusal on as a store fault:
  1. **part commit:** `crates/core/src/multipart/commit.rs:1515`, the first session read after a
     commit answered `Conflict`. What it finds is ignored, yet a refusal ends the attempt;
  2. **staging:** `crates/core/src/multipart/stage.rs:1708`, `:1728` and `:2366` (the attempt's own
     slot), `:2377` and `:2398` (its owned entry), read after a batch that did not land;
  3. **create:** `crates/core/src/multipart/create.rs:672`, the admission ledger. The refusal ends
     the create before the bucket is judged;
  4. **bucket delete:** `crates/server/src/container_delete.rs:224`, the scan of the upload sessions.
     One refused session anywhere fails the whole scan.
- **Success criterion:** each reader gives one outcome for a refused value and for a damaged one.
  `crates/core/tests/refused_value_outcomes.rs` passes, RED on the base and GREEN with the change. It
  runs each case on in-memory redb behind a wrapper that refuses values over the ceiling and on plain
  in-memory redb, with 100,001 bytes that do not decode, and expects on both:
  (a) **part commit:** the session is oversized only at that first read and repaired right after. The
  part is `Committed`;
  (b) **staging, slot:** a batch of unknown outcome did not land, the slot is oversized and the
  session is deleted. The answer is `Refused(NoSuchUpload)`, not in doubt. With the session
  unchanged, it is `Stop::SlotLost` with nothing in doubt. Both are shown for a renewal and for an
  intent;
  (c) **staging, entry:** the owned entry is oversized at the re-read after the slot showed the batch
  had landed: `Stop::EntryLost`, nothing in doubt. It is oversized at the re-read after the session
  moved: the moved session's answer;
  (d) **create:** the bucket is missing and the ledger oversized: `Refused(NoSuchBucket)`. The bucket
  is there and the ledger oversized: the create stops with `CreateError::Ledger` and writes nothing.
  For (4), new cases in the `tests` module of `container_delete.rs` show, on both stores: a live
  upload in the bucket that sorts before the oversized session gives `NotEmpty`; an oversized session
  that sorts first, or with no live upload beside it, is an error that names its key; no fence is left
  in either case. One more case guards what must not change: a refusal of that scan which names a key
  outside `mpu:`, with a live upload of the bucket among its readable rows, is answered with the
  store's own error, not `NotEmpty`, and no fence is left. `cargo xtask ci` is green.
- **Falsifiability:** RED on the plain cargo runner: on the base, the refusing-store leg of each core
  case returns a store error where the plain-redb leg already gives the expected answer. The
  bucket-delete cases sit beside the code (`container_delete` is a private module), so the verify gate
  cannot show their red. C4-ci runs them, and Do must show them failing with the production change
  removed and quote that in `build-notes.md`. The outside-`mpu:` case is green on the base; Do must
  show it failing with `rows_under` used as it is today, and quote that too.
- **Production reach:** no shipped store refuses a value yet; only the test wrappers do. #1282 makes
  the stores refuse. Until then this changes nothing in production.
- **Invariant to restore:** a refused value and a damaged value under the same key have the same
  outcome in every reader that does more than stop on a damaged one. A refusal is a fault of the row,
  not of the store. Sources: the module contract at
  `crates/core/src/metadata/stored_value.rs:3-8`; ADR-0045 decision 3; the audit table in the issue.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** shares no file with 1303 or 1311, so it can be built beside either. #1282
  depends on it.
- **Surfaces:** data
- **Difficulty:** medium
- **Scope:** the different outcome in the four readers above; all four are fixed and none is
  accepted as it is. It includes making `rows_under` keep its module's contract (Notes for Do),
  which the bucket delete needs. / out of scope: reads where both kinds of value already stop with the same doubt
  and only the reported cause differs (`stage.rs:1798` and `:2354`, `commit.rs:1516-1517` and
  `:1405-1406`); the custodian's readers; making stores refuse (#1282); any change to what a damaged
  value does today; seeded coverage of the bucket fence (#1226, already marked in
  `container_delete.rs`).
- **Repro instruction:** in the issue, one per reader, on a store that refuses values over 100,000
  bytes. The wrapper at `crates/core/tests/oversized_value_readers.rs:121-183` is such a store, and
  `Changing` (`:188-350`) lands a change between two reads.
- **External dependencies:** none
- **Test file:** `crates/core/tests/refused_value_outcomes.rs` (NEW). It must be the only file this
  patch adds under any `tests/` directory: the verify gate runs every added one as a test of its own,
  a shared helper module included. So it carries its own small store wrapper. It must not name a
  symbol this patch adds, or the red leg will not compile.
- **Citations expected:** path:line on the target branch for every change. Peers that already do this:
  `read_own` (`create.rs:615`) and the two reads above the ledger's (`create.rs:670-671`) through
  `value_at`; `judge_slot` (`commit.rs:792`) through `StoredValue::is` and `record`; `draining`
  (`stage.rs:1121`) through `rows_under`, which returns refused rows in key order.
- **Prior-art check (triage cycles):** searched by file path (the four files) in merged history, open
  PRs and closed unmerged PRs, on `bd13ee0`. No earlier attempt. `stored_value.rs`, added in revision, was
  checked in merged history and open PRs only: #1280 and #1281 wrote it, and nothing open touches it. #1280 found these and left them for a
  follow-up; the code is unchanged since the issue's `00e8c93`.
- **Disposition hint:** likely-fix

## Decision this brief makes

**Fix all four.** The helpers already exist and each fix is a few lines, so documenting an exception
would cost about as much as removing it. Staging matters most: a refused slot leaves a client's upload
"in doubt" when the records already settle it.

## Notes for Do

- Any other error, and a refusal that names a different key, is still a store fault and must still
  stop the call as today. `value_at` tells them apart. **`rows_under` does not:** it never compares a
  refused key with the prefix it asked for (`crates/core/src/metadata/stored_value.rs:162-168`,
  `:195-199`), although its module doc promises that a refusal which "does not name what was read"
  passes through unchanged (`:6-8`). Make it keep that promise: if any refused key is outside the
  prefix, the store's own error comes back unchanged. Extend
  `only_a_refusal_that_names_what_was_read_is_a_value` in that file. Every caller gains the check,
  and only a store that breaks its contract meets it.
- Leave `page_under` as it is. `checked_page` already refuses a row outside the prefix by name, and a
  test there pins that.
- **Why a refused slot or entry settles the doubt:** it is not the bytes this attempt last put, so no
  batch that required those bytes can land. That is the argument the code makes today for a damaged
  one. Say it where the staging reads change, and keep the order of the reads.
- Create reads the ledger before the bucket. Only the order of judging matters, so keep the reads.
- The module comment of `crates/core/tests/oversized_value_readers.rs` names "a create whose admission
  ledger is" as a case where the two causes differ. That stops being true, so correct it. Do not
  weaken what any existing test asserts.
- No statement in the architecture document should change. If you find one that does, update it in the
  same PR.

## STOP discipline

Draft only until Check sign-off. A draft PR may be opened for CI. It must not be marked ready.

Plan-review response: accepted. The claim about `rows_under` was wrong; the brief now has it fixed and
adds the negative case.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Make the specified bucket-delete precedence hold for every permitted scan order and add a descending-order regression — identical rows still yield NotEmpty when refused but an error when readable; `patch.diff:960`, `crates/traits/src/lib.rs:1441`, `reviewer-ordering.log:11`.; `crates/server/src/container_delete.rs:226`: on a store whose `scan` is not in key order, a refused session and a damaged one still get different answers. This is the T4 batch-review blocker, and it is correct. The trait leaves `scan` order unspecified (`crates/traits/src/lib.rs:1442-1443`). `rows_under` keeps the store's order on `Ok` (`crates/core/src/metadata/stored_value.rs:168`) and merges by key only on a refusal (`:176`). I ran `delete_held` on a wrapper that returns `scan` in descending order. The answers come out swapped:; `crates/server/src/container_delete.rs:224`: Replacing this scan with `rows_under` does not enforce the new key-order precedence. `MetadataStore::scan` explicitly leaves order unspecified (`crates/traits/src/lib.rs:1442`), and the successful branch preserves that order (`crates/core/src/metadata/stored_value.rs:130`), while refusals merge their rows by key. For a live upload whose key sorts before an oversized session, a valid descending scan encounters the damaged bytes first and returns an invalid-record error; refusing that same value instead puts the live upload first and returns `NotEmpty`. Thus the changed reader still gives different outcomes for the same damage on a conforming backend. Sort the collected session rows by key before judging them, and add a descending-scan regression for both readable and refused oversized values; the new redb fixtures always supply sorted scans and miss this case.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1312/review-. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1312/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: The four readers are correct: keep that work and its tests as they are. The human decided that what must be fixed before #1282 is fixed in this patch, not in a follow-up. This extends the brief's scope and success criterion by the item below. Line numbers are base `bd13ee0`. **What to add: a second read of the bucket gives one outcome for a refused and an undecodable value.** `BucketPin::read_name` (`crates/core/src/metadata.rs:249-250`) reads the bucket record and its creation identity with a plain `get`, so a refusal of either ends the caller as a store fault. An undecodable value is only compared with what the caller read first. Three callers read the bucket again after a commit that lost, and all three differ: 1. **Create:** `crates/core/src/multipart/create.rs:673`, judged at `:411-417`. Expected on both stores after a `Conflict`, or an unknown outcome with `may_still_commit: false`: `Refused(NoSuchBucket)`. 2. **Complete:** `crates/core/src/multipart/complete.rs:1766`, judged at `:1773`. Expected on both after a flip that lost: `Refusal::NoSuchBucket`, with the fence released, as an undecodable record gives today. 3. **Object PUT:** `container_lost`, `crates/server/src/lib.rs:561`, called by `lost_write` (`:496`). A refused record is still a record, so the bucket is not lost. Expected on both: `GatewayError::Conflict`, as an undecodable record gives today. **What must not change:** - A FIRST read that meets a refused bucket record or creation identity still stops with the store's error: there are no bytes to require in a commit. Never treat a refused value as absent, and never build a precondition from one. - Any other store error, and a refusal that names another key, still stops the call as today. - What an undecodable value does today, and the doubt rules: a batch that may still commit stays in doubt. **Tests:** cover the bucket record and the creation identity, each on the refusing store and on plain redb. Create and Complete go in `crates/core/tests/refused_value_outcomes.rs`, still the only file added under `tests/`. The server case goes beside the code; show it failing with the production change removed and quote that in `build-notes.md`. Add a guard that a first read of a refused bucket record still stops with the store's error. **Also fix:** the doc of `Unsettled::Ledger` (`create.rs:159`) must say it covers a ledger the store refuses, as `CreateError::Ledger` now does. **Leave alone:** what staging does with a damaged slot (`SlotLost`, nothing in doubt). That question stays with the human and is not build work.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  The four readers are correct: keep that work and its tests as they are. The human decided that what must be fixed before #1282 is fixed in this patch, not in a follow-up. This extends the brief's scope and success criterion by the item below. Line numbers are base `bd13ee0`.

  **What to add: a second read of the bucket gives one outcome for a refused and an undecodable value.** `BucketPin::read_name` (`crates/core/src/metadata.rs:249-250`) reads the bucket record and its creation identity with a plain `get`, so a refusal of either ends the caller as a store fault. An undecodable value is only compared with what the caller read first. Three callers read the bucket again after a commit that lost, and all three differ:
  1. **Create:** `crates/core/src/multipart/create.rs:673`, judged at `:411-417`. Expected on both stores after a `Conflict`, or an unknown outcome with `may_still_commit: false`: `Refused(NoSuchBucket)`.
  2. **Complete:** `crates/core/src/multipart/complete.rs:1766`, judged at `:1773`. Expected on both after a flip that lost: `Refusal::NoSuchBucket`, with the fence released, as an undecodable record gives today.
  3. **Object PUT:** `container_lost`, `crates/server/src/lib.rs:561`, called by `lost_write` (`:496`). A refused record is still a record, so the bucket is not lost. Expected on both: `GatewayError::Conflict`, as an undecodable record gives today.

  **What must not change:**
  - A FIRST read that meets a refused bucket record or creation identity still stops with the store's error: there are no bytes to require in a commit. Never treat a refused value as absent, and never build a precondition from one.
  - Any other store error, and a refusal that names another key, still stops the call as today.
  - What an undecodable value does today, and the doubt rules: a batch that may still commit stays in doubt.

  **Tests:** cover the bucket record and the creation identity, each on the refusing store and on plain redb. Create and Complete go in `crates/core/tests/refused_value_outcomes.rs`, still the only file added under `tests/`. The server case goes beside the code; show it failing with the production change removed and quote that in `build-notes.md`. Add a guard that a first read of a refused bucket record still stops with the store's error.

  **Also fix:** the doc of `Unsettled::Ledger` (`create.rs:159`) must say it covers a ledger the store refuses, as `CreateError::Ledger` now does.

  **Leave alone:** what staging does with a damaged slot (`SlotLost`, nothing in doubt). That question stays with the human and is not build work.
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — `docs/design/architecture/06-runtime-view.md:104`: the new sentence is false for two of the four verbs it names. It says a write that had read the bucket's record and creation identity *before* the store refused them answers as for any other change, with CreateMultipartUpload and CompleteMultipartUpload giving `404 NoSuchBucket`. That holds only after a commit made under the pin has lost. I ran two counterexamples on the refusing store:. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
