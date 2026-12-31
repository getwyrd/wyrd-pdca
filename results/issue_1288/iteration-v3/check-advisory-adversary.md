# Adversary: issue 1288

I could not refute the fix. The red→green proof holds, and it covers each changed call site separately. One comment became false because of this patch, and one limit of the fix needs a human decision.

## Findings

- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:1080`: the patch makes an existing comment in the same file false. The doc of `sweep_expired_leases` says it reports skipped rows "through the one channel this module has, its result (it has no `tracing` seam)". That was true on the base, where `write.rs` had no `tracing` call. The patch adds `tracing::warn!` at `crates/core/src/write.rs:489`, so the module now logs. A reader would take the comment as the reason this sweep stays silent, and that reason no longer holds. Reword it to speak of the sweep only, for example "through its result; this sweep logs nothing".

- NEEDS-HUMAN [human] — `crates/core/src/write.rs:487`: a removal that never answers still keeps a published write from answering success. The success criterion says the write answers success "whatever happens to the removal", but the tests only cover removals that answer.
  - **Failing case, run in a scratch copy:** I made the test's store never answer the removal. A buffered PUT, a streaming PUT, a CopyObject and `write_new_object` were each published, and none answered before the test's deadline, which I had cut to 5 s.
  - **In production** the store's own deadline bounds the wait: 50 s by default on TiKV (`crates/metadata-tikv/src/lib.rs:181`) and 10 s on FoundationDB (`crates/metadata-fdb/src/lib.rs:397`). A client or proxy with a 30 s read timeout gives up first on TiKV and may resend the PUT over a later write, which is the symptom of #1288.
  - The patch states this wait openly (`crates/core/src/write.rs:456`, `docs/design/architecture/06-runtime-view.md:38`), so it is not hidden, and the base waited the same way. **To decide:** accept the store's deadline as the bound, or ask for a shorter bound or a removal that does not hold up the answer. If this is already one of the findings held for handover, count it once.

## Attempted and not refuted

- **The evidence.** The new test passes 7 of 7 in a scratch build, and 50 repeat runs (10 of them on one test thread) gave no failure. The frozen red run (`gate-logs/C4-verify.log`) stops at the first failure in each test, so it does not show `write_new_object_placed` red. I reverted each site alone, and the test went red for each: `crates/core/src/write.rs:698`, `crates/core/src/write.rs:771` and `crates/server/src/lib.rs:483`.
- **Weak assertions.** `C5-mutants` has not run yet, so I made six more changes by hand, and the test caught all six: no guard for an empty object, a wrong entry count, "were left behind" in place of "may have been", no warning, no removal at all, and a removal after a lost commit.
- **A silent `Conflict`.** `write::release` drops the outcome of the removal commit, so a `Conflict` would leave entries with no warning. The store contract rules this out: a batch with no preconditions never answers `Conflict` (`crates/traits/src/lib.rs`, `CommitOutcome`, clause 3), and the TiKV adapter follows it.
- **A lost warning.** `wyrd put` used to print the error, so I checked that the warning is still seen. `run` installs the log sink before any command, at level `info`, on stderr.
- **Other steps after the commit.** The buffered PUT, the streaming PUT, the CopyObject handler and both `wyrd put` paths have no further step that can fail once the publishing commit has answered.
- **What the text says about leftover entries.** The statements in `crates/core/src/write.rs:467-481` match `crates/custodian/src/gc.rs` and `crates/custodian/src/restore.rs`. I checked this by reading, not by running GC. The brief is the one that overstates: it says a leftover "costs no bytes", while #1314, already tracked at `crates/custodian/src/gc.rs:990`, can delete a named fragment when `--gc-expired-pending` is on. The patch says so correctly.

<!-- pdca:leaf-complete -->
