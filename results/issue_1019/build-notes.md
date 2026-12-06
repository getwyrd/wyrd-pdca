# build-notes — issue 1019 / mpu-foreign-clock-expiry (iteration 2)

Builder (Do beat) rationale. **Withheld from the reviewer**; for the human at sign-off.
Target: `getwyrd/wyrd @ main` = `48057b1` (worktree `$PDCA_WORKTREE`, detached). Every `path:line`
below is on the patched tree unless marked *base* or *v1*.

## What this iteration does, and what it leaves alone

The iteration-1 carry-forward asked for three things and nothing else ("production logic and scope
are sound"). This iteration starts from v1's `patch.diff` unchanged and edits exactly three files
on top of it. Every other file of the patch is byte-identical to v1: I checked each with `cmp`
against `48057b1` + v1's patch, and 13 of 16 are the same.

| File | v1 → v2 change |
|---|---|
| `crates/core/src/multipart/expire.rs` | the `Doubt::settle` fix (item 1) and its docs |
| `crates/core/tests/multipart_abort.rs` | the three (X) rows the sign-off named (item 2), plus one row that binds the other half of the fix |
| `crates/server/tests/multipart_operator_expire.rs` | the relative `--data-dir` leg (item 3) and three helpers copied from abort's file |

`patch.diff` is now 216 KB, up from 200 KB. `git apply --cached --check` against a `48057b1` index
is clean. It still touches the same 16 files.

### 1. `Doubt::settle` (`crates/core/src/multipart/expire.rs:456-473`)

**The defect (T4 blocking finding, also reproduced by the reviewer).** v1's `Doubt::puts` was a
`Vec<Bytes>` that was only ever appended to (*v1* `expire.rs:405-406`). `settle` cleared
`unsettled` but never removed a put. So in the sequence below the verb claimed a write it never
made:

1. A commit answers `CommitUnknownResult { may_still_commit: false }` and was not applied.
2. The next read finds the session unchanged. That proves the commit never landed, and it cannot
   land later.
3. The retry loses to a rival expiry.
4. The next read finds the authorized bytes. They equal the stale put, so `landed` was true and the
   verb answered `AuthorizedUnattributed` (*v1* `expire.rs:303`).
5. The CLI then audited `operator-expire-authorized-unattributed` (`crates/server/src/cli.rs:3780`).

The right answer is `AlreadyAuthorized`, which carries no audit line (`cli.rs:3787-3791`).

**The fix.** It follows the sign-off: "once a successful read finds none of `puts` and nothing is
still in flight, drop the cancelled attempts from `puts`, keeping any attempt that may still
commit."

- `puts` is now `Vec<Attempt>` (`expire.rs:397-407`). Each `Attempt` (`:410-420`) carries:
  - its encoded `put`;
  - `in_flight_on: Option<Bytes>`. This is the session bytes the batch requires, set only when the
    store said `may_still_commit` (`observe`, `:423-433`, at `:426`).
- `settle` (`:456-473`) keeps the two existing steps: clear `unsettled`, and clear `held` once its
  required bytes are gone. It then adds one step. When the read found none of the puts
  (`!self.landed(found)`), it keeps only attempts still in flight on exactly the bytes found
  (`:465-472`). That drops:
  - every out-of-flight attempt. It did not land before this read, because an authorized session
    is never written back, only deleted. It cannot land after the read either.
  - every in-flight attempt whose required bytes are gone. That is the same rule `held` already
    applies.
- An attempt still in flight on the bytes found is kept. It may yet land, and a later read that
  finds its put cannot tell it from a rival's.
- Docs updated to match:
  - the module doc paragraph on doubt (`:65-70`);
  - `AlreadyAuthorized`'s variant doc (`:117-120`), which now names the settled-doubt path.
- No public signature, outcome variant or CLI mapping changed.

**Why per-attempt rather than `if held.is_none() { puts.clear() }`.** The literal reading of
"nothing is still in flight" would clear the whole vector only when `held` is `None`. That is
observably equivalent today, because every put of one expiry is the same authorized bytes, but it
leans on that coincidence:

- `held` records only the *first* `may_still_commit` outcome (`:403-405`, mirroring *base*
  `abort.rs:623-626`);
- with `held` set, the clear-all variant would keep out-of-flight attempts that a read had already
  ruled out.

Cost of the per-attempt form: the `Attempt` struct (10 lines with docs), one constructor change in
`observe` (+3 lines) and a `retain` (+8 lines). The clear-all form is about 3 lines. I chose the
per-attempt form because it states the sign-off's rule ("drop the cancelled attempts, keep any
that may still commit") directly, and the new in-flight row below binds it.

### 2. (X) rows (`crates/core/tests/multipart_abort.rs:1720-1887`)

All rows run through the existing scripted wrapper over the in-memory redb store. Shared prefix:
`UNAPPLIED_OUT_OF_FLIGHT` (`:1724`) = `Unknown { applied: false, may_still_commit: false }`.

| Row | Script | Asserts (store state first, then the answer) |
|---|---|---|
| `x_a_settled_doubt_then_a_rival_expiry_answers_already_authorized` (`:1736`) | `[UNAPPLIED_OUT_OF_FLIGHT, RivalExpireFirst]` | the record is the rival's authorization; the rival ran; **two commits**, each the expire batch; `mpuctl` unchanged; then `AlreadyAuthorized { epoch: 2 }` |
| `x_a_settled_doubt_then_a_plain_fault_ends_stopped_not_in_doubt` (`:1775`) | `[UNAPPLIED_OUT_OF_FLIGHT, Fail { transient: true }]` | `Err(Stopped)`, not `InDoubt`; `classify` is `Transient`, not `Indeterminate`; the cause is `ExpireStop::Store(TransientFault)`; two commits; the record as planted; `mpuctl` unchanged |
| `x_a_settled_doubt_then_the_terminal_delete_answers_no_such_upload` (`:1822`) | `[UNAPPLIED_OUT_OF_FLIGHT, DeletedFirst]` | no `mpu:` record (no resurrection); count one lower (the delete's release); two commits; then `NoSuchUpload`, not `AbsentAfterDoubt` |
| `x_a_commit_still_in_flight_then_a_rival_expiry_claims_no_attribution` (`:1859`), **extra** | `[Hold, RivalExpireFirst]` | `AuthorizedUnattributed { epoch: 2 }`; two commits; the held batch, released afterwards, answers `Conflict`; the record is authorized; `mpuctl` unchanged |

The fourth row is the one addition beyond the sign-off's list. The first three only bind the
"drop" half of the fix. Without the fourth, a fix that drops in-flight attempts too, which wrongly
answers "nothing of this expiry was written" while its own commit may be what landed, would pass
every row (negation C below). It is a test of the fix's own contract, not new scope. The module-doc
bullet for (X) gained one clause (`:30-34`).

### 3. Relative `--data-dir` leg (`crates/server/tests/multipart_operator_expire.rs:968-1089`)

`the_printed_commands_end_this_upload_from_anywhere` (`:978`) is copied from abort's leg F
(`crates/server/tests/multipart_operator_abort.rs:926-1075`) and reduced to the expiry:

- It seeds one foreign `Completed@4` session X, with a `slot:` and `mpuctl` = 1.
- It runs `wyrd mpu expire --upload-id X --data-dir "it's a store"`. The data dir is **relative**,
  from the temp root, with `WYRD_METADATA_BACKEND=redb` scoped to this command only.
- It asserts, in order:
  - exit 0;
  - X authorized, so the relative path did open this store;
  - the `[store: redb at …]` label is absolute and canonicalizes to the store's `meta.redb`;
  - both printed commands carry `--metadata-backend redb --data-dir '/`.
- It then runs the printed probe and one-shot through `sh -c "exec …"`. They run from **another**
  temp directory, with `WYRD_METADATA_BACKEND=no-such-backend` and `PATH` led by the built binary.
  The loop alternates them until the probe answers X absent (exit 1), bounded by `CONVERGE_RUNS`.
  Each pass must succeed and name the same store label.
- At the end, X's records are gone and `mpuctl` is 0.

Helpers copied, not shared (the brief's rule): `backquoted_after`, `between` and `path_with_wyrd`
(`:1092-1115`), byte-identical to abort's `:1178-1201`. The module-doc bullet is at `:38-40`.
Wall-clock reads: none added. `run_bounded`'s existing annotated monotonic reads are the only ones.

## RED → GREEN

### Named test (C4-verify leg), reproduced by hand

- **RED.** I copied every modified file plus the added `expire.rs` and test file into
  `$PDCA_SCRATCH/pdca-builder-1019-iter2-redleg/` (tar plus sha256). Then I ran
  `git checkout --` on the 14 modified files, moved `expire.rs` aside and kept the added test.
  `cargo test -p wyrd-server --test multipart_operator_expire` (under `timeout`) gave
  **9 ran, 8 failed, 1 passed.**
  - D1–D3 `:528`, D4 `:618`, D5 `:752`, D6 `:804`, D7 `:819`: `wyrd: unknown mpu verb 'expire'`
    (exit 2).
  - The new relative-dir leg fails at `:1006` ("the expiry exits 0"), on the same unknown verb.
  - D8 fails at `:851` (the field-present record does not decode on base).
  - D9 fails at `:920` (the abort's stderr lacks `expire`).
  - The one pass is **D10**, the guard leg the brief says is green on base. It is bound by v1's
    negation 6.
  - Afterwards all 16 files were restored from the tar, and `sha256sum -c` gave 16/16 OK.
- **GREEN.** Same command on the patch: 9 passed.

### This iteration's negation runs

Each was a temporary edit to one production file, restored from a scratch copy and
checksum-verified (`sha256sum -c` OK after each).

| # | Negation | Red |
|---|---|---|
| A | **v1's behaviour**: the new `retain` disabled (`if false && …`) | `x_a_settled_doubt_then_a_rival_expiry_answers_already_authorized` `multipart_abort.rs:1760`: left `AuthorizedUnattributed { epoch: 2 }`, right `AlreadyAuthorized { epoch: 2 }`. This is the reproduced defect, and only this row went red |
| B | **C5's mutant** "replace `Doubt::settle` with `()`" (body short-circuited) | all three sign-off rows: `:1760` (`AuthorizedUnattributed`); `:1785` (`expected Stopped …, got Err(InDoubt(… may_still_commit: false …))`); `:1842` (left `AbsentAfterDoubt`, right `NoSuchUpload`) |
| C | Over-eager fix: drop **every** attempt, in-flight ones included (`retain(|_| false)`) | the extra row `:1864`: left `AlreadyAuthorized`, right `AuthorizedUnattributed` |
| D | **C5's mutant** `cli.rs:3699` `==` → `!=` (the redb path is no longer made absolute) | `the_printed_commands_end_this_upload_from_anywhere` `multipart_operator_expire.rs:1015`: "the store is named by its absolute path: it's a store/meta.redb". The verb still authorized X, so the red is the printed-store property, not a side effect |

v1's negation runs 1–9 (see `iteration-v1/build-notes.md`) cover code this iteration did not
touch. I did not re-run them. The full suites below are green on the same code.

## Refutation of my own test (forced)

- **(a) Genuine red?** **Yes.**
  - The named file, with every modified file reverted and `expire.rs` removed: 9 ran, 8 failed.
    The new relative-dir leg is among the 8.
  - The sign-off's three (X) rows are red under the "`settle` → `()`" mutant (B).
  - The reproduced-defect row is red under v1's exact `settle` (A).
  - The extra row is red under the over-eager fix (C).
  - The relative-dir leg is red under the `cli.rs:3699` mutant (D).
- **(b) Production path?** **Yes.**
  - The (X) rows call production `operator_expire` over a real `RedbMetadataStore` through the
    existing scripted wrapper. The rival is the real `operator_expire` (`OnCommit::RivalExpireFirst`,
    `multipart_abort.rs:608-617`). The delete is a real `require`/`delete`/`release_one` batch
    (`:593-607`).
  - The relative-dir leg runs the built `wyrd` binary, then runs the commands it **printed**
    through `sh`, against a real on-disk redb store.
  - No stand-in is involved.
- **(c) Fixture includes the fault?** **Yes.**
  - The (X) rows inject the unapplied unknown outcome, then the rival authorization, the
    transient fault, the terminal delete or the held commit into the verb's own commits.
  - The relative-dir leg passes an actually relative path whose name needs shell quoting
    (`it's a store`). It runs the printed lines from a different working directory, under a
    backend variable that would misroute any line missing its own flags.

## Gates run here

All runs were under `timeout`.

- `cargo fmt --all -- --check`: clean (`cargo fmt --all` applied first).
- `cargo clippy --workspace --exclude wyrd-dst --all-targets`: clean.
- `RUSTFLAGS="--cfg madsim" cargo clippy -p wyrd-dst --all-targets`: clean.
- `cargo test --no-fail-fast -p wyrd-core -p wyrd-custodian -p wyrd-server`: 124 test binaries,
  **1668 passed, 0 failed**.
- DST: `RUSTFLAGS="--cfg madsim" MADSIM_TEST_NUM=50 cargo test -p wyrd-dst --test custodian operator_expire`:
  3 passed. This covers `operator_expire_cut_never_strands`, `…_cut_reaches_both_sides` and
  `…_outcome_unknown_claims_no_more_than_it_saw`, all of which call the changed `Doubt`.
- `cargo xtask ci` (C4-ci), on the final tree, under `timeout 5400`: exit 0, **"xtask ci: all
  checks passed"**.
  - It ran typos, `lint_docs`, `render_site --check`, the gitlink, unsafe and blackbox guards,
    fmt, clippy, build, and `cargo test --workspace --exclude wyrd-dst`. That includes the four new
    (X) rows (log `:440-450`) and the relative-dir leg (`:2828`).
  - It also ran cargo-machete, `cargo deny` (all three invocations), the statics and deploy
    guards, the DST clippy, and `cargo test -p wyrd-dst` under `--cfg madsim` with
    `DST_SEEDS = 50`. The three expiry DST rows pass at `:4191`, `:4192` and `:4225`.
  - Log: `$PDCA_SCRATCH/pdca-builder-1019-iter2-xtask-ci.log`.

I ran tests through `cargo test` under `timeout`, not `engine/scripts/run-verify.sh`, because the
verifier creates a `../wyrd-verify` worktree outside the roots I may write. Check's C4-verify runs
it. No `NEEDS-HUMAN external dependency:`: every tool the build needed was present.

## C5 mutants this iteration does not address (by the sign-off's "change nothing else")

v1's C5 listed 6 MISSED. Two are now killed: `Doubt::settle → ()` by negation B, and `cli.rs:3699`
by negation D. The other four are left as the reviewer and sign-off assessed them. C5 is advisory.

- `multipart.rs:2422` `de_expiry_authorized → Ok(true)`. This is the belt half of a belt-and-braces
  check: `require_canonical` still refuses `false` at decode (v1 notes, negation 4b), so the
  property holds and D8 stays green.
- `expire.rs` `ExpireStop` Display → `Ok(Default)`. It changes message text only.
- Two `state_name` mutants. The server D5 leg asserts `Open@2`/`Completing@3`/`Aborting@3`, but
  cargo-mutants runs core-crate mutants only against core tests, so it never sees them.

Expect these four to still show as MISSED in C5.

## For the human: the same defect class in the sibling abort (out of scope, not edited)

`operator_abort`/`abort_session` keep their `Doubt::puts` the same way (*base*
`crates/core/src/multipart/abort.rs:622`, `:632-633`, `:662-671`). `settle` never drops a put.

- A rival abort of the same `Open@E` builds byte-identical `Aborting@E+1` bytes. So
  `[Unknown { applied: false, may_still_commit: false }, RivalFirst]` would make `operator_abort`
  answer `FencedUnattributed`, and the CLI would audit an unattributed fence, although that
  invocation wrote nothing.
- I derived this by reading the code; I did not run it. Running it means a test edit that does not
  belong in this patch.
- The brief puts the abort fence out of scope ("the abort fence and its existing DST cases (#1018)
  … edits none"), so this patch does not touch it.
- Per the rubric's out-of-scope rule, the right move is a follow-up issue against #1018's
  `abort.rs:662`, with the same per-attempt fix and the same `[UNAPPLIED_OUT_OF_FLIGHT, RivalFirst]`
  row.
- The §6.7 doc sentence "settled as the abort settles one" (`06-runtime-view.md:98`) stays true:
  both re-read to settle, and the expiry is now the more precise of the two.

## Scratch

Everything is under `$PDCA_SCRATCH` (`/var/tmp/pdca/wyrd-pdca-0b1bd2ee/issue_1019/`):

- `pdca-builder-1019-iter2-neg/`: the fixed `expire.rs`/`cli.rs` copies and checksums used to
  restore after each negation, a temporary base index, and v1 trees used for the `cmp`;
- `pdca-builder-1019-iter2-redleg/`: the RED-leg tar and checksums;
- `pdca-builder-1019-iter2-suite.log` and `pdca-builder-1019-iter2-xtask-ci.log`.

The harness owns cleanup of that root, so I removed nothing myself (no `rm`, per the filesystem
rule).

The worktree's index carries intent-to-add (`git add -N`) entries for the two new files, so that
`git diff 48057b1` includes them in `patch.diff`. Nothing is committed.
