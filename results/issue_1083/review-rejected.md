# Recorded rejections for #1083: two decisions the brief makes, each with an in-code marker.
#
# Decision 1: "no seeded Tier-0 DST scenario lands with this change".
# Source: brief.md, Scope, out-of-scope list ("seeded DST (#660)"), and Verification posture
# ("Seeded DST stays declined with #660"). Every batch review since iteration 1 has raised it as
# TEST-GAP: the cleanup's drop and certification races have deterministic Tokio/redb coverage and no
# seeded Tier-0 DST, and the DST fixtures seed a marker instead of running the cleanup. The in-code
# `deferred: #660` markers are at the dispatch (reconciliation.rs:211), in the module doc
# (orphan_identity.rs:98) and in the test file's module doc (orphan_identity_cleanup.rs:50).
#
# Decision 2: "the expired-lease arm is not changed here".
# Source: brief.md, Scope, out-of-scope list ("the expired-lease arm ... declined here, with a
# reference to #1085"), Design "Expired leases", and Verification posture ("A batch-review finding
# about the expired-lease arm (a drop leaving a fragment the lease arm can reach) is
# recorded-rejected ... citing this brief's Scope and #1085"). The in-code `deferred: #1085` markers
# are at the drop (orphan_identity.rs:1746), in the module doc (orphan_identity.rs:93) and on the
# arm itself (gc.rs:774). The lines are recorded ahead of the review because the brief asks for
# the decision to be recorded. They are anchored at the drop only, in orphan_identity.rs: a BUG
# finding in gc.rs, where this change's gate sits beside the arm, is cleared by none of them.
#
# Every other BUG finding of every round is fixed in the patch, not recorded here.
#
# Why one line per site: the gate binds each line to the ONE finding nearest its recorded line, and
# review passes anchor the same finding at different lines (the dispatch, the drop, the
# certification, the persist, the race tests, the DST fixture). Each line clears only a finding of
# its class whose text holds its phrase, in its file: class TEST-GAP with "DST" for decision 1,
# class BUG with a name of the expired-lease arm for decision 2. A finding of another class, or
# without the phrase, is not cleared by any of them.
#
# Line numbers are on iteration 8's patched tree.
crates/custodian/src/reconciliation.rs:211 | TEST-GAP | DST | Out of scope by the brief (Scope, out-of-scope list: "seeded DST (#660)"). Declined with issue reference #660; the in-code `// deferred: #660` marker at reconciliation.rs:211, on the cleanup's dispatch, states it. Deterministic coverage ships instead: crates/custodian/tests/orphan_identity_cleanup.rs runs the real racing writer inside the cleanup's pass at the exact read or commit boundary through the store wrapper (R1-R3: an unlink, overwrite and Complete racing a drop, a namer moving before the drop's commit, a segment record rewritten before the drop's commit; R2: a reference moving during a pass; T2: a restore, a second restore of the same backup, and a lap begun again after it at the same clock reading, between the certification's reads and its commit; D3: a fault in the cleanup's own read), and src/orphan_identity/tests.rs (K2: a second pass moving or beginning the lap under a pass; T2: a second restore of the same image, alone and followed by a second lap's begin, under a lap's position and marker commits; a guard record rewritten between a pass's reading and its drop batch).
crates/custodian/src/orphan_identity.rs:98 | TEST-GAP | DST | Same decision as reconciliation.rs:211, at the module doc's `deferred: #660` marker: out of scope by the brief, declined with issue reference #660.
crates/custodian/src/orphan_identity.rs:394 | TEST-GAP | DST | Same decision as reconciliation.rs:211 (the lap incarnation's draw): out of scope by the brief, declined with issue reference #660; deterministic coverage: laps_begun_at_one_instant_under_one_generation_write_different_records, t2_a_lap_begun_again_at_the_same_instant_takes_nothing_from_a_pass_in_flight. Under madsim the draw replays with the seed, as the pre-mark nonce of the same source does (crates/dst/tests/custodian.rs, property 21).
crates/custodian/src/orphan_identity.rs:575 | TEST-GAP | DST | Same decision as reconciliation.rs:211 (the pass that begins a lap, drops, persists or certifies): out of scope by the brief, declined with issue reference #660.
crates/custodian/src/orphan_identity.rs:636 | TEST-GAP | DST | Same decision as reconciliation.rs:211 (the lap's begin commit): out of scope by the brief, declined with issue reference #660; deterministic coverage: k2_an_interrupted_pass_and_one_whose_lap_moved_write_nothing, t2_a_lap_begun_again_at_the_same_instant_takes_no_marker_in_flight.
crates/custodian/src/orphan_identity.rs:704 | TEST-GAP | DST | Same decision as reconciliation.rs:211 (the certification's commit): out of scope by the brief, declined with issue reference #660; deterministic coverage: t2_a_restore_before_the_marker_commit_wins, t2_restoring_the_same_backup_twice_lands_no_marker_in_flight, t2_a_lap_begun_again_at_the_same_instant_takes_no_marker_in_flight.
crates/custodian/src/orphan_identity.rs:729 | TEST-GAP | DST | Same decision as reconciliation.rs:211 (the lap's persist): out of scope by the brief, declined with issue reference #660; deterministic coverage: k2_an_interrupted_pass_and_one_whose_lap_moved_write_nothing, t2_a_second_restore_of_the_same_image_lands_no_lap_position_in_flight, t2_a_lap_begun_again_at_the_same_instant_takes_nothing_from_a_pass_in_flight.
crates/custodian/src/orphan_identity.rs:1736 | TEST-GAP | DST | Same decision as reconciliation.rs:211 (the drop batch and its guard records): out of scope by the brief, declined with issue reference #660.
crates/custodian/src/orphan_identity.rs:1758 | TEST-GAP | DST | Same decision as reconciliation.rs:211 (the drops' commits and their settlement): out of scope by the brief, declined with issue reference #660; deterministic coverage: a_batch_that_loses_a_precondition_is_retried_drop_by_drop.
crates/custodian/src/orphan_identity/tests.rs:1329 | TEST-GAP | DST | Same decision as reconciliation.rs:211, on the unit tests of the lap's races (K2, T2): Tokio tests over real redb driving the production pass function. No DST scenario lands with #1083, declined with issue reference #660.
crates/custodian/src/orphan_identity/tests.rs:3031 | TEST-GAP | DST | Same decision as reconciliation.rs:211, on the unit test of a drop batch losing a precondition (a guard record rewritten between the reading and the commit): a Tokio test over real redb driving the production pass function. Out of scope by the brief, declined with issue reference #660.
crates/custodian/tests/orphan_identity_cleanup.rs:50 | TEST-GAP | DST | Same decision as reconciliation.rs:211, on the new test file: a Tokio file over real redb driving every pass through reconcile_step, as the brief's Success criterion asks; its module doc carries the `deferred: #660` marker. No DST scenario lands with #1083, declined with issue reference #660.
crates/custodian/tests/orphan_identity_cleanup.rs:2708 | TEST-GAP | DST | Same decision as orphan_identity_cleanup.rs:50 (R1, an unlink racing a drop): out of scope by the brief, declined with issue reference #660.
crates/custodian/tests/orphan_identity_cleanup.rs:2778 | TEST-GAP | DST | Same decision as orphan_identity_cleanup.rs:50 (R1, a Complete racing a drop): out of scope by the brief, declined with issue reference #660.
crates/custodian/tests/orphan_identity_cleanup.rs:2906 | TEST-GAP | DST | Same decision as orphan_identity_cleanup.rs:50 (R3, a committed segment record rewritten before the drop commits): out of scope by the brief, declined with issue reference #660.
crates/custodian/tests/orphan_identity_cleanup.rs:2912 | TEST-GAP | DST | Same decision as orphan_identity_cleanup.rs:50 (R3, an obligation's segment record rewritten before the drop commits): out of scope by the brief, declined with issue reference #660.
crates/custodian/tests/orphan_identity_cleanup.rs:3011 | TEST-GAP | DST | Same decision as orphan_identity_cleanup.rs:50 (R2, a reference moving during a pass): out of scope by the brief, declined with issue reference #660.
crates/custodian/tests/orphan_identity_cleanup.rs:3133 | TEST-GAP | DST | Same decision as orphan_identity_cleanup.rs:50 (R2, a supersede landing during a pass's reading): out of scope by the brief, declined with issue reference #660.
crates/custodian/tests/orphan_identity_cleanup.rs:3302 | TEST-GAP | DST | Same decision as orphan_identity_cleanup.rs:50 (R2, a part commit landing during a pass's reading of the staged class): out of scope by the brief, declined with issue reference #660.
crates/custodian/tests/orphan_identity_cleanup.rs:4016 | TEST-GAP | DST | Same decision as orphan_identity_cleanup.rs:50 (T2, a restore between the reads and the certification): out of scope by the brief, declined with issue reference #660.
crates/custodian/tests/orphan_identity_cleanup.rs:4077 | TEST-GAP | DST | Same decision as orphan_identity_cleanup.rs:50 (T2, a second restore of the same backup before the certification): out of scope by the brief, declined with issue reference #660.
crates/custodian/tests/orphan_identity_cleanup.rs:4182 | TEST-GAP | DST | Same decision as orphan_identity_cleanup.rs:50 (T2, a lap begun again at the same clock reading after the second restore): out of scope by the brief, declined with issue reference #660.
crates/dst/tests/custodian.rs:163 | TEST-GAP | DST | Same decision as reconciliation.rs:211, on the DST fixtures: the existing custodian DST scenarios seed a valid marker (`open_the_gate`, crates/dst/tests/custodian.rs:163) so they keep exercising what they exercised on the base (GC's keyed judgement) rather than the cleanup; a seeded scenario of the cleanup's own races is #660's, out of scope by the brief, declined with issue reference #660.
crates/dst/tests/custodian.rs:996 | TEST-GAP | DST | Same decision as crates/dst/tests/custodian.rs:163 (a marker-seeded store): out of scope by the brief, declined with issue reference #660.
crates/custodian/src/orphan_identity.rs:1746 | BUG | expired-lease | Out of scope by the brief (Scope, out-of-scope list: "the expired-lease arm ... declined here, with a reference to #1085"; Design, "Expired leases"). A dropped mark leaves its fragment unmarked until the drain marks it, where its unmarked siblings of the same superseded generation already are on the base; the arm is opt-in (`--gc-expired-pending`, deployed default `Defer`). Declined with issue reference #1085, whose rule closes it; the in-code `// deferred: #1085` marker at the drop states it.
crates/custodian/src/orphan_identity.rs:1746 | BUG | expired lease | Same decision as the line above, for a finding that spells the arm without the hyphen: out of scope by the brief, declined with issue reference #1085.
crates/custodian/src/orphan_identity.rs:1746 | BUG | gc-expired-pending | Same decision as the first expired-lease line, for a finding that names the arm by its flag: out of scope by the brief, declined with issue reference #1085.
crates/custodian/src/orphan_identity.rs:1746 | BUG | ExpiredPendingPolicy | Same decision as the first expired-lease line, for a finding that names the arm by its policy type: out of scope by the brief, declined with issue reference #1085.
