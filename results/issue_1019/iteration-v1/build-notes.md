# build-notes — issue 1019 / mpu-foreign-clock-expiry

Builder (Do beat) rationale. **Withheld from the reviewer**; for the human at sign-off.
Target: `getwyrd/wyrd @ main` = `48057b1` (worktree `$PDCA_WORKTREE`, detached). Every `path:line`
below is on the patched tree unless marked *base*.

## What the patch does

The patch adds an exit for a `Completed` session stamped under a clock the reaper does not own.
An operator authorizes its expiry with `wyrd mpu expire --upload-id ID`, and the custodian's
**existing** terminal delete then ends it. The verb itself deletes nothing.

1. **Session field.**
   - The field is `SessionState::Completed::operator_expiry_authorized: bool`
     (`crates/core/src/multipart.rs:2405`). It is a member of the `Completed` variant only.
   - Its spellings:
     - `#[serde(default, skip_serializing_if = "expiry_unauthorized", deserialize_with = "de_expiry_authorized")]` (`:2400-2405`, helpers `:2412`, `:2421`);
     - absent ⇔ unauthorized, never `false`;
     - present ⇔ `true`, as the last key of the state object after `completion`;
     - `false` and `null` are refused at decode;
     - the field on any other state is refused by the enum's existing `deny_unknown_fields`.
   - Transitions:
     - `SessionRecord::expiry_authorized()` returns `Some` only for `Completed`
       (`:2957`). The epoch is unchanged, as the doc explains.
     - `is_expiry_authorized()` (`:2972`).
   - Widest-reachable sizing: `widest_reachable_bytes` now measures `Completed` *with* the
     authorization (`:2650`, `:2682`; doc `:2636-2644`).
2. **Core verb** `crates/core/src/multipart/expire.rs` (new, 454 lines; `pub mod expire`
   `multipart.rs:178`).
   - Entry point: `operator_expire` (`expire.rs:273`).
   - One commit per round: `require(mpu:<id> == bytes read)` plus the put of the authorized
     record (`:319-322`).
   - Bounded by `EXPIRE_ROUNDS = ABORT_ROUNDS` (`:97`).
   - Unknown outcomes are settled by re-reading (private `Doubt`, `:393`), mirroring `operator_abort`
     (*base* `crates/core/src/multipart/abort.rs:405`).
   - Outcomes (`:101`): `Authorized`, `AuthorizedUnattributed`, `AlreadyAuthorized`,
     `NotCompleted`, `LocalClock`, `NoSuchUpload`, `AbsentAfterDoubt`.
   - Errors: `ExpireError::{InDoubt, Stopped}` (`:154`), with `ExpireStop` (`:186`).
   - The local clock is `WALL_CLOCK_SOURCE`, the constant `reaper_pass` builds the deployed reaper
     with (*base* `crates/server/src/custodian.rs:520-524`), in `plan` (`:359-378`). There is no flag.
3. **Custodian consumption.**
   - The terminal gate becomes
     `!aborting && tombstone == Retain && !expiry_authorized(ctx, session)`
     (`crates/custodian/src/retirement/sessions.rs:928`).
     - `expiry_authorized` = authorized ∧ the step's reaper `clock_source` is `Some` ∧ the
       session's clock differs from it (`:1002-1007`).
     - Everything after the gate is unchanged: the obligation scan, the slot deletes and the
       `mpuctl` release.
   - Crate-private plumbing: `Drain.clock_source: Option<&str>`
     (`crates/custodian/src/retirement.rs:593-599`).
     - Fed by `reconcile(ctx, clock_source)` (`:548-560`) and
       `reconcile_record_only(.., clock_source)` (`:569-582`).
     - Fleet arm: `reaper.map(|reaper| reaper.clock_source)`
       (`crates/custodian/src/reconciliation.rs:185-191`).
     - Record-only arm: `reaper.clock_source` (`:209`).
     - A step with no reaper passes `None` and honours no authorization.
     - `ReconstructionContext`, the public `Tombstone` and every test construction are untouched.
   - The predicate is kept whole: `// deferred: #1099` marker for the tombstone term's `¬foreign`
     conjunct (`sessions.rs:993-995`).
