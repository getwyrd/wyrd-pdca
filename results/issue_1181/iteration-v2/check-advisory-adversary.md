# Adversarial review: issue 1181

**Basis.** Everything below comes from reading `patch.diff` against the target source and from the frozen gate logs. I ran no test. My one attempt at a scratch clone, to apply the patch and re-run the proof, was refused by this session's permission rules, and I did not work around that. `$PDCA_TARGET` does not have the patch applied, so line numbers are the target's unless marked "post-patch".

**Result.** I could not refute the core fix. Two points need a human decision, and one document claim is wrong.

## Findings

- NEEDS-HUMAN [human] — **Criterion (d) fails while any other bytes obligation is present** (`crates/custodian/src/vacated.rs:413-421`, post-patch 445; `crates/custodian/src/gc.rs:2258-2261`). The drain now hands the damaged position to `settle_all`, which settles nothing while *any* `retire:bytes:` row exists, whatever that row names.
  - Failing case: object A is deleted with an unreadable mark at P, and its drain finishes. An unrelated `{chunks}` obligation is held for good on a bad placement (`crates/custodian/src/retirement/marks.rs:998`). The operator clears the mark at P. Every GC pass then answers `retirement-owed`, and P's fragment is never reclaimed. A steady stream of routed deletes, with an obligation present at each GC pass, does the same.
  - A's other fragments are not affected, because their marks are checked against their own obligation only (`crates/custodian/src/gc.rs:914`, `1057`). So P depends on unrelated damage, which is what the brief's invariant forbids ("one damaged record limits only what it describes").
  - The brief asked for this rule to be checked against the new use. The patch keeps it and documents it. Every case in the new test file has exactly one obligation, so no test shows the effect.
  - The rule exists for records an older custodian left. A drain's record names its own obligation, so a keyed check like the one at `gc.rs:1057` may be enough. Decide whether to accept the limit, narrow the rule here, or file an issue.

- NEEDS-HUMAN [human] — **The drain overwrites a settlement record it cannot read, which the ADR forbids as written** (`Debt::supersede`, post-patch `crates/custodian/src/vacated.rs:219-234`; `docs/design/adr/0045-metadata-validation-boundaries.md`, decision 3: maintenance loops must "never act on or rewrite a malformed record").
  - The write has no precondition on the old value, and the audit event carries only the decoder's fault, so the damaged bytes are lost. If an operator repairs the record between the step's read and its commit, that repair is silently replaced.
  - The mover's rule in the same file is the opposite: a record that states no debt is "never rewritten" (`crates/custodian/src/vacated.rs:181-183`). The patch also changes the runtime view from "is never rewritten" to "rewritten by nothing but the drain" (`docs/design/architecture/06-runtime-view.md:88`).
  - The case for it is real. Leaving the record would bring back the iteration-1 leak or the permanent wait, and a mover's pre-mark already deletes such a record unread. But iteration 1 asked for the damaged record's exact-byte precondition, and this does something else. It is an exception to an ADR rule, so a human should accept it, and the ADR may need a note.

- NEEDS-HUMAN [impl] — **The threat model claims seeded simulation coverage that does not exist** (`docs/design/architecture/14-threat-model.md:154`). The patch adds "a fragment of a removed object under such a mark keeps the same grace, counted from the drain" to a row whose evidence ends "seeded in `wyrd-dst` `custodian`". The unreadable-mark property there covers moves only (`crates/dst/tests/custodian.rs:10541` onward), and the drain race there starts from a readable mark (`crates/dst/tests/custodian.rs:8754` onward). The patch's own comment on `Walk::owe` defers this coverage to #660. The deferral is settled; the row should say the drain case is covered by the deterministic test only.

## Notes, no action required

- **The new test's header claims more than it tests** (post-patch `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs:20-22`). It says a damaged settlement record leaves the fragment "no less certain to go", for flat and segmented objects. The leg that damages the drain's own record runs only `Shape::Segmented` (line 1052). In a flat object the cursor has already passed the position (`crates/custodian/src/retirement/marks.rs:979`), so the record is not read again and the obligation finishes over two unreadable rows. If both are then cleared, nothing names the fragment. This needs two separate corruptions and is outside the brief's criterion, and the GC message now warns against clearing the record.
- **A unit-test comment is out of date** (`crates/custodian/src/vacated.rs:827-829`). It says the drain would wait for a reclaim while a record stands. After this patch it does not.
- **The red leg is one failure seen six times.** In `gate-logs/C4-verify.log` all six tests go red on the same assertion, "the drain never finishes" (post-patch test line 886). That proves (a). Legs (b), (c) and (d) were never seen red on their own. Reading them, a fix that skipped the mark without leaving a record would fail (d), so I do not think they are empty. The C5 mutation sweep, which would settle it, is still pending.

## Tried and could not refute

- **Production path.** The new test uses the production writers and `reconcile_step`. Only the damaged rows, part records and operator actions are planted.
- **Iteration-1 deadlock** (a `reclaiming` mark beside a damaged record). The step now replaces any record that is not its own and moves on. It waits for GC only when no record stands, and then GC has no record to stop it.
- **Iteration-1 leak.** Closed wherever a step reads the damaged record. What remains is the flat-object note above.
- **Grace restarting at every step.** A record carrying this obligation's event is left alone, so its first stamp holds.
- **Step limits and progress.** The extra read comes out of the 233 position reads, and a step that runs out resumes at the same position with a full budget. The record's write fits inside the space already reserved.
- **Records under a kept `part:` record.** Both hold arms are checked before the new one, so those holds are unchanged, as the brief requires.
- **Races with GC and the operator.** I traced the mark being cleared, replaced with an old one or made `reclaiming` between the drain's read and its commit. I found no order that deletes the fragment early once the drain's record has landed.
- **The rollback sentence** in `crates/custodian/src/orphan_identity.rs`. It points at the existing rule and adds none.

<!-- pdca:leaf-complete -->
