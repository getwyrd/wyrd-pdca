# Adversarial review: issue 557, gc-expired-lease-reclaim-races-publish

**Result:** I could not refute the fix. The gating C4-ci red is caused by this patch, but it is not a
bug in the patch. An existing test requires the defect to be reachable, and the brief forbids editing
that test. More rebuilds cannot clear it.

## Findings

- NEEDS-HUMAN [human] — **The brief's criteria contradict each other, so C4-ci stays red for any
  correct fix.** `crates/dst/tests/network.rs:2122-2125` (`the_brink_leg_reaches_every_outcome_of_the_race`)
  asserts `reclaimed_first >= 1`: in some seed, GC must have deleted a fragment of the object *before*
  a late renewal of its leases commits. That is the #557 defect.
  - *Why no fix can satisfy it:* `InFlightLeases` renews every lease it holds in one batch
    (`crates/core/src/write.rs:726-728`). The brief's invariant says no batch pinning a chunk's lease
    can commit once GC may delete any byte of that chunk.
  - *Reproduced:* the test passes on the pre-fix source and fails on the patched source, with the same
    panic as both attempts in `gate-logs/C4-ci.log` (lines 6076 and 11156). It is not flaky and not an
    environment fault.
  - *The conflict:* the brief requires `cargo xtask ci` green, but also says "no existing test may be
    edited to pass", and calls any test that seems to need it a NEEDS-HUMAN item. This is that item.
    Iterations 1-3 list the same failing gate and were routed back to Do as implementation work.
  - *Decision needed:* allow this one assertion to change. In a scratch copy I changed it to
    `reclaimed_first == 0`; all 12 tests in `network.rs` then passed at `MADSIM_TEST_NUM=50`. That
    form also turns the leg into a regression guard for #557. The comments describing the old order
    should change with it (`network.rs:1513-1514`, `:1695-1696`, `:2084-2086`, `:2097-2098`).

- **C4-ci's red also hid three DST binaries (no action beyond a green rerun).** `cargo test` stops at
  the first failing binary, so `no_fdb_linkage`, `segmented_publication` and
  `tikv_await_commit_interleaving` never ran in the `wyrd-dst` leg. I ran the whole crate with
  `--no-fail-fast` at the default seed count: those three pass, and the brink assertion is the only
  failure. The C4-diff-cov row says "the shipped test did not pass", which is misleading: its log
  shows the same `network.rs:2122` panic, not a failure in the patch's own tests.

- **Two comments are now out of date (minor, not worth a rebuild alone).**
  `crates/server/src/custodian.rs:648-649` and `crates/server/src/cli/custodian_role.rs:177-179` still
  say an armed reclaim lets the writer commit over missing bytes. After this patch the writer is
  refused. The patch corrected the same claim at `crates/custodian/src/gc.rs:441-448`; the brief's
  scope list does not name these two copies. The operator warning itself still holds, because a healthy
  write is still lost.

## Refutation attempts that failed

- **Is the red-to-green proof real?** Yes. `C4-verify.log` shows legs (a)-(e) failing pre-fix with the
  writer answered `Committed` and 0 of 3 fragments left. They drive the production `reconcile_step`
  and `metadata::*_leased`, not a copy. The row's "13 test(s) ran red" is loose: 10 failed and 3
  passed, the 3 being guards (f)-(h), which the brief expects to be green before and after.
- **Does the DST property detect the defect?** Yes. Against pre-fix production code the coverage leg
  fails, and the campaign leg fails at 50 seeds (it passed on one single-seed run). Both pass with the
  fix at 2,000 seeds.
- **Do the tests pin the fix?** I hand-mutated `crates/custodian/src/gc.rs`. These were all caught by
  failing tests: revoking after the reference-set read (`:542` moved below `:569`),
  `REVOKED_EXPIRY_MILLIS = 1` (`:402`, the iteration-3 finding), an unconditional revoke (`:2052`), no
  per-lease retry after a conflict, one unbounded batch, `<` for `<=` at the expiry, not re-admitting
  an already revoked entry, a lost lease not answering `Partial`, and dropping the key-spelling
  filter. One survived: revoking after the staged read but before the reference-set read. I do not
  count it as a gap, because ordinary `pending:` leases and staged `sidx:`/`part:` records are separate
  classes and no batch that pins the former writes the latter.
- **Can a writer slip past on a real backend?** Not by reading the TiKV adapter: preconditions use the
  locking `get_for_update` (`crates/metadata-tikv/src/lib.rs:1391`), so a commit that only reads the
  lease still conflicts with the revocation. I did not run this against a live TiKV or FoundationDB.
- **Does another reader of `pending:` mishandle expiry 0?** No. The restore pass holds a chunk whatever
  its expiry (`crates/custodian/src/restore.rs:1551-1561`). `write::sweep_expired_leases` would drop a
  revoked entry at any clock, but I found no production caller.
- **Is evidence lost, or a delete licensed, by a fault or an unknown commit result?** No. A commit
  error propagates before any delete, and the revoked entry stays until the chunk's last fragment is
  gone.

<!-- pdca:leaf-complete -->
