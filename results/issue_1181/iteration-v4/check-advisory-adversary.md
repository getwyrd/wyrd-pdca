# Adversarial review: issue 1181 (advisory)

**Result:** I could not refute the red→green proof or the drain fix itself. I did break criterion (d) when
another obligation is in the ledger: there the patch is worse than the base. That finding and the T4 row
both need a human decision. Neither calls for a rebuild before that decision.

Line numbers marked *(patched)* are in the tree with `patch.diff` applied. The others are in `$PDCA_TARGET`,
which does not contain the patch.

## For the human

- NEEDS-HUMAN [human] — **After the operator repairs the mark, the fragment still waits for every other
  obligation in the store. On the base it did not.** `crates/custodian/src/vacated.rs:413` settles no record
  while any `retire:bytes:` row exists (`crates/custodian/src/gc.rs:2258`). The base drain marked the
  position itself once the mark was cleared, so it never depended on that rule. Now it does. I ran two
  probes in the new test's own rig: a flat object is deleted, its mark is damaged, and the operator clears
  the mark.
  - *One unrelated obligation that nobody can decode is in the ledger.* Base: the fragment is reclaimed.
    Patch: it is still there more than 1,000 graces later, and GC reports `skip-vacated-mark` /
    `retirement-owed`.
  - *Only healthy traffic: one small object's obligation is installed before each GC pass, and each one
    drains normally.* Base: reclaimed. Patch: still there about 44 graces after the repair, with no
    obligation left at the end. `reconcile_step` runs GC before the drain, so steady large deletes can
    cause this in production.

  This misses criterion (d) and the invariant that a damaged record "limits only what it describes". The
  brief asked Do to check this exact rule against this use. The new test never has a second obligation, so
  it cannot see the problem. `06-runtime-view.md` *(patched)* does state the wait, so it looks deliberate,
  but it does not say this is a regression. `crates/custodian/src/retirement.rs:164-167` *(patched)* says
  only that the fragment "waits for an operator".
  **Decision:** accept the wait, or narrow #1311's rule for records a drain wrote. A narrow version looks
  feasible: such a record names its obligation, so GC can check that one key instead of the whole ledger.
  In a scratch prototype both probes were reclaimed and the shipped custodian tests passed. I did not run
  the DST suite on it, and I did not prove it safe.

- NEEDS-HUMAN [human] — **The T4 blocking finding is correct as a rule conflict, but I found no data loss
  behind it.** `Debt::supersede` (`crates/custodian/src/vacated.rs:233-235` *(patched)*) overwrites a
  settlement record that does not decode. ADR-0045 decision 3 says maintenance loops MUST "never act on or
  rewrite a malformed record" (`docs/design/adr/0045-metadata-validation-boundaries.md:55-58`). I looked for
  a case where the lost record said more than its replacement and found none: the obligation still names the
  position, and the new record grants a whole grace. There is a precedent, since a mover's pre-mark already
  deletes such a record unread (`crates/custodian/src/premark.rs:572`). Another build round will not settle
  this: round 1 rejected both holding the obligation on the damaged record and finishing past it.
  **Decision:** accept the exception and record it in ADR-0045, which the patch leaves unchanged, or refuse
  it and choose which of those two costs to take.

## Minor, not worth a rebuild alone

- **A replaced damaged record can go unreported by the drain.** `emit_owed` runs only when the commit answers
  `Committed` (`crates/custodian/src/retirement.rs:1058` *(patched)*). When the commit landed but its answer
  was lost, the next step found its own record and named neither the damaged record nor the mark (probe: 0
  events, against 1 of each normally). The comment at line 1416 says such damage is "never passed over in
  silence". The impact is small: GC names both on every pass while they stand, so only a record damaged and
  replaced between two GC passes is missed.
- **One stated rule has no test.** `marks.rs:96` *(patched)* says no batch both answers for a position and
  deletes the record naming it. I removed `run.evidenced = false` for settlement records (line 564
  *(patched)*), and the four relevant test files still passed (186 tests). I found no harm from the mutant,
  because both writes are in one atomic commit.

## Attempted and not refuted

- **Red→green evidence.** Reproduced with separate build caches: 7 of 7 fail without the production change,
  each at "the drain never finishes", and 7 of 7 pass with it. The test drives the production writers and
  `reconcile_step`, not a copy of the logic.
- **Step bounds.** The extra read, operation and bytes per position stay within what the step reserves before
  it reads the mark. A step that runs out of reads there resumes at the same position.
- **Blind write of the record.** By reading, not by a race test: no ordering against a GC pass or an
  operator's repair, once the drain has met the mark, loses the fragment's protection. Seeded simulation of
  this race is deferred to #660, which is settled.
- **Damaged record beside a repaired mark.** This does need a second operator action, but only for its own
  fragment, and the test header, the module doc and `06-runtime-view.md` now all say so.

## Limits

- `C5-mutants` is still pending in `check-gates.json`, so mutation coverage of this diff is unsettled.
- The patch is stacked on #1180, which `$PDCA_TARGET` lacks. Its code applies there; the hunks for
  `05-building-block-view.md` and `06-runtime-view.md` do not. My runs used the target plus the code hunks,
  and I read those two documents from the patch.

<!-- pdca:leaf-complete -->
