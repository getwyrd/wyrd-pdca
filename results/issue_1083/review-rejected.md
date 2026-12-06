# Recorded rejections for #1083: one decision, "no seeded Tier-0 DST scenario lands with this change".
#
# Source of the decision: brief.md, Scope, out-of-scope list (brief.md:253, "seeded DST (#660)").
# Iteration 1's batch review raised it three times as TEST-GAP (orphan_identity_cleanup.rs:1998
# twice, orphan_identity.rs:1540 once in v1's lines): the cleanup's drop and certification races
# have Tokio/redb coverage and no seeded Tier-0 DST, and the DST fixtures seed a marker instead of
# running the cleanup. Every iteration-1 BUG finding is fixed in this iteration, not recorded here.
#
# Why one line per site: the gate binds each line to the ONE finding nearest its recorded line,
# and review passes anchor the same finding at different lines (the drop, the certification, the
# persist, the race tests, the DST fixture). Class TEST-GAP and the phrase "DST" only, in these
# files only: a finding of another class, or without that word, is not cleared by any of them.
crates/custodian/src/orphan_identity.rs:1672 | TEST-GAP | DST | Out of scope by the brief (brief.md:253, out-of-scope list: "seeded DST (#660)"). Declined with issue reference #660; the in-code `// deferred: #660` marker at orphan_identity.rs:1670 states that the drop's and the certification's seeded Tier-0 coverage is deferred there. Deterministic coverage ships instead in crates/custodian/tests/orphan_identity_cleanup.rs: the real racing writer runs inside the cleanup's pass at the exact read/commit points through the store wrapper (R: an unlink, overwrite and Complete racing a drop, and a namer moving before the drop's re-read; R2: a reference moving during a pass and between passes; T: a restore landing between the certification's reads and its commit; K2: another full pass moving the lap before a persist).
crates/custodian/src/orphan_identity.rs:1626 | TEST-GAP | DST | Same decision as orphan_identity.rs:1672 (the per-mark judgment that leads to a drop): out of scope by the brief, declined with issue reference #660.
crates/custodian/src/orphan_identity.rs:1702 | TEST-GAP | DST | Same decision as orphan_identity.rs:1672 (the drop's pinned namer reads): out of scope by the brief, declined with issue reference #660.
crates/custodian/src/orphan_identity.rs:1789 | TEST-GAP | DST | Same decision as orphan_identity.rs:1672 (the certification's commit): out of scope by the brief, declined with issue reference #660; deterministic coverage: t_a_restore_between_the_reads_and_the_certification_leaves_no_marker.
crates/custodian/src/orphan_identity.rs:1813 | TEST-GAP | DST | Same decision as orphan_identity.rs:1672 (the lap's persist): out of scope by the brief, declined with issue reference #660; deterministic coverage: k2_a_pass_whose_lap_moved_under_it_writes_nothing.
crates/custodian/src/orphan_identity.rs:957 | TEST-GAP | DST | Same decision as orphan_identity.rs:1672 (the pass that certifies or persists): out of scope by the brief, declined with issue reference #660.
crates/custodian/tests/orphan_identity_cleanup.rs:49 | TEST-GAP | DST | Same decision as orphan_identity.rs:1672, on the new test file: a Tokio file over real redb driving every pass through reconcile_step, as the brief's Success criterion asks; the module doc states the deferral ("deferred: #660"). No DST scenario lands with #1083, declined with issue reference #660.
crates/custodian/tests/orphan_identity_cleanup.rs:1998 | TEST-GAP | DST | Same decision as orphan_identity_cleanup.rs:49 (iteration 1's anchor of this finding): out of scope by the brief, declined with issue reference #660.
crates/custodian/tests/orphan_identity_cleanup.rs:2268 | TEST-GAP | DST | Same decision as orphan_identity_cleanup.rs:49 (R, a drop racing an unreference): out of scope by the brief, declined with issue reference #660.
crates/custodian/tests/orphan_identity_cleanup.rs:2342 | TEST-GAP | DST | Same decision as orphan_identity_cleanup.rs:49 (R, the namer moving before the drop's re-read): out of scope by the brief, declined with issue reference #660.
crates/custodian/tests/orphan_identity_cleanup.rs:2448 | TEST-GAP | DST | Same decision as orphan_identity_cleanup.rs:49 (R2, a reference moving during a pass): out of scope by the brief, declined with issue reference #660.
crates/custodian/tests/orphan_identity_cleanup.rs:2565 | TEST-GAP | DST | Same decision as orphan_identity_cleanup.rs:49 (R2, between passes): out of scope by the brief, declined with issue reference #660.
crates/custodian/tests/orphan_identity_cleanup.rs:2940 | TEST-GAP | DST | Same decision as orphan_identity_cleanup.rs:49 (K2, a pass whose lap moved under it): out of scope by the brief, declined with issue reference #660.
crates/custodian/tests/orphan_identity_cleanup.rs:3366 | TEST-GAP | DST | Same decision as orphan_identity_cleanup.rs:49 (T, a restore between the reads and the certification): out of scope by the brief, declined with issue reference #660.
crates/dst/tests/custodian.rs:112 | TEST-GAP | DST | Same decision as orphan_identity.rs:1672, on the DST fixtures: the existing custodian DST scenarios seed a valid marker (`certified`) so they keep exercising what they exercised on the base (GC's keyed judgement) rather than the cleanup; a seeded scenario of the cleanup's own races is #660's, out of scope by the brief (brief.md:253), declined with issue reference #660.
crates/dst/tests/custodian.rs:125 | TEST-GAP | DST | Same decision as crates/dst/tests/custodian.rs:112 (the second marker-seeded store): out of scope by the brief, declined with issue reference #660.
