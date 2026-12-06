# Result — issue 1019 / mpu-foreign-clock-expiry

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a `Completed` session stamped under a clock the reaper does not own gets an exit. An
  operator authorizes its terminal expiry with `wyrd mpu expire`, and the custodian's ordinary
  terminal delete then ends it.
  - Today nothing ends such a session. Its tombstone window is measured from a stamp under a
    clock the reaper does not own (`0016:2209-2210`).
  - Abort does not apply to a terminal session (0016 iteration-9 finding 11; the refusal is
    `crates/server/src/cli.rs:3594-3600`).
  - So the session keeps its record and its admission slot for good. `MAX_SESSIONS` of them is a
    permanent `503 SlowDown` (`0016:255-262`).
- Success criterion: one NEW test file, `crates/server/tests/multipart_operator_expire.rs`.
  Every leg is asserted on durable store state, read back after the command, or on the command's
  exit status and stderr.
  - **(D1) The verb authorizes.** Seed a `Completed` session whose `clock_source` is not the
    reaper's. `wyrd mpu expire --upload-id <ID> --data-dir <DIR>` exits 0. The authorization is
    **durable** (read back from the store), and the session record is **still present**: the verb
    deleted nothing.
  - **(D2) The custodian consumes it.** The **next pass of #1015's operator one-shot** (argv,
    `wyrd custodian --data-dir <DIR> --reap-abandoned-uploads`) performs the ordinary terminal
    delete (`0016:2211-2217`):
    - the `mpu:` record is gone;
    - the surviving `slot:` records are gone;
    - `mpuctl.count` drops by exactly one.
  - **(D3) Only the authorized one.** An **unauthorized** foreign-clocked `Completed` session in
    the same store is still untouched after that pass.
  - **(D4) The delete still waits for the teardown, on the drain's existing schedule.** The
    terminal delete keeps its preconditions for an authorized session. It is deleted only once its
    owned `sidx:` range is empty and no `retire:` obligation names it.
    - **Retention.** The session record and `mpuctl.count` are unchanged after every one-shot that
      **ends** with an owned entry or such an obligation still present. They are also unchanged
      after the one-shot whose ledger walk clears the last obligation: the session leg runs
      **before** the ledger walk (`crates/custodian/src/retirement.rs:585-591`) and returns at the
      obligation scan while one stands (`crates/custodian/src/retirement/sessions.rs:930-935`).
      So that deletion can only come on a later pass. Owned `sidx:` entries drain inside the
      session leg itself, so for them D4 asserts only the "ends with" half.
    - **Bounded convergence.** After the last obligation and owned entry are gone, the session is
      deleted within `CONVERGE_RUNS` further one-shots, the sibling's bound and rationale
      (`crates/server/tests/multipart_operator_abort.rs:76-79`).
    - **Exactly one release.** Read `mpuctl.count` after every one-shot. It stays at the seeded
      value until the deletion, is exactly one lower from then on, and is never lower than that.
    - This leg asserts the base's drain ordering. It does **not** ask for a same-pass delete, and
      the patch MUST NOT reorder the session leg and the ledger walk.
    - Seeding hint: a one-shot is record-only. It holds an untrusted record rather than retiring it
      by chunk id (`crates/custodian/src/retirement.rs:402-420`), so an obligation can be made to
      outlast a pass.
  - **(D5) Refusals.** Each uses the handled exit status **1**, with a stderr message naming the
    state found, and writes nothing:
    - a session that is `Open`, `Completing` or `Aborting`;
    - no session record;
    - a `Completed` session whose `clock_source` **equals the local one**. Without this assertion,
      "authorize every tombstone" passes leg D.
  - **(D6) One session, flags only.** A second `--upload-id`, a wildcard, a positional argument,
    or any flag the verb does not take (a clock-source flag among them) is refused before the
    store is opened, and nothing is written.
  - **(D7) Idempotence.** Re-authorizing succeeds (exit 0) and changes no bytes.
  - **(D8) Round-trip.** Drive both cases from raw JSON through the codec
    (`wyrd_core::multipart::decode_session_record`, then `wyrd_core::metadata::encode`). The
    session record decodes and re-encodes byte-identically both with the field **absent** and with
    it **present**.
    - On the base, the field-present record is **refused at decode**, because the wire shape is
      closed (`#[serde(deny_unknown_fields)]`, `crates/core/src/multipart.rs:2451`). So this
      assertion goes red there.
    - The field present on a non-`Completed` state, and the spellings `false` and `null`, are
      decode errors.
  - **(D9) Abort points at expire.** `wyrd mpu abort` against a `Completed` session still exits 1,
    and its stderr now **names `wyrd mpu expire`**.
  - **(D10) The consumer judges `foreign` itself.** Seed raw JSON for a `Completed` session under
    `clock_source` `"wall"`, the clock the one-shot's reaper owns
    (`crates/server/src/custodian.rs:520-524`), that **carries the authorization field**. The verb
    would refuse to write this record (D5); a restore or a hand edit can still leave one. After
    `CONVERGE_RUNS` one-shots, the `mpu:` record, its `slot:` records and `mpuctl.count` are
    byte-identical to the seed. This is a guard leg: it is green on the base, where the record
    does not decode. It goes red under negation run 6.

  **Concurrency coverage (C4-ci evidence, appended to EXISTING test files).** The subprocess file
  runs one command at a time against redb, which holds an exclusive lock
  (`multipart_operator_abort.rs:5-9`). It cannot produce a rival writer or an unknown commit
  outcome, and the verb's CAS and its settle-by-re-read are new concurrent code. Target
  `AGENTS.md:203-205` requires seeded Tier-0 coverage for that. Both sets below call the new core
  function, so neither may be an added `tests/*.rs`. C4-verify builds every added test in **one**
  `cargo test` invocation (`engine/scripts/run-verify.sh`, the `TEST_ARGS` loop). A test that
  names a symbol this patch adds cannot build on the RED leg, so the whole leg would report
  UNVERIFIABLE. Appended to existing files, they are reverted on the RED leg and run under the
  gating C4-ci (`cargo xtask ci`, which runs `run_dst`, `xtask/src/main.rs:1749`).
  - **(X) Core, appended to `crates/core/tests/multipart_abort.rs`** beside its (O) leg
    (`:1387-1426`). Reuse its scripted wrapper (`OnCommit`, `:380-430`), extending it where a row
    needs a new action. One row each:
    - **Rival deletion.** Between the verb's read and its commit, the session record is deleted,
      as an authorized terminal delete would delete it. The verb's commit loses, and no `mpu:<id>`
      record exists afterwards: the verb never **resurrects** a deleted session. `mpuctl` is
      unchanged by the verb. The answer is `NoSuchUpload`, since nothing is in doubt.
    - **Rival authorization.** A rival expiry of the same session lands first. The verb's CAS loses,
      its re-read finds the session authorized, and it answers *already authorized* with nothing
      written by it.
    - **Unknown outcome, applied.** The answer is *authorized, unattributed*, never the
      acknowledged *authorized*. That mirrors `FencedUnattributed`
      (`crates/core/src/multipart/abort.rs:342-349`).
    - **Unknown outcome, applied and then deleted before the re-read** (`OnCommit::UnknownTornDown`,
      `:400`). The answer is `AbsentAfterDoubt`, never the `NoSuchUpload` that says nothing was
      written (`abort.rs:363-366`). A later verb, with nothing in doubt, answers `NoSuchUpload`.
    - **Unknown outcome, unapplied.** The settle re-reads and retries within the verb's round
      bound. It never reports authorization it did not see.
  - **(Y) DST, appended to `crates/dst/tests/custodian.rs`** beside `operator_abort_rows`
    (`:8886-9841`), reusing that module's fixtures. Seed a foreign-clocked `Completed` session and
    cut the verb at every instant of its run over the simulated-TiKV model, followed by the
    record-only drain, plus the unknown-outcome fates. The only reachable end states are: the
    session as seeded, unauthorized; or the session authorized, then gone, with `mpuctl` exactly
    one lower. A resurrected `mpu:` record, a count released twice, or a deletion without
    authorization fails the row.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: 
  - **The `expire` verb.** Exact argv: `wyrd mpu expire --upload-id <ID> --data-dir <DIR>`, plus
    `--metadata-backend <B>` and the log flags. Flags only, one `--upload-id`, no clock-source
    flag: the same strict parse as `abort` (`MPU_ABORT_FLAGS`, `cli.rs:3251-3257`).
    - It records the operator's authorization as **one additive optional field on the `mpu:`
      session record**. The field is **absent** unless authorized (never `false`), omitted by
      `skip_serializing_if`, and accepted at decode only on a `Completed` session.
    - The field is written by a CAS on the session's exact bytes (`require(mpu == prior)`).
    - **Write the reason accurately.** The rule is `AGENTS.md` *Serialization identity*
      (`AGENTS.md:185-188`), plus the session record's own statement of it: every session
      transition is a CAS on the record's exact bytes, and decode is a canonicalisation check
      (`crates/core/src/multipart.rs:2483-2516`). It is **not** 0016's `:475-491` argument about
      `renew_pending`, which concerns `pending:`/`sidx:` entries, not the session.
    - The verb takes the local clock-source identity from the **same definition the deployed
      reaper is built with**: `WALL_CLOCK_SOURCE` (`crates/core/src/multipart.rs:2442`), used by
      `reaper_pass` (`crates/server/src/custodian.rs:520-524`), which every reaper shape and the
      one-shot go through. Never a new literal or a flag.
    - It **deletes nothing itself**. Like abort, it prints the one-shot that ends the session,
      spelled for the store it acted on.
  - **The custodian: the terminal-check term and the identity it reads.**
    - The terminal delete's check (`crates/custodian/src/retirement/sessions.rs:914-929`; the gate
      at `:924`) lets a `Completed` session through, whatever the tombstone input says, **only
      when** it carries the authorization **and** is foreign to the consuming context: its
      `clock_source` differs from the clock source of the reaper this step runs. Everything after
      that gate is unchanged: the obligation scan, the slot deletes, and the `mpuctl` release.
    - **Plumbing, crate-private.** The leg's context, `Drain`
      (`crates/custodian/src/retirement.rs:579-583`), gains the consuming reaper's clock-source
      identity as an `Option<&str>`. It is set from `ReaperContext::clock_source`
      (`crates/custodian/src/reaper.rs:341`, unchanged) at the two retirement calls in
      `reconcile_step`: the fleet arm, `reaper.map(|r| r.clock_source)`
      (`crates/custodian/src/reconciliation.rs:184-195`), and the record-only arm, `reaper.clock_source`
      (`:196-209`). It reaches `Drain` through `reconcile` (`retirement.rs:548-555`) and
      `reconcile_record_only` (`:564-575`). Both are `pub(crate)`. `ReconstructionContext`, the
      public `Tombstone` and every test construction of them stay unchanged.
    - **No reaper in the step** (the fleet arm with `reaper == None`, `reconciliation.rs:263-265`)
      gives no identity. The authorization is then **not** honoured, and the session falls to the
      tombstone input as today. A session whose foreignness cannot be established is never deleted
      on the authorization.
  - **One message change in the sibling's code.** Abort's `Completed` refusal
    (`cli.rs:3594-3600`) names `wyrd mpu expire`. Keep the phrase its test asserts ("abort does
    not apply to a terminal session", `crates/server/tests/multipart_operator_abort.rs:736-740`).
  - **Docs** (`AGENTS.md:169-172`):
    - `docs/design/architecture/06-runtime-view.md` §6.7: the operator-exit paragraph (`:96`) and
      the terminal-delete paragraph (`:92`);
    - `docs/design/architecture/08-crosscutting-concepts.md`: the multipart bullet (`:113`);
    - the `wyrd` usage text (`cli.rs:511-522`).

    They cover the verb, the session field, and the **operator runbook line**: when the
    `reaper-foreign-clock` alarm names a session, run `wyrd mpu abort` for `Open`/`Completing`
    and `wyrd mpu expire` for `Completed`. wyrd has no standalone runbook file; §6.7 and the
    usage text are where operators read this verb family.

  **Out of scope:**
  - the foreign-clock alarm (shipped, #1015), and any edit to `crates/custodian/src/reaper.rs`
    (the plumbing reads `ReaperContext::clock_source` as it stands);
  - any change to the drain's schedule: the session leg runs before the ledger walk
    (`retirement.rs:585-591`), and D4 asserts that order;
  - holding an unauthorized foreign `Completed` session in the reaper's pass outcome;
  - the abort fence and its existing DST cases (#1018); this child appends its own (X)/(Y) rows
    beside them and edits none;
  - `W_tombstone` and the publication stamp (#1099); the reaper's windows, clock guard and
    teardown mechanics (#1015/#1098);
  - record classes and the state machine (#693/#658/#659);
  - S3 wire verbs (#508); the 0008 plane;
  - FU-2 / FU-3 (#630) / FU-4;
  - ADRs, specs and 0016.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: new-feature
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (8 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: unverifiable — cargo-llvm-cov is not installed, so diff coverage was not measured
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 76 mutants tested in 51m: 6 missed, 57 caught, 13 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 10.94s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1019: `wyrd mpu expire` should release foreign-clock Completed sessions through the custodian; one outcome-attribution defect is independently reproduced.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The contract makes authorization durable without bypassing teardown and specifies refusal, idempotence, codec, and concurrency outcomes; `brief.md:42`, `brief.md:111`, `brief.md:398`. |
| C2 Reproduction (red pre-fix) | PASS | Stashing the fix while retaining the new subprocess test produced 7 failures and 1 pass on Rust 1.96.0, including unknown verb and rejected authorization bytes; `reviewer-red-pinned.log:648`, `target/crates/server/tests/multipart_operator_expire.rs:525`. |
| C3 Change | PASS | The change stays on the planned surfaces, preserves the terminal delete's exact-byte CAS and single admission release, and updates the living operator documentation; `target/crates/custodian/src/retirement/sessions.rs:951`, `target/docs/design/architecture/06-runtime-view.md:98`. |
| C4 Verification (red→green) | NEEDS-HUMAN | Supply changed-line coverage or accept its absence — cargo-llvm-cov was unavailable, so coverage remains unmeasured despite independently passing red→green, core/custodian, DST, and feature-build checks; `gate-logs/C4-diff-cov.log:10`, `reviewer-green-pinned.log:19`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Correct attribution after a proved-unapplied unknown commit followed by a rival authorization — stale candidate bytes incorrectly produce AuthorizedUnattributed and an audit instead of AlreadyAuthorized; `target/crates/core/src/multipart/expire.rs:303`, `target/crates/core/src/multipart/expire.rs:415`, `reviewer-regression.log:36`. |
| T1 Structure | PASS | Core retains the narrow MetadataStore seam without a runtime or new clock; consuming clock identity stays in crate-private drain plumbing; `target/crates/core/src/multipart/expire.rs:273`, `target/crates/custodian/src/retirement.rs:592`, `target/crates/custodian/src/reconciliation.rs:191`. |
| T2 Shape | PASS | Strict parsing precedes store opening, authorization has one canonical spelling confined to Completed, and absent-field bytes remain compatible; `target/crates/server/src/cli.rs:3664`, `target/crates/core/src/multipart.rs:2399`, `target/crates/server/tests/multipart_operator_expire.rs:842`. |
| T3 Runtime | PASS | Commit rounds are bounded and use the backend's termination contract; cancellation/late-commit and drain invariants passed the three expiry DST rows over 50 seeds; `target/crates/core/src/multipart/expire.rs:315`, `target/crates/traits/src/lib.rs:1334`, `reviewer-dst.log:250`. |
| T4 Contribution | NEEDS-HUMAN | Confirm closed/rejected prior art by affected file path — the brief records path-specific merged history but exposes only a keyword PR search, and the supplied target has one synthetic commit; contribution-artifact auditing itself is N/A until publish; `brief.md:354`, `brief.md:360`, `reviewer-integrity.log:3`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | NEEDS-HUMAN | Decide the merge-time format policy for this closed-record addition — older readers reject authorized records, while ADR-0050 remains Proposed and would require an epoch if accepted before merge; `brief.md:430`, `brief.md:441`, `target/docs/design/adr/0050-upgrade-and-metadata-migration-policy.md:4`, `target/docs/design/adr/0050-upgrade-and-metadata-migration-policy.md:61`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the operator's reclamation tradeoff — ending the tombstone frees its admission slot but changes subsequent Complete retries from the saved publication to NoSuchUpload; automated deletion behavior passed, while operational suitability remains a sign-off decision; `target/docs/design/architecture/06-runtime-view.md:98`, `target/crates/server/tests/multipart_operator_expire.rs:548`. |

**The reproduced defect affects truthful outcomes and audit attribution, not the observed stored authorization.** A first commit returns `CommitUnknownResult { may_still_commit: false }` without applying. The successful reread finds the original bytes, proving that commit did not land. The retry then loses to a rival expiry. `Doubt::settle` clears the uncertainty flags but retains `puts`; the next read matches those stale bytes and selects `AuthorizedUnattributed` (`target/crates/core/src/multipart/expire.rs:429`, `target/crates/core/src/multipart/expire.rs:416`). That answer emits `operator-expire-authorized-unattributed`, although this invocation is known to have written nothing (`target/crates/server/src/cli.rs:3780`). The required result is `AlreadyAuthorized` (`brief.md:402`).

The standalone regression calls the unchanged target implementation, reuses the supplied scripted store, and combines its existing `Unknown` and `RivalExpireFirst` actions. It checks two attempted commits, the rival's authorization, and an unchanged admission count before the outcome assertion fails: actual `AuthorizedUnattributed { epoch: 2 }`, expected `AlreadyAuthorized { epoch: 2 }` (`pdca-reviewer-1019-regression/expiry_outcome.rs:1721`, `reviewer-regression.log:36`). Retire candidates proved unapplied while preserving genuinely in-flight doubt, and add this combined race to the core regression coverage. This independently substantiates the frozen batch-review finding (`gate-logs/T4-batch-review.log:13`). No production source or supplied test was edited.

Reproduce from this review directory:

```sh
CARGO_TARGET_DIR="$PWD/pdca-reviewer-1019-build" TMPDIR="$PWD/pdca-reviewer-1019-tmp" cargo +1.96.0 test --offline --manifest-path pdca-reviewer-1019-regression/Cargo.toml --test expiry_outcome reviewer_settled_unapplied_then_rival_is_already_authorized -- --exact
```

**The supplied gate evidence supports the following specific conclusions.** Every named log is present; no missing-wrapper finding is raised. Full CI and the mutation campaign were assessed from their frozen output, supplemented by the independent checks below.

| Gate | Verdict | Evidence |
|------|---------|----------|
| C4-ci | PASS | Frozen output records docs, fmt/clippy/build/tests, dependency scans, conformance, and DST finishing successfully; `gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:4635`, `gate-logs/C4-ci.log:5292`. This is the recorded full-gate result, not a claim that the new regression passed. |
| C4-verify | PASS | Independently reproduced 7 failures/1 pass before the fix and 8 passes after restoring it; `reviewer-red-pinned.log:648`, `reviewer-green-pinned.log:19`; consistent with `gate-logs/C4-verify.log:14`. |
| C4-diff-cov | NEEDS-HUMAN | Tool absence is explicit; no changed-line coverage was measured; `gate-logs/C4-diff-cov.log:10`. |
| C5-mutants | FAIL | Recorded campaign tested 76 mutants: 57 caught, 13 unviable, 6 missed; `gate-logs/C5-mutants.log:13`. These are six surviving mutations, not six established production defects. |
| T4-batch-review | FAIL | Its attribution finding is grounded and independently reproduced; `gate-logs/T4-batch-review.log:13`, `reviewer-regression.log:36`. |
| T4-contribution | N/A | Publication artifacts are absent by design; the substantive audit is owed to the mandatory publish rerun; `gate-logs/T4-contribution.log:10`. |
| host-tikv | PASS | Both metadata-TiKV and server tikv/etcd clippy commands compiled successfully again; `reviewer-host-tikv.log:2`; agrees with `gate-logs/host-tikv.log:210`. |

The mutation survivors do not justify blanket defect claims. The normal session decoder still enforces byte canonicalization after deserialization (`target/crates/core/src/multipart.rs:3092`), and the subprocess refusal test explicitly asserts state names (`target/crates/server/tests/multipart_operator_expire.rs:741`). The empty diagnostic, removed settlement, and inverted directory-condition survivors expose limits of the recorded mutation campaign; their survival alone does not demonstrate incorrect current code. The concrete implementation correction remains the reproduced combined race above.

**Independent verification preserved the submitted patch.** The pinned subprocess red→green used the authorized stash/pop procedure. The existing core suite passed 30 tests, the custodian terminal suite passed 44, and the three expiry DST tests passed with `RUSTFLAGS='--cfg madsim' MADSIM_TEST_NUM=50` (`reviewer-core-custodian.log:131`, `reviewer-core-custodian.log:181`, `reviewer-dst.log:250`). Formatting, typos, docs lint/render/link audit, conformance vectors, statics, and the actual repository guards invoked by `ci-dry-run` passed (`reviewer-scanners.log:5`, `reviewer-scanners.log:9`, `reviewer-scanners.log:28`, `reviewer-scanners.log:34`). The dry run's printed cargo build/test commands were not counted as executed checks. The brief's typos, docs-renderer, and TiKV build dependencies were exercised; cargo-llvm-cov remains the unmet verification dependency.

All 16 target destination blobs match `patch.diff`, and reverse-application checking succeeds (`reviewer-integrity.log:1`). There is no stale-target caveat. The clock-identity check is the intended consumption precondition, not a capability probe concealing a load-time cause. The explicit `#1099` tombstone deferral is settled and is not re-raised (`target/crates/custodian/src/retirement/sessions.rs:993`). This report is advisory and does not decide acceptance.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1019 (`wyrd mpu expire` + the consumer-side `foreign ∧ authorized` term)

Scope: `patch.diff`, `brief.md`, `check-gates.json`, `gate-logs/`. Every `path:line` below refers to the target tree at `$PDCA_TARGET`. I re-ran the parts I could in a scratch copy, which I have since removed: `cargo test -p wyrd-core --test multipart_abort` with three extra rows added, then with one hand-applied mutant.

## Refutations that landed

- NEEDS-HUMAN [impl] — **The T4 blocking finding reproduces when run. The verb reports a write it never made.** In `crates/core/src/multipart/expire.rs:287`/`:303`, `landed` is "the read found one of `doubt.puts`". `puts` is only ever appended to (`expire.rs:405-406`). `settle` (`expire.rs:429-438`) clears `unsettled` but never removes the put of an out-of-flight commit that the next read showed was not applied.
  - **Failing case** (scripted wrapper of `crates/core/tests/multipart_abort.rs`): `script([Unknown { applied: false, may_still_commit: false }, RivalExpireFirst])`. The verb returned `Ok(AuthorizedUnattributed { epoch: 2 })` and made 2 commits. The variant's own doc expects `AlreadyAuthorized`, because this run's only unknown commit was read back unapplied and its retry lost.
  - **Effect:** the CLI then writes the `operator-expire-authorized-unattributed` audit line (`crates/server/src/cli.rs:3780`) for a run that provably wrote nothing. That breaks the brief's "claim no more than the store showed" (brief.md:395-396).
  - **Fix shape:** in `settle`, once a successful read finds none of `puts` and nothing is `held`, clear `puts`. An out-of-flight commit followed by a read of the old bytes never landed, because a `Completed` record cannot move back from authorized. Add the row above. The shipped (X) rival row (`multipart_abort.rs:1564`) has no earlier unknown outcome, so it cannot see this.
- NEEDS-HUMAN [impl] — **Nothing tests `Doubt::settle`. This is half of the doubt-tracking design.** C5 lists `replace Doubt::settle with ()` (`expire.rs:430`) as MISSED. I confirmed it by hand: with `settle` turned into a no-op, all five (X) rows still pass. The brief's "unknown outcome, unapplied" row (`multipart_abort.rs:1655`) ends in an acknowledged commit, so it never shows whether the doubt was cleared. The (Y) fates (`Unknown`, `crates/dst/tests/custodian.rs:9312`) don't either.
  - Two concrete cases answer correctly today. I added both as rows: they pass on the patch and fail under the mutant. No shipped test would catch either one regressing:
    - **(a)** `[Unknown { applied: false, may_still_commit: false }, Fail { transient: true }]` must be `Err(Stopped)`. The mutant answers `InDoubt` ("may have been applied").
    - **(b)** `[Unknown { applied: false, may_still_commit: false }, DeletedFirst]` must be `NoSuchUpload`. The mutant answers `AbsentAfterDoubt`.
  - Add (a), (b) and the T4 row to the (X) set.
- NEEDS-HUMAN [impl] — **Nothing tests a relative `--data-dir` for the expiry, so the one-shot command it prints can name the wrong store without any test failing.** C5 lists `cli.rs:3699:31 replace == with !=` as MISSED. The abort's copy of the same branch (`cli.rs:3330`) is guarded by a relative-path leg (`crates/server/tests/multipart_operator_abort.rs:928-986`). The new file always passes an absolute directory (`crates/server/tests/multipart_operator_expire.rs:105`, `:181`).
  - **Failing case under the mutant:** run `wyrd mpu expire --upload-id X --metadata-backend redb --data-dir store` from `/a`. It prints `wyrd custodian --reap-abandoned-uploads … --data-dir 'store'`, which acts on a different store when run from anywhere else.
  - Severity is low. Either add the relative-path leg (the brief's "copy, don't share" list at brief.md:289-295 omitted it) or route both verbs through one shared flag/path resolver.

## Claims in the record that are overstated (no action on the patch)

- **C4-verify count.** `check-gates.json:48` says "8 test(s) ran red". The RED leg actually reads `1 passed; 7 failed` (`gate-logs/C4-verify.log:400`). The one that passed is D10, a guard leg that brief.md:99-101 says is green on the base. So the red→green evidence is what the brief designed, and only the harness's count is wrong. Not a refutation.
- **The other three MISSED mutants are not real coverage gaps:**
  - `de_expiry_authorized → Ok(true)` (`crates/core/src/multipart.rs:2422`) accepts and rejects exactly the same inputs. `decode_session_record` runs `require_canonical` (`multipart.rs:3092`, `:2273-2283`), which still refuses `false` and `null` because they re-encode as `true`. Only the error text changes.
  - The two `state_name` mutants (`expire.rs:381`) would be killed by the server D5 leg, which asserts `Open@2`, `Completing@3` and `Aborting@3`. cargo-mutants only runs a core-crate mutant against the core crate's tests, so that leg never saw them.
  - The `ExpireStop` Display mutant (`expire.rs:223`) only changes message text. Trivial.

## Tried to refute and could not

- **Red→green and production reach.** The new file drives the real `CARGO_BIN_EXE_wyrd` over a real redb store. It does not call a re-implementation. D2 consumes the authorization through #625's real one-shot (`reconcile_step` record-only, `crates/custodian/src/reconciliation.rs:196-209`). D1 first shows the defect: a one-shot alone leaves both sessions in place. The base reds are the ones the brief predicted: unknown verb with exit 2, and an unknown field at decode.
- **Resurrection.** Every round commits `require(mpu:<id> == read)` (`expire.rs:321`). A late landing after the terminal delete gets `Conflict`; the (Y) `InFlight` fate and the (X) `DeletedFirst` row both show this.
- **Foreignness is judged where it is consumed.** See `crates/custodian/src/retirement/sessions.rs:1002-1007`. A step with no reaper honours no authorization (`d_an_authorized_foreign_session_ends_only_on_a_pass_that_reaps`). An authorization on a `wall` session ends nothing (D10). The verb and the consumer use the same identity in production (`crates/server/src/custodian.rs:520-524`).
- **Drain preconditions and order.** Only the tombstone gate at `sessions.rs:928` changed. The obligation scan, the owned-range precondition and the order (session leg before ledger walk) are untouched. D4 asserts the session is retained through the pass that clears the last obligation, and that the count is released exactly once.
- **Codec identity.** The field has one spelling and one position, and is refused under any other state or at the top level (D8). The widest-`Completed` size bound now includes the field (`multipart.rs:2671-2682`).
- **Not raised, settled under the rubric.** The tombstone term's `¬foreign` conjunct carries an in-code `// deferred: #1099` marker (`sessions.rs:993`).

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/core/src/multipart/expire.rs:429`: Settling an unapplied, out-of-flight unknown commit clears `unsettled` but retains its encoded authorization in `puts`. If that re-read finds the original unauthorized session, then the retry loses to a rival authorization, `landed()` matches the stale entry and returns `AuthorizedUnattributed` at `crates/core/src/multipart/expire.rs:303`. This invocation is known to have written nothing, so it should return `AlreadyAuthorized`; the incorrect outcome also emits the unattributed-authorization audit at `crates/server/src/cli.rs:3780`. Discard attribution candidates once their commits are conclusively settled as unapplied, while preserving candidates for commits still in flight. Add a regression using the existing scripted sequence `Unknown { applied: false, may_still_commit: false }`, then `RivalExpireFirst`; the current cases at `crates/core/tests/multipart_abort.rs:1564` and `crates/core/tests/multipart_abort.rs:1655` exercise those events separately. This confirms the frozen T4 finding.

No additional material correctness, reuse, simplification, or efficiency findings. Reviewed the target source and frozen gate evidence; no tests were rerun and no target files were changed.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: multipart metadata, admission state, fragment integrity, and the audit/event log; boundaries: admin/management → zonal metadata and fenced custodian maintenance (§14.1–§14.2).

- NEEDS-HUMAN [impl] — **Settled commit doubt can produce a misleading authorization audit.** `crates/core/src/multipart/expire.rs:429` clears the uncertainty flags but retains `puts`, which `crates/core/src/multipart/expire.rs:415` still treats as possible landings. An unapplied `CommitUnknownResult { may_still_commit: false }`, followed by a read of unchanged bytes, rules out that attempt. If the retry then loses to a rival authorization, the stale candidate nevertheless produces `AuthorizedUnattributed` at `crates/core/src/multipart/expire.rs:303`. The CLI consequently emits `operator-expire-authorized-unattributed` (`crates/server/src/cli.rs:3780`), suggesting this invocation might have authorized the deletion although it definitely wrote nothing. This weakens audit provenance under **§14.4 Repudiation** and **§14.8 Single-provider operator trust** (ADR-0011). Discard candidates whose attempts are conclusively ruled out, preserving unresolved attempts. Add a regression composing `Unknown { applied: false, may_still_commit: false }` with `RivalExpireFirst`; expect `AlreadyAuthorized` and no authorization audit from the losing invocation. The frozen `gate-logs/T4-batch-review.log` independently reports this same defect.

No additional security findings. The authorization retains the exact-byte CAS, consumption-side foreign-clock check, teardown prerequisites, and atomic admission release; the new refusal, codec, and DST cases cover those defences (§14.5 Premature GC, Clock skew, Torn write; §14.6–§14.7). No dependency or CI trust expansion appears in the diff.

Reading review only; no builds or tests run. Frozen C4-ci and C4-verify evidence reports passing relevant tests; that does not cover the compound audit race above.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C4 Verification (red→green) — Supply changed-line coverage or accept its absence — cargo-llvm-cov was unavailable, so coverage remains unmeasured despite independently passing red→green, core/custodian, DST, and feature-build checks; `gate-logs/C4-diff-cov.log:10`, `reviewer-green-pinned.log:19`.
- [ ] C5 Causal adequacy — Correct attribution after a proved-unapplied unknown commit followed by a rival authorization — stale candidate bytes incorrectly produce AuthorizedUnattributed and an audit instead of AlreadyAuthorized; `target/crates/core/src/multipart/expire.rs:303`, `target/crates/core/src/multipart/expire.rs:415`, `reviewer-regression.log:36`.
- [ ] T4 Contribution — Confirm closed/rejected prior art by affected file path — the brief records path-specific merged history but exposes only a keyword PR search, and the supplied target has one synthetic commit; contribution-artifact auditing itself is N/A until publish; `brief.md:354`, `brief.md:360`, `reviewer-integrity.log:3`, `gate-logs/T4-contribution.log:10`.
- [ ] T5 Judgment — Decide the merge-time format policy for this closed-record addition — older readers reject authorized records, while ADR-0050 remains Proposed and would require an epoch if accepted before merge; `brief.md:430`, `brief.md:441`, `target/docs/design/adr/0050-upgrade-and-metadata-migration-policy.md:4`, `target/docs/design/adr/0050-upgrade-and-metadata-migration-policy.md:61`.
- [ ] Validation — fitness-to-purpose — Accept the operator's reclamation tradeoff — ending the tombstone frees its admission slot but changes subsequent Complete retries from the saved publication to NoSuchUpload; automated deletion behavior passed, while operational suitability remains a sign-off decision; `target/docs/design/architecture/06-runtime-view.md:98`, `target/crates/server/tests/multipart_operator_expire.rs:548`.
- [ ] C4-diff-cov — Tool absence is explicit; no changed-line coverage was measured; `gate-logs/C4-diff-cov.log:10`.
- [ ] **The T4 blocking finding reproduces when run. The verb reports a write it never made.** In `crates/core/src/multipart/expire.rs:287`/`:303`, `landed` is "the read found one of `doubt.puts`". `puts` is only ever appended to (`expire.rs:405-406`). `settle` (`expire.rs:429-438`) clears `unsettled` but never removes the put of an out-of-flight commit that the next read showed was not applied.
- [ ] **Nothing tests `Doubt::settle`. This is half of the doubt-tracking design.** C5 lists `replace Doubt::settle with ()` (`expire.rs:430`) as MISSED. I confirmed it by hand: with `settle` turned into a no-op, all five (X) rows still pass. The brief's "unknown outcome, unapplied" row (`multipart_abort.rs:1655`) ends in an acknowledged commit, so it never shows whether the doubt was cleared. The (Y) fates (`Unknown`, `crates/dst/tests/custodian.rs:9312`) don't either.
- [ ] **Nothing tests a relative `--data-dir` for the expiry, so the one-shot command it prints can name the wrong store without any test failing.** C5 lists `cli.rs:3699:31 replace == with !=` as MISSED. The abort's copy of the same branch (`cli.rs:3330`) is guarded by a relative-path leg (`crates/server/tests/multipart_operator_abort.rs:928-986`). The new file always passes an absolute directory (`crates/server/tests/multipart_operator_expire.rs:105`, `:181`).
- [ ] `crates/core/src/multipart/expire.rs:429`: Settling an unapplied, out-of-flight unknown commit clears `unsettled` but retains its encoded authorization in `puts`. If that re-read finds the original unauthorized session, then the retry loses to a rival authorization, `landed()` matches the stale entry and returns `AuthorizedUnattributed` at `crates/core/src/multipart/expire.rs:303`. This invocation is known to have written nothing, so it should return `AlreadyAuthorized`; the incorrect outcome also emits the unattributed-authorization audit at `crates/server/src/cli.rs:3780`. Discard attribution candidates once their commits are conclusively settled as unapplied, while preserving candidates for commits still in flight. Add a regression using the existing scripted sequence `Unknown { applied: false, may_still_commit: false }`, then `RivalExpireFirst`; the current cases at `crates/core/tests/multipart_abort.rs:1564` and `crates/core/tests/multipart_abort.rs:1655` exercise those events separately. This confirms the frozen T4 finding.
- [ ] **Settled commit doubt can produce a misleading authorization audit.** `crates/core/src/multipart/expire.rs:429` clears the uncertainty flags but retains `puts`, which `crates/core/src/multipart/expire.rs:415` still treats as possible landings. An unapplied `CommitUnknownResult { may_still_commit: false }`, followed by a read of unchanged bytes, rules out that attempt. If the retry then loses to a rival authorization, the stale candidate nevertheless produces `AuthorizedUnattributed` at `crates/core/src/multipart/expire.rs:303`. The CLI consequently emits `operator-expire-authorized-unattributed` (`crates/server/src/cli.rs:3780`), suggesting this invocation might have authorized the deletion although it definitely wrote nothing. This weakens audit provenance under **§14.4 Repudiation** and **§14.8 Single-provider operator trust** (ADR-0011). Discard candidates whose attempts are conclusively ruled out, preserving unresolved attempts. Add a regression composing `Unknown { applied: false, may_still_commit: false }` with `RivalExpireFirst`; expect `AlreadyAuthorized` and no authorization audit from the losing invocation. The frozen `gate-logs/T4-batch-review.log` independently reports this same defect.
- [ ] C4 diff coverage: changed lines executed by the patch's tests unverifiable — cargo-llvm-cov is not installed, so diff coverage was not measured
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- [ ] **D4 requires a scheduler change that the scope excludes.** `brief.md:57-59` requires the session to be gone “after the pass that clears the last” owned entry or retirement obligation, while `brief.md:159-162` permits only the terminal eligibility change and leaves teardown unchanged. On the target, `crates/custodian/src/retirement.rs:585-591` runs the session leg first and the obligation ledger second; `crates/custodian/src/retirement/sessions.rs:930-935` retains a session while an obligation remains. Consequently, a pass that drains the last obligation leaves the session until a subsequent pass. The sibling test explicitly allows this (`crates/server/tests/multipart_operator_abort.rs:76-79`). Revise D4 to assert retention through the obligation-clearing pass, then deletion and exactly one count release on a bounded subsequent pass. Otherwise the criterion smuggles in a second change to drain scheduling.
- [ ] **The promised CAS and ambiguous-commit behavior have no falsifying test.** `brief.md:147` requires an exact-byte CAS, and `brief.md:281-282` requires lost-CAS and unknown-outcome recovery, but D1–D9 and the negation runs (`brief.md:39-83`, `:212-220`) exercise sequential redb subprocesses and codec cases. Removing the authorization CAS precondition, or treating an unknown commit as a definite failure, can satisfy those legs. The copied harness drops the store between commands because redb holds an exclusive lock (`crates/server/tests/multipart_operator_abort.rs:5-9`); its backend supplies no injected ambiguity (`crates/metadata-redb/src/lib.rs:298-324`). Target `AGENTS.md:203-205` requires seeded Tier-0 coverage for a new concurrent or destructive path, and the sibling's separate coverage explicitly exercises a commit that lands and is drained before reread (`crates/dst/tests/custodian.rs:8900-8903`). Add scoped deterministic coverage for rival authorization/deletion and unknown commit outcomes, including the absent-after-doubt result, with a mutation that removes the CAS turning it red. The sibling abort's existing tests do not exercise the new expiry function.
- [ ] **The deletion predicate is left with two different meanings.** `brief.md:132` says to preserve `Completed ∧ foreign ∧ authorized`, matching the plan-of-record predicate at target `docs/design/proposals/draft/0016-multipart-commit-protocol.md:2211-2213`, but `brief.md:284-290` makes the consumption-time `foreign` check optional. D5 only checks the CLI's authorization-time refusal. An authorized record consumed under a reaper context that owns its clock would therefore bypass `Tombstone::Retain` under the permitted implementation. Clock ownership is relative to the consuming context (`crates/custodian/src/reaper.rs:330-341`), not intrinsically established by the stored authorization. Also, the terminal drain currently has no clock-source identity (`crates/custodian/src/retirement.rs:579-583`), so the checking alternative needs context plumbing beyond the advertised one custodian edit. Resolve the predicate explicitly, account for that scope, and specify a consumption-side test for an authorized record whose clock the consuming reaper owns.
- [ ] size backstop — this slice is behaving oversized: patch is 196 KB (threshold 100 KB). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Close the reproduced bug and the two test gaps; change nothing else (production logic and scope are sound, size is mostly tests). 1. Fix Doubt::settle (crates/core/src/multipart/expire.rs:429): once a successful read finds none of `puts` and nothing is still in flight, drop the cancelled attempts from `puts`, keeping any attempt that may still commit. Today a cancelled attempt that never landed, followed by a rival authorization, wrongly returns AuthorizedUnattributed and emits the operator-expire-authorized-unattributed audit line (cli.rs:3780); it must return AlreadyAuthorized. 2. Add (X) rows to crates/core/tests/multipart_abort.rs: - [Unknown{applied:false,may_still_commit:false}, RivalExpireFirst] -> AlreadyAuthorized (two commits attempted, no write attributed to this verb); - [Unknown{applied:false,may_still_commit:false}, Fail{transient:true}] -> Err(Stopped), not InDoubt; - [Unknown{applied:false,may_still_commit:false}, DeletedFirst] -> NoSuchUpload, not AbsentAfterDoubt. These must kill the "replace Doubt::settle with ()" mutant. 3. Add a relative --data-dir leg to crates/server/tests/multipart_operator_expire.rs, copied from abort's (crates/server/tests/multipart_operator_abort.rs:928-986), so the printed one-shot names the right store; must kill the cli.rs:3699 `==`->`!=` mutant.
- By / date: Eduard Ralph / 2026-12-03

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
