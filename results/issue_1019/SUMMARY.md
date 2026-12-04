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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (9 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: unverifiable — cargo-llvm-cov is not installed, so diff coverage was not measured
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 78 mutants tested in 53m: 4 missed, 61 caught, 13 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 11.05s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1019: add `wyrd mpu expire` so an operator can release a foreign-clocked completed upload through the custodian’s existing terminal deletion.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The remaining absorbing state, permitted operator authority, and durable-state falsifiers are explicit; the already-shipped alarm is excluded (`brief.md:15`, `brief.md:30`, `brief.md:42`). |
| C2 Reproduction (red pre-fix) | PASS | Independent base run reproduced missing verb/codec behavior: nine tests ran, eight failed and the local-clock guard passed (`review-red.log:23`, `review-red.log:463`). |
| C3 Change | PASS | The patch stays within the authorized expiry surface and preserves teardown ordering and deletion preconditions (`crates/custodian/src/retirement.rs:603`, `crates/custodian/src/retirement/sessions.rs:934`; `brief.md:207`). |
| C4 Verification (red→green) | NEEDS-HUMAN | Decide whether to accept unmeasured changed-line coverage — `cargo-llvm-cov` is absent, so that advisory dependency remains unexercised despite independently passing red→green, core, terminal, DST and TiKV checks (`gate-logs/C4-diff-cov.log:10`, `review-restored-green.log:18`). |
| C5 Causal adequacy | PASS | The authorized session gains the missing exit while unauthorized/local sessions remain retained; the consumer establishes foreignness and preserves CAS/teardown safeguards, with no capability probe masking a load-time cause (`crates/custodian/src/retirement/sessions.rs:928`, `crates/custodian/src/retirement/sessions.rs:1002`, `crates/server/tests/multipart_operator_expire.rs:498`). |
| T1 Structure | PASS | Backend dependency direction and clock ownership remain intact: core uses the metadata trait, server selects concrete stores, and the consuming identity is passed privately (`crates/core/src/multipart/expire.rs:277`, `crates/server/src/cli.rs:3713`, `crates/custodian/src/reconciliation.rs:188`). |
| T2 Shape | PASS | Legacy absent-field bytes remain stable and malformed authorization spellings cannot enter a valid session; living architecture documents cover the new persisted field and verb (`crates/core/src/multipart.rs:2400`, `crates/core/src/multipart.rs:3086`, `crates/server/tests/multipart_operator_expire.rs:844`, `docs/design/architecture/06-runtime-view.md:98`). |
| T3 Runtime | PASS | Retries terminate within the commit budget, backend waits inherit the bounded-operation contract, and no new clock read mixes lifecycle epochs; seeded cuts exercise late commits and prevent resurrection/double release (`crates/core/src/multipart/expire.rs:319`, `crates/traits/src/lib.rs:1326`, `crates/dst/tests/custodian.rs:10082`, `review-dst.log:250`). |
| T4 Contribution | N/A | Commit/PR artifacts are intentionally absent at Check; their substantive audit must rerun at publish, so this deferred row is not a finding (`gate-logs/T4-contribution.log:10`). Path-based prior-art and completed batch-review evidence are recorded below. |
| T5 Judgment | PASS | The prior round’s attribution and relative-directory concerns are discharged by the requested outcome assertions and executable printed-command test; remaining mutant survivors do not establish a current logic defect (`crates/core/tests/multipart_abort.rs:1736`, `crates/core/tests/multipart_abort.rs:1775`, `crates/core/tests/multipart_abort.rs:1822`, `crates/server/tests/multipart_operator_expire.rs:977`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the operator tradeoff — expiry permanently removes completion-retry history, and older closed-record decoders reject authorized records; ADR-0050 is still Proposed in this target, so sign-off must resolve any format-epoch obligation if accepted before merge (`docs/design/architecture/06-runtime-view.md:98`, `docs/design/adr/0050-upgrade-and-metadata-migration-policy.md:4`, `brief.md:430`, `brief.md:441`). |

No implementation defect was found. The remaining decisions concern the unavailable coverage measurement and the documented operator/compatibility tradeoffs. This is advisory evidence, not acceptance.

Source citations above and below resolve under `$PDCA_TARGET`; brief and log citations resolve in the review sandbox. The disposable target matches the supplied patch: reverse-apply checking succeeded, and the tracked diff before stashing and after restoration compared byte-identically. The added test was retained during the base run. No target-state caveat was needed.

Independent verification passed on the restored patch:

| Check run from the target | Observed result | Evidence |
|---|---|---|
| `cargo test --offline --locked -p wyrd-server --test multipart_operator_expire`, with fix stashed, then restored | Base: 1 passed / 8 failed; restored: 9 passed. The red failures name the unknown verb and rejected authorization field. | `review-red.log:23`, `review-red.log:463`, `review-restored-green.log:18`, `review-red-green.log:29` |
| `cargo test --offline --locked -p wyrd-core --test multipart_abort` | 34 passed, including settled doubt followed by rival expiry, definite failure, or deletion, plus retained in-flight doubt. | `review-core.log:111`, `review-core.log:130` |
| `cargo test --offline --locked -p wyrd-custodian --test multipart_session_terminal` | 44 passed, including retention without a reaper and deletion with the correct consuming identity. | `review-terminal.log:46`, `review-terminal.log:84` |
| `RUSTFLAGS="--cfg madsim" MADSIM_TEST_NUM=50 cargo test --offline --locked -p wyrd-dst --test custodian operator_expire` | All three expiry tests passed, including cut reachability and unknown-outcome fates. | `review-dst.log:245` |
| `cargo clippy --offline --locked -p wyrd-metadata-tikv --features tikv --tests`; `cargo clippy --offline --locked -p wyrd-server --features tikv,etcd --tests` | Both exited 0 with the real feature builds; `WYRD_TIKV_TOOLCHAIN=1`. | `review-tikv.log:183`, `review-tikv.log:358` |
| `cargo fmt --all -- --check`, `typos`, docs lint, `git diff --check` | All exited 0. | `review-static.log:1` |
| `python3 docs/publishing/tools/render_site.py --check --out ../pdca-reviewer-1019-docs` | Rendered 102 pages; link audit passed. | `review-docs-render.log:2` |

Build and temporary directories were confined to this harness sandbox through `CARGO_TARGET_DIR` and `TMPDIR`. The real redb subprocess tests exercised the printed one-shot from another directory; this operator path needs no additional visual/manual reproduction.

The frozen gates support the following narrower conclusions; their instance-root wrappers were not invoked from another checkout:

- **C4-ci: PASS from captured full-suite evidence.** The log shows typos and docs rendering, normal workspace checks, conformance/statics, the new core rows, and seeded DST, ending with all checks passed (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:981`, `gate-logs/C4-ci.log:4640`, `gate-logs/C4-ci.log:5176`, `gate-logs/C4-ci.log:5297`). The independent focused checks above complement that evidence; they are not described as another full-suite run.
- **C4-verify and host-tikv: PASS, independently corroborated.** The captured red leg reports eight failures from nine executed tests, and the green leg reports nine passes; the feature log finishes both compile commands (`gate-logs/C4-verify.log:10`, `gate-logs/C4-verify.log:472`, `gate-logs/host-tikv.log:2`).
- **C4-diff-cov: NEEDS-HUMAN, tool availability only.** Its log explicitly says no coverage was measured; an independent `cargo llvm-cov --version` also returned “no such command.” This is not a patch verification failure (`gate-logs/C4-diff-cov.log:10`).
- **C5-mutants: advisory FAIL retained, not relabeled green.** The captured campaign reports 78 tested, 61 caught, 13 unviable and four missed. I inspected all four listed survivors; the full 53-minute campaign was not repeated (`gate-logs/C5-mutants.log:10`).
- **T4-batch-review: PASS from captured evidence.** Three completed passes report no findings (`gate-logs/T4-batch-review.log:10`). **T4-contribution: N/A**, deferred to the mandatory publish audit (`gate-logs/T4-contribution.log:10`).

The four surviving mutants do not overturn causal adequacy:

- Replacing `de_expiry_authorized` with `Ok(true)` removes one rejection layer, but `decode_session_record` still compares the re-encoded record to the input; false/null cannot equal the canonical true spelling. The integration test checks both invalid spellings and absent/present byte identity (`crates/core/src/multipart.rs:3086`, `crates/server/tests/multipart_operator_expire.rs:844`). This is redundant protection at the exercised session-codec boundary, not evidence that the actual decoder accepts those spellings.
- The two `state_name` substitutions would violate the integration test’s exact `Open@2`, `Completing@3` and `Aborting@3` assertions (`crates/server/tests/multipart_operator_expire.rs:721`). The mutation log does not reveal its selected test command, so I cannot claim those mutants were independently killed; its misses do not establish absence of end-to-end coverage.
- The `ExpireStop::fmt` survivor identifies an unasserted diagnostic detail. Typed failure causes and classifications are asserted, while the actual formatter contains the relevant messages (`crates/core/src/multipart/expire.rs:227`, `crates/core/tests/multipart_abort.rs:1775`). This is a limited diagnostic-test gap, not a demonstrated authorization/deletion defect.

Prior-art investigation corroborated the brief using affected paths. GitHub history at the stated base for `crates/server/src/cli.rs`, `crates/core/src/multipart.rs`, and `crates/custodian/src/retirement/sessions.rs` contains the abort, reaper and terminal-drain predecessors. Path-scoped closed-PR searches found those predecessors and no competing expiry implementation; all three corresponding closed/unmerged searches returned zero matches. The closed `"mpu expire"` search returned the design proposal. Queries and compact results are preserved in `review-prior-art.json:1`, including the empty rejected-work searches at `review-prior-art.json:175`. This supports the stated new-feature disposition; it is not a claim that GitHub text search indexes every diff.

The standing rubric was applied to serialization identity, metadata validation, dependency direction, clock ownership, bounded awaits, and seeded concurrent/destructive coverage. The tombstone-window conjunct already deferred to #1099 remains settled (`crates/custodian/src/retirement/sessions.rs:993`); the previously accepted scope/size decision is not reopened (`brief.md:472`). Tier-1 disk-fault and Tier-2 kill/reconstruct observation can complement this custodian change later; the supplied criterion is discharged through real redb and the required Tier-0 model.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1019 (`wyrd mpu expire`)

**Verdict: not refuted.** I tried to break the evidence, the fix and the verdict, rebuilt the patch in a scratch copy and re-ran the proof myself. Every attack below failed. **No finding needs a human or another build (no NEEDS-HUMAN items).** The bullets record what I tried, so sign-off can see what was covered. Line numbers are on `$PDCA_TARGET`, which has the patch applied.

## The evidence

- **I re-ran red→green and it holds.** I copied the target to scratch.
  - **Green:** `cargo test -p wyrd-server --test multipart_operator_expire` passed 9 of 9.
  - **Red:** I reverted the five production files to base and kept the new test. 8 failed and 1 passed. Each failure was for the right reason:
    - `unknown mpu verb \`expire\`` for D1–D7 and the relative-`--data-dir` leg;
    - D8 failed with `unknown field \`operator_expiry_authorized\``;
    - D9 failed because abort's stderr does not name `expire`.
  - The one pass on base is D10 (`crates/server/tests/multipart_operator_expire.rs:933`). The brief made it a guard leg that is green on base by design.
  - Every leg drives the real binary (`CARGO_BIN_EXE_wyrd`) over a real redb store. None runs a copy of production code.
- **One gate claim is overstated (wording only).** The C4-verify `path_line` in `check-gates.json` says "9 test(s) ran red". The log (`gate-logs/C4-verify.log:472`) and my own run show **8 red + 1 guard leg green**. The gate result is right; only the summary sentence overcounts.
- **D4's conditional retention check really runs.** The leg asserts "retained through the one-shot that clears the last obligation" only inside an `else if owed_before` branch (`multipart_operator_expire.rs:676-684`). I suspected that branch never fires.
  - I logged each run. The branch fires at one-shot 4 (`owed_before=true owed=false owning=false present=true`), and the delete follows at one-shot 5.
  - The order is forced by production, not by luck. The ledger walk waits on a session obligation while the session still owns `sidx:` entries (`crates/custodian/src/retirement/marks.rs:250-259`).
  - I then swapped the drain's order (`walk_ledger` before `sessions::reconcile`, `crates/custodian/src/retirement.rs:606-607`). D4 went red at `:679-683`. So D4 does pin the order the brief forbids changing.
  - Optional hardening, not a defect: the leg never asserts that this branch fired (`:699-702` checks only `ended_owing_obligation && ended_owning_entry`). A future drain-timing change could make it vacuous without anyone noticing.
- **Negation 6 holds.** I made `expiry_authorized` (`crates/custodian/src/retirement/sessions.rs:1002-1007`) honour any reaper, so it no longer checks that the session is foreign. D10 went red at `multipart_operator_expire.rs:951-955`: the wall-clocked authorized record was deleted.

## The fix

- **Core verb's doubt handling (`crates/core/src/multipart/expire.rs:436-473`): no case found that breaks it.** I traced cases the (X) rows do not script directly:
  - a held commit (`may_still_commit`), then an out-of-flight unknown on the same bytes, then a rival authorization → `AuthorizedUnattributed`;
  - a held commit, then a read that fails → `InDoubt`;
  - a held commit, then the record is gone → `AbsentAfterDoubt`;
  - an out-of-flight commit with `applied:true`, then a read that fails → `InDoubt`;
  - a held commit kept until the rounds run out → `InDoubt{may_still_commit}`.

  Each answers no more than the reads showed. The CAS (`:325`) blocks resurrection; the `DeletedFirst` row and DST `Fate::InFlight` exercise this, and both ran green under C4-ci (`gate-logs/C4-ci.log:989,5177`). The bug the last sign-off reproduced (a settled cancelled attempt followed by a rival → `AlreadyAuthorized`) is fixed in `settle` (`:456-473`), and the three rows it asked for are present and green (`C4-ci.log:985-987`).
- **Clock identity: no gap between where the verb checks and where the custodian consumes.** The verb refuses against `WALL_CLOCK_SOURCE` (`expire.rs:372`). The consumer compares against the step's reaper `clock_source`, which every production reaper shape sets to that same constant (`crates/server/src/custodian.rs:523`).
  - The fleet loop's only retirement-bearing pass carries the reaper (`custodian.rs:847`). So production never runs the leg with `clock_source: None`, the case where no authorization is honoured.
  - The fleet arm is covered by `d_an_authorized_foreign_session_ends_only_on_a_pass_that_reaps` (`C4-ci.log:2075`).
- **No path overwrites the authorization.** No production code rebuilds a `Completed` state from an existing one; the only constructors are `completed()` from `Completing` and `expiry_authorized()`. The post-restore pass treats `Completed` as `Settled` (`crates/custodian/src/restore.rs:1139`). An authorization can't be silently dropped or carried forward.
- **Missing `¬foreign` on the tombstone term: not raised.** It is marked `// deferred: #1099` (`sessions.rs:993`), which the rubric treats as settled. It is also unreachable today: `ReaperPolicy` defaults the tombstone input to `Retain` (`crates/custodian/src/reaper.rs:316`), and the server only uses the default.

## The verdict and the C5 survivors

- **`state_name` → `""` / `"xyzzy"` (`expire.rs:385`) is not a real gap.** cargo-mutants only ran the mutated package's tests (≈6 s per mutant, core only). I applied `Open => ""` and ran the server suite: D5 went red at `multipart_operator_expire.rs:758-761`, because the refusal no longer names `Open@2`.
- **`de_expiry_authorized` → `Ok(true)` (`crates/core/src/multipart.rs:2421`) behaves the same as the real code in production.** `decode_session_record` re-encodes the record and compares bytes (`multipart.rs:3092`). So `false` or `null` read as `true` still fails to decode, and no production code decodes `SessionRecord` any other way.
- **`ExpireStop` Display → empty (`expire.rs:227`) survives because nothing tests that text.** If it broke, the operator's stderr on an `InDoubt`/`Stopped` exit would lose its cause. That is a cosmetic, optional test addition, not a correctness defect.
- **C4-diff-cov is unverifiable because `cargo-llvm-cov` is not installed.** That is a missing tool, not evidence against the fix.
- **One question was already open before this review.** ADR-0050 is Proposed; once Accepted, it would require a format epoch for a field added to a closed record. The brief leaves this to sign-off, and I found nothing that changes it.

Attacks tried and failed:
- the red→green proof, re-run independently;
- whether D4 is vacuous, and a drain-reorder negation;
- negation 6 (drop the consumer's `foreign` check);
- doubt-settling cases beyond the scripted rows;
- a mismatch between the verb's clock and the consumer's;
- an authorization dropped by another writer;
- the four C5 survivors.

Nothing here needs a human decision or another round with the builder.
<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. This diff is clean on both advisory lenses: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified.

Reviewed the expiry CAS and unknown-outcome handling, session serialization, clock-identity plumbing, terminal-delete preconditions, CLI behavior, and tests against `$PDCA_TARGET`. The four surviving mutants do not establish an additional actionable finding.

Validation used the frozen gate evidence: C4-ci passed; C4-verify recorded nine passing tests post-fix and eight failures pre-fix. Diff coverage was unavailable because cargo-llvm-cov was not installed. No tests were rerun or target files modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: multipart session/admission metadata, commit atomicity and audit events; boundaries: admin/management, zonal metadata and fenced custodian maintenance (§14.1–§14.2).

No security findings in this diff. The operator expiry preserves the reviewed defences:

- `crates/server/src/cli.rs:3663` validates the single-session command before opening the store. `crates/core/src/multipart/expire.rs:324` conditions authorization on the exact session bytes, preventing resurrection after concurrent deletion; it deletes nothing and leaves admission accounting untouched (§14.5 Torn write / half-commit observable; §14.8 Single-provider operator trust).
- `crates/custodian/src/retirement/sessions.rs:1002` requires authorization and a known, different consuming clock. The terminal path at `crates/custodian/src/retirement/sessions.rs:928` preserves the teardown checks and atomic count release; reconciliation remains fenced at `crates/custodian/src/reconciliation.rs:150`. The override changes tombstone retention, not fragment reclamation grace (§14.5 Premature GC, Clock skew, Split-brain custodian).
- The negative assertions remain meaningful: outstanding teardown prevents deletion (`crates/server/tests/multipart_operator_expire.rs:667`), invalid authorization encodings are rejected (`crates/server/tests/multipart_operator_expire.rs:867`), local-clock authorization is ineffective (`crates/server/tests/multipart_operator_expire.rs:933`), and delayed authorization cannot resurrect a deleted session (`crates/dst/tests/custodian.rs:10113`). No missing abuse-case test identified for the changed defence (§14.6–§14.7).

Read-only review against the target threat model, SECURITY.md and relevant ADRs. Frozen C4 evidence reports the CLI, concurrency and DST cases passing. C5's four surviving mutants were inspected; they do not establish a security defect. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C4 Verification (red→green) — Decide whether to accept unmeasured changed-line coverage — `cargo-llvm-cov` is absent, so that advisory dependency remains unexercised despite independently passing red→green, core, terminal, DST and TiKV checks (`gate-logs/C4-diff-cov.log:10`, `review-restored-green.log:18`).
- [x] Validation — fitness-to-purpose — Accept the operator tradeoff — expiry permanently removes completion-retry history, and older closed-record decoders reject authorized records; ADR-0050 is still Proposed in this target, so sign-off must resolve any format-epoch obligation if accepted before merge (`docs/design/architecture/06-runtime-view.md:98`, `docs/design/adr/0050-upgrade-and-metadata-migration-policy.md:4`, `brief.md:430`, `brief.md:441`).
- [x] C4 diff coverage: changed lines executed by the patch's tests unverifiable — cargo-llvm-cov is not installed, so diff coverage was not measured
- [x] **D4 requires a scheduler change that the scope excludes.** `brief.md:57-59` requires the session to be gone “after the pass that clears the last” owned entry or retirement obligation, while `brief.md:159-162` permits only the terminal eligibility change and leaves teardown unchanged. On the target, `crates/custodian/src/retirement.rs:585-591` runs the session leg first and the obligation ledger second; `crates/custodian/src/retirement/sessions.rs:930-935` retains a session while an obligation remains. Consequently, a pass that drains the last obligation leaves the session until a subsequent pass. The sibling test explicitly allows this (`crates/server/tests/multipart_operator_abort.rs:76-79`). Revise D4 to assert retention through the obligation-clearing pass, then deletion and exactly one count release on a bounded subsequent pass. Otherwise the criterion smuggles in a second change to drain scheduling.
- [x] **The promised CAS and ambiguous-commit behavior have no falsifying test.** `brief.md:147` requires an exact-byte CAS, and `brief.md:281-282` requires lost-CAS and unknown-outcome recovery, but D1–D9 and the negation runs (`brief.md:39-83`, `:212-220`) exercise sequential redb subprocesses and codec cases. Removing the authorization CAS precondition, or treating an unknown commit as a definite failure, can satisfy those legs. The copied harness drops the store between commands because redb holds an exclusive lock (`crates/server/tests/multipart_operator_abort.rs:5-9`); its backend supplies no injected ambiguity (`crates/metadata-redb/src/lib.rs:298-324`). Target `AGENTS.md:203-205` requires seeded Tier-0 coverage for a new concurrent or destructive path, and the sibling's separate coverage explicitly exercises a commit that lands and is drained before reread (`crates/dst/tests/custodian.rs:8900-8903`). Add scoped deterministic coverage for rival authorization/deletion and unknown commit outcomes, including the absent-after-doubt result, with a mutation that removes the CAS turning it red. The sibling abort's existing tests do not exercise the new expiry function.
- [x] **The deletion predicate is left with two different meanings.** `brief.md:132` says to preserve `Completed ∧ foreign ∧ authorized`, matching the plan-of-record predicate at target `docs/design/proposals/draft/0016-multipart-commit-protocol.md:2211-2213`, but `brief.md:284-290` makes the consumption-time `foreign` check optional. D5 only checks the CLI's authorization-time refusal. An authorized record consumed under a reaper context that owns its clock would therefore bypass `Tombstone::Retain` under the permitted implementation. Clock ownership is relative to the consuming context (`crates/custodian/src/reaper.rs:330-341`), not intrinsically established by the stored authorization. Also, the terminal drain currently has no clock-source identity (`crates/custodian/src/retirement.rs:579-583`), so the checking alternative needs context plumbing beyond the advertised one custodian edit. Resolve the predicate explicitly, account for that scope, and specify a consumption-side test for an authorized record whose clock the consuming reaper owns.
- [x] size backstop — this slice is behaving oversized: patch is 211 KB (threshold 100 KB). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-03

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- issue_1019 follow-up: if ADR-0050 (upgrade & metadata-migration policy) is Accepted before #1019 merges, the new `operator_expiry_authorized` field on the closed `mpu:` session record needs a format epoch — file/track as a follow-up, not a blocker.