4. **CLI** (`crates/server/src/cli.rs`).
   - Dispatch: `Some("expire")` (`:3250`).
   - `MPU_EXPIRE_FLAGS = MPU_ABORT_FLAGS` (`:3642`). `cmd_mpu_expire` (`:3663`) uses the same
     strict `parse_exact` as abort.
   - `operator_expire_over_backend` (`:3713`) has redb, tikv and fdb arms, mirroring
     `operator_abort_over_backend` arm for arm.
   - `report_operator_expire` (`:3743`); audit via the existing `AbortAudit` (`:3773`).
   - `operator_expire_answer` (`:3801`) prints the same one-shot and stop condition as abort,
     spelled for the store, and states the NoSuchUpload-after-delete trade.
   - Abort's `Completed` refusal keeps "abort does not apply to a terminal session" and now names
     `wyrd mpu expire --upload-id <id>` (`:3612-3616`).
   - Usage text and runbook line (`:525-536`).
   - `absolute_path` messages were neutralised to `wyrd mpu:` (`:3350`, `:3353`). The asserts in
     `multipart_operator_abort.rs:1112` still hold ("--data-dir resolves to" and "which is not
     UTF-8").
5. **Docs** (`AGENTS.md:169-172`, docs currency).
   - `docs/design/architecture/06-runtime-view.md` §6.7:
     - the terminal-delete paragraph (`:92`), which gains the authorized-foreign exception;
     - the abort paragraph (`:96`), whose refusal now names expire;
     - a new operator-expiry paragraph after it, covering the verb, the field by name, the
       NoSuchUpload trade and the runbook line.
   - `08-crosscutting-concepts.md` multipart bullet (`:113`).

## Tests

- **Named test (C4-verify):** `crates/server/tests/multipart_operator_expire.rs` (new, 963 lines).
  - It uses base symbols only (argv for the verb and the one-shot, codec via
    `decode_session_record` / `metadata::encode`).
  - Eight tests:
    - D1–D3 `:495`;
    - D4 `:583`;
    - D5 `:716`;
    - D6 `:770`;
    - D7 `:810`;
    - D8 `:842`;
    - D9 `:900`;
    - D10 `:930`.
- **(X) core rows**, appended to `crates/core/tests/multipart_abort.rs` (`:1467-1718`).
  - Two new scripted actions, `OnCommit::DeletedFirst` (`:422`, handler `:593`) and
    `OnCommit::RivalExpireFirst` (`:425`, handler `:608`, which runs the real `operator_expire`
    as the rival).
  - Rows:
    - rival deletion `:1531`;
    - rival authorization `:1564`;
    - applied unknown `:1592`;
    - applied then torn down `:1624`;
    - unapplied unknown, retried, plus the all-in-flight variant → `InDoubt{RoundsSpent{EXPIRE_ROUNDS}}` `:1655`.
- **(Y) DST rows**, appended inside `operator_abort_rows` in `crates/dst/tests/custodian.rs`
  (`:9845-10150`).
  - Helpers reused: `Sent`, `Unknown`, `Fate`, `reap`, `ledger`, `session`, `CUT_*`.
  - The cut rows seed a **counted, unauthorized peer** beside the session (ledger count 2).
    `release_one` refuses below zero (`multipart.rs:2103-2108`), so at count 1 a second release
    would be invisible. With the peer it shows as a count one too low.
  - Rows:
    - `expire_cut_at` (`:9991`);
    - `prop_operator_expire_cut_never_strands` (`:10032`, campaign `:10455`, also in the
      regression-seed replay `:10532`);
    - `prop_operator_expire_cut_reaches_both_sides` (`:10043`, campaign `:10461`). It requires
      `Before` and `After`, exactly one flip, and at least one late landing.
    - `prop_operator_expire_outcome_unknown` (`:10082`, campaign `:10467`). For `InFlight`, the
      first in-flight batch lands, the drain deletes the session, and every later batch must
      `Conflict` with no resurrection.
- **Custodian row (fleet arm, no-reaper arm)**, appended to
  `crates/custodian/tests/multipart_session_terminal.rs`:
  `d_an_authorized_foreign_session_ends_only_on_a_pass_that_reaps` (`:1325`; module-doc bullet
  `:36`).
  - Why: the subprocess test reaches only the record-only arm (the one-shot). This row drives
    `reconcile_step` with the deployed **fleet** contexts over production Create, Complete and
    redb.
  - Two sessions are published by Complete, their obligations drained, then restamped
    `logical`; the first is authorized through `SessionRecord::expiry_authorized`.
  - Passes with **no reaper** keep both, slots counted. That is the `clock_source: None` branch.
  - A pass **with** the reaper (`drain_reaping`, `:891`; `pass` gained an optional reaper
    input, `:753`, with its 3 existing callers passing `None`) deletes the authorized one once
    and keeps the other. That is the fleet-arm wiring, `reconciliation.rs:191`.
  - It was added after the full `cargo xtask ci` run below and is covered by the re-runs listed
    under *Gates*.
- **Existing tests adjusted:**
  - Pattern sites `Completed { completion, .. }`:
    - `multipart_session_records.rs:310`;
    - `multipart_complete.rs:3652`, `:3875`, `:5398`.
  - Construction sites:
    - `multipart_state_machine.rs:206`;
    - in-crate `multipart.rs:2941`, `:5726`, `:6608`.
  - `multipart_create.rs:1491-1496`: the test's own widest `Completed` spelling gains the field
    (see the sizing note below).

### RED → GREEN (C4-verify leg, reproduced by hand)

- **RED.** The base sources at `48057b1` plus only the added test:
  `cargo test -p wyrd-server --test multipart_operator_expire` (under `timeout`). I last ran it
  after the final D8 edit: **8 ran, 7 failed, 1 passed.**
  - D1/D2/D3, D4, D5, D6 and D7 fail with `wyrd: unknown mpu verb 'expire'` (exit 2).
  - D8 fails at `:848`: "unknown field `operator_expiry_authorized`, expected `completion`".
  - D9 fails at `:917`: the abort's stderr lacks `expire`.
  - The one pass is **D10**, the guard leg the brief says is green on base, where the record does
    not decode. It is bound by negation 6.
- **GREEN.** Same command on the patch: 8 passed.
- How the RED leg was produced:
  - Every changed file was copied to `$PDCA_SCRATCH/pdca-builder-1019-redleg2/patched`, with
    checksums.
  - `git checkout --` was run on the modified files, and the one added production file
    (`expire.rs`) was moved aside.
  - After the run all 15 files were restored and checksum-verified (15/15 OK).
  - No stash was used for this run. The earlier RED run (before the D8 record-level rows were
    added) used tagged stash `pdca-builder-1019-redleg`, applied by SHA and dropped by SHA. It
    gave the same 8/7/1.
- **D4 trace** (temporary instrumentation, since removed). Seeded: an undecodable owned entry
  `{}`, and a part obligation whose placement `[4,5]` is untrusted. The owned entry is repaired
  before run 2, the part before run 3. Results by one-shot:

  | One-shot | Exit | Owed | Owning | Session |
  |---|---|---|---|---|
  | 0, 1 | 1 | yes | yes | present |
  | 2 | 1 | yes | no | present |
  | 3 | 0 | yes | no | present (the ledger walk clears the last obligation *after* the session leg) |
  | 4 | 0 | no | no | present, count unchanged |
  | 5 | 0 | — | — | deleted, count −1 |

  This is the base drain order (session leg before ledger walk), asserted rather than changed.

## Negation runs (brief *Verification posture*)

Each run was a temporary edit of one production file, restored from a scratch copy and
checksum-verified (`sha256sum -c`, all OK after each run). The leg and line that went red:

| # | Negation | Red |
|---|---|---|
| 1 | The verb deletes `mpu:<id>` instead of putting the authorization (`expire.rs:322` → `.delete`) | D1–D3 `:540` ("carries the authorization and is still present", left `None`); D4 `:617`; D7 `:818` |
| 2 | Local-clock refusal disabled (`plan` never answers `LocalClock`) | D5 `:749`: the `wall` session `c5…` was authorized (exit 0, audit line written) |
| 3a | `terminal` skips the obligation scan for an authorized session | D4 `:667` at one-shot 2 ("owes an obligation: true, owns an entry: false"): deleted early |
| 3b | The owned `sidx:` walk is skipped for an authorized session (session leg calls `terminal` directly) | D4 `:667` at one-shot 5 ("owes an obligation: false, owns an entry: true"): deleted with an owned entry left |
| 4a | Field written as `false` when absent (`skip_serializing_if` and the strict decoder removed) | D8 `:848`: the field-absent record no longer round-trips ("not this codec's spelling") |
| 4b | Strict decoder removed only (`false` accepted by serde) | **stays green, correctly**: see below |
| 4c | `deny_unknown_fields` removed from `SessionState` | **stays green, correctly**: see below |
| 4d | The field accepted at the record's top level (`Option<bool>` on wire and record; accepted on any state, round-trips) | D8 `:891`: the new record-level rows ("… is refused at decode") |
| 5 | Store-wide flip, constant: record-only arm passes `Tombstone::Elapsed` | D1–D3 `:513`: the baseline one-shot, before any expiry, deleted the unauthorized X; D10 `:948` |
| 5b | Store-wide flip, faithful: `Elapsed` for the whole pass iff *any* session in the store is authorized | D1–D3 `:560` "mpuctl drops by exactly one" (left 0, right 1): the unauthorized peer Y was ended too; D10 `:948` |
| 6 | Consumer drops the `foreign` conjunct | D10 `:948`: the `wall`-clocked authorized record was deleted |
| 7 | `require(mpu:<id> == prior)` dropped from the verb's commit | (X) rival deletion `multipart_abort.rs:1537` ("the deleted session is not resurrected": the record came back, authorized); also rival authorization (then `:1568`, now `:1569` after the reorder below; claims `Authorized`) and the batch-shape asserts. (Y) `custodian.rs:10114`: `InFlight` late landing after the drain's delete answered `Committed`, not `Conflict` (resurrection) |
| 8a | An applied unknown outcome answered as acknowledged `Authorized` | (X) `:1603`; (Y) `:10123` (`Landed` fate) |
| 8b | Absence after doubt answered `NoSuchUpload` | (X) `:1629`; (Y) `:10132` (`LandedAndTornDown` fate) |
| 8c | Any unknown outcome answered `Authorized` immediately | (X) unapplied row `:1671` ("the store holds the authorization the expiry reports": it does not); also `:1603`, `:1629` |
| 9a | A step with **no reaper** honours the authorization (`is_some_and` → `map_or(true, ..)`) | custodian row `multipart_session_terminal.rs:1381` ("round 0: a pass with no reaper keeps mpu:…47": deleted) |
| 9b | The fleet arm passes no clock identity (`reconcile(ctx, None)` even with a reaper) | custodian row `:1398` ("the reaping pass ends the authorized session": kept) |

**4b and 4c are not test gaps.** The property "`false` / the field on a non-`Completed` state is
refused at decode" is enforced twice:

- by the wire (`de_expiry_authorized`; the enum's `deny_unknown_fields`);
- by `decode_session_record`'s canonical re-encode check, `require_canonical`
  (*base* `multipart.rs:2272`). A value that decodes to a record which re-encodes differently is
  refused.

Removing one layer leaves the property standing, so D8 correctly stayed green. The base keeps the
same belt-and-braces for `content_type` (`de_content_type`), and I mirrored it. The typed
decoder's value is its message, which tells the operator the one spelling.

The structural mistake that *does* defeat both layers is a record-level field. Negation 4d
emulates it, and I added D8 rows for exactly that position (`multipart_operator_expire.rs:884-895`).

Two rows were reordered so their red names the property, not a proxy. Both assert store state
before the answer:

- the (X) rival-deletion row: the record is absent before the answer is checked;
- the (X) unapplied row: the store holds the authorization before the commit count is checked.

## Refutation of my own test (forced)

- **(a) Genuine red?** **Yes.**
  - The named test, with every modified file reverted and the added production file removed:
    8 ran, 7 failed. The one green is D10, a guard leg by the brief's design, which is red under
    negation 6.
  - (X) and (Y) cannot sit on the RED leg (they name the new core function). They are red
    under negations 7, 8a, 8b and 8c, with the rows listed in the table.
- **(b) Production path?** **Yes.**
  - D1–D10 drive the real `wyrd` binary (`CARGO_BIN_EXE_wyrd`): `wyrd mpu expire` and
    `wyrd custodian --reap-abandoned-uploads` over a temp-dir **redb** store, and read durable
    state back.
  - D8 drives the production codec.
  - (X) calls production `operator_expire` over the in-crate store through the existing scripted
    wrapper. The rival is the real `operator_expire`.
  - (Y) calls `operator_expire` over `SimTikvMetadataStore`, then the production
    `reconcile_step` (reaper plus record-only drain) via `reaper_rows::reap`.
  - The custodian row drives `reconcile_step`'s fleet arm with and without a reaper over
    production Create and Complete.
  - No stand-in re-implements the verb or the drain.
- **(c) Fixture includes the fault?** **Yes.**
  - D3 seeds the unauthorized foreign `Completed` peer that a store-wide flip would end.
  - D4 seeds the owned entry and the untrusted obligation that must hold the delete.
  - D10 seeds the authorized *local*-clock record a missing conjunct would delete.
  - (X) injects the rival delete, the rival expiry and every unknown-outcome fate into the
    verb's own commit.
  - (Y) cuts the verb at every 250 µs instant across 8 ms, *requires* that a late landing
    (sent, never answered) was reached, and replays in-flight batches after the drain's delete.

## Design choices and rejected alternatives (with costs)

1. **Field inside `SessionState::Completed` rather than at record level.**
   - Inside the variant cost 9 one-line pattern/construction edits (listed under *Existing
     tests adjusted*, plus `complete_answer`). "Only on `Completed`" is then structural: the
     derive refuses it elsewhere, and the canonical check backs that up.
   - A record-level `Option<bool>` needs:
     - the wire field and the record field (+4 lines);
     - the conversion (+1) and `open()` (+1);
     - `same_session`'s exhaustive destructure (+1). Negation 4d needed exactly these
       5 edits to compile.
     - On top of that, a **cross-field check in `TryFrom<SessionRecordWire>`** plus a new
       `RecordError` variant (≈ +12 lines). Without them the field round-trips on an `Open`
       record, as negation 4d showed by passing everything but the new D8 rows.
   - Variant placement is smaller *and* closes the hole by construction.
2. **A dedicated CAS loop rather than reusing abort's `fence_rounds`.**
   - `fence_rounds` (*base* `abort.rs:486-554`) is private, typed to `AbortError`/`Stop`, and
     builds `fence_batch` with obligations.
   - On `Conflict` it consults `lost_any` over the obligations (`:529-533`). With none (an
     expiry writes no obligation) that answers `Unexplained` and keeps the **stale** read
     without re-reading. So a rival terminal delete would spend all rounds and end
     `RoundsSpent` instead of `NoSuchUpload`, failing the (X) rival-deletion row.
   - Reuse would mean generalising its error type, its batch builder and its conflict arm.
     That edits ≈69 lines of sibling code plus its callers, and changes the public
     `AbortError` that `operator_abort` returns.
   - The new module is 454 lines, most of it docs and the table. Its `Doubt` duplicates
     abort's private one (≈60 lines) rather than widening abort's visibility.
3. **Neutral `absolute_path` wording rather than a `verb` parameter.** The parameter changes the
   signature and ≈8–10 call sites in `cli.rs`. The neutral wording changes 2 strings, and the
   abort test's asserted substrings still hold.
4. **Foreign judged at consumption, never at decode or by the verb alone.**
   - Decode has no consuming context, and the brief requires the consumer to judge (D10).
   - The verb's own `LocalClock` refusal is a usability check (D5), not the safety check.
   - A restore or hand edit can still produce an authorized local record, and D10 proves the
     consumer ignores it.
5. **`widest_reachable_bytes` measures `Completed` with the authorization.**
   - Not optional. Otherwise a session admitted within 34 bytes of `MAX_VALUE_BYTES` could
     never be authorized, because the expiry's put would exceed the value ceiling on the
     tightest backend, so this exit would fail exactly for the sessions near the limit.
   - Cost: 34 bytes less admission headroom for object name and `content_type`. That is
     `,"operator_expiry_authorized":true`.
   - The existing size test caught it: `multipart_create.rs` test (B) at the ceiling was refused
     `SessionTooLarge {bytes: 100033}`. Its own widest spelling now carries the field
     (`:1491-1496`); the refusal was correct, the test fixture stale.
   - The 05 building-block doc's rule ("a session whose record could grow past the value
     ceiling in a later state is refused") stays true as written.
6. **The epoch does not move on authorization.**
   - The CAS is on exact bytes, so the field change alone fences rival writers.
   - `Completed` is terminal: no later fence reads the epoch.
   - Bumping it would change the record a retried Complete is answered from.

## Gates run here

- `cargo fmt --all -- --check`: clean.
- `cargo clippy --workspace --exclude wyrd-dst --all-targets`: clean.
- `RUSTFLAGS="--cfg madsim" cargo clippy -p wyrd-dst --all-targets`: clean.
- `cargo clippy -p wyrd-server --features tikv,fdb --all-targets`: clean. cmake, protoc and
  libfdb_c are present on this host, so the feature-gated tikv/fdb arms of
  `operator_expire_over_backend` **compile**. They were not exercised against a live
  TiKV/FDB; that is Check's `host-tikv` / fdb legs.
- `cargo test --no-fail-fast -p wyrd-core -p wyrd-custodian -p wyrd-server`: all green
  (890 passed, after the `multipart_create` fixture update).
- DST: `RUSTFLAGS="--cfg madsim" MADSIM_TEST_NUM=4 cargo test -p wyrd-dst --test custodian operator_expire`:
  3 passed.
- `cargo xtask ci` (C4-ci), run under `timeout`, exit 0, **"xtask ci: all checks passed"**:
  - fmt, clippy, the build and the workspace tests ran, including the 8 named tests and the
    5 (X) rows;
  - the `run_dst` clippy and tests ran under `--cfg madsim` with `DST_SEEDS = 50`, including
    `operator_expire_cut_never_strands`, `…_cut_reaches_both_sides`,
    `…_outcome_unknown_claims_no_more_than_it_saw` and the regression-seed replay;
  - deny, machete, typos, `lint_docs` and `render_site` all passed. The `cargo deny` warnings
    come from the unchanged `deny.toml`/`deny-all-features.toml` and are pre-existing;
  - log: `$PDCA_SCRATCH/pdca-builder-1019-xtask-ci.log`.
- After the custodian row was added (a test-only change to one file), these were re-run:
  - `cargo fmt --all -- --check`;
  - `cargo clippy --workspace --exclude wyrd-dst --all-targets`;
  - `cargo test -p wyrd-custodian`, all green (the file's 44 rows);
  - `typos`;
  - `lint_docs`.

  All clean. Check's C4-ci re-runs the whole gate.
- `patch.diff`: 200 KB, 16 files, `git apply --check` clean against `48057b1`. It is over the
  brief's ≈90–140 KB estimate, in line with the sibling #1018 (194 KB). The excess is the
  (Y) DST rows (≈320 lines), the 963-line subprocess test with its copied helpers, and the
  custodian fleet-arm row.

I ran tests through `cargo test` under `timeout`, not `engine/scripts/run-verify.sh`, because the
verifier creates a `../wyrd-verify` worktree outside the roots I may write. Check's C4-verify
runs it.

No `NEEDS-HUMAN external dependency:`. Every tool the build needed was present.

## Scratch

Everything is under `$PDCA_SCRATCH` (`/var/tmp/pdca/wyrd-pdca-0b1bd2ee/issue_1019/`):

- `pdca-builder-1019-redleg/` and `pdca-builder-1019-redleg2/`: RED-leg copies;
- `pdca-builder-1019-neg/`: the negation originals and checksums;
- `pdca-builder-1019-expire.rs.bak`;
- `pdca-builder-1019-xtask-ci.log`.

The harness owns cleanup of that root, so I removed nothing myself (no `rm`, per the
filesystem rule).
