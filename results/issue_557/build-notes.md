# Build notes: issue 557, GC's expired-lease reclaim races a pinned batch

Base: `origin/main` at `3e2b556` (the worktree's HEAD), which contains the brief's `00f4f49`.
"Base" line numbers are on `3e2b556`; "new" ones are after the patch.

## Result

**The success criterion is met.** `cargo xtask ci` exits 0, "all checks passed". The one test that
blocked every earlier round, `the_brink_leg_reaches_every_outcome_of_the_race`, passes.

## What this round changed

Only `crates/dst/tests/network.rs`, under the exception the human authorized in the Iteration 6
carry-forward. The edit is the one from the appendix of `iteration-v6/build-notes.md`, unaltered. I
compared the diffs section by section: every other file is identical to round 6, including production.

| `network.rs` | Change |
|---|---|
| base `:1854-1857`, new `:1866` | Asserts at every seed that no renewal lands once GC has deleted a fragment of the object |
| base `:2113-2115`, `:2122-2125`; new `:2124`, `:2133` | Replaces the `reclaimed_first >= 1` reach check: some seed's renewal must be refused because GC revoked a lease first |
| new `:1380-1382`, `:1430-1432`, `:1669-1670` | Counts refused renewals, for that check |
| base `:1666-1667`, `:1991` | Drops a result field nothing reads any more |
| base `:1695-1696`, `:2097-2098` | Corrects the comments that described the old order |

The `committed` and `late_refused` reach checks and the publication safety assertions are unchanged.

## What was wrong

A pass read the reference set (base `gc.rs:527`), then the expired leases (base `:553-556`), deleted
the bytes (base `:883`), and touched the `pending:` entry only at the end (base `:613-617`). Writers
pin the entry's exact bytes (base `pending.rs:264-285`, `:221-248`), so nothing GC did before that
last step could refuse them.

## The fix: revoke, then judge, then delete

Under `Reclaim`, a pass now:

1. scans `pending:` and moves each expired entry, by compare-and-swap from the exact bytes read, to
   `lease_expiry_millis = 0` (new `gc.rs:543`, `revoke_expired_leases` `:2094`, constant `:402`);
2. only then reads the staged class, the reference set, `retire:bytes:` and the window (new `:554`,
   `:569`, `:600`, `:605`);
3. deletes a chunk's bytes only if its revocation committed, and the entry after the last fragment,
   as before.

So a pinned batch either landed before the revocation, and the reference set shows its object (or the
swap lost to its renewal), or it is refused.

- **Why zero:** the CLI's clock is fixed at 0 (`crates/server/src/cli.rs:109`), so any other expiry
  would read as live to it. The test file runs every race with a writer clock at 0 as well as at
  1 ms before the expiry.
- **No wire change.** To every other reader an entry at 0 is an ordinary expired lease.
- **Bounded, and one loser costs only itself.** At most `CONDITIONAL_BATCH` leases per commit (new
  `:2117`). On `Conflict` each lease is retried alone, as in `record_intents`/`destroy` (base
  `:931-983`).
- **Unknown commit result:** the error ends the pass before any delete.
- **A lost lease** is skipped as `lease-changed` (new `:929`), and a pass that did nothing else answers
  `Partial`, not `Satisfied` (new `:669`), as a lost mark already does.
- **A key no writer spells** (`pending:07` parses to chunk 7) is named to an operator and skipped.
  Revoking it would not stop a writer that pins `pending:7`.

Comments and docs the change made false: `gc.rs` module doc (base `:43-44`), the arm's comment (base
`:874-877`) and `ExpiredPendingPolicy` (base `:418-420`); `write.rs:668-670`; `pending.rs:45` and
`:260-263`; `06-runtime-view.md:22` and `:86`. The streaming PUT's "yet" wording (#1276) is unchanged.

## The read that moved

Only the `pending:` read moved: from after the reference set to before the staged read. Staged,
referenced, `retire:bytes:`, window stay in that order.

- **Staged before referenced:** untouched, so a publication still cannot slip between them.
- **`pending:` before referenced:** a create that landed earlier is in the later read. The old order
  protected a chunk whose lease was *released* between the two reads. Release follows the commit, so
  the reference set now shows that object too.
- **Object unlinked during the pass:** its lease may still be there and be revoked. The unlink leaves
  an `orphan:` mark or a `retire:bytes:` record, both read after the reference set, so the grace
  window and the owed-retirement hold apply as before.
- **`retire:bytes:`:** still skipped when no lease is reclaimable (new `:600`).

## Behaviour to know at sign-off

- **A lease is revoked even if its chunk is not reclaimed in that pass.** A slow writer is then refused
  where it might have been lucky. The invariant needs the revocation before the reads that decide.
- **`write::sweep_expired_leases` would delete a revoked entry on any clock**, which could strand the
  fragments of a half-reclaimed chunk. The brief leaves that function alone.
- `Defer`, the deployed default, reads and writes nothing here, as before.
- I ran no networked backend. That TiKV refuses the same batches is a code read
  (`crates/metadata-tikv/src/lib.rs:1391`, a locking read of each precondition).

Settled by the human in the carry-forward, so left alone: the possible false error on TiKV when a
lease release meets the revocation, and the outdated comments in `crates/server`. Both are follow-ups.

## Alternatives ruled out

- **Delete the entry first.** The brief measured it: it fails (a) and (b) in the old read order, and
  in the new one breaks at least 9 existing tests, because the evidence goes before the bytes.
- **Judge, revoke, then read everything again.** Correct, but every pass would read `mpu:`, `sidx:`,
  `part:`, `inode:`, `retire:` and the window twice. It buys only not revoking leases whose chunk is
  kept.
- **A `revoked` field on `PendingEntry`.** A wire change plus its round-trip test, and it still needs
  the zero expiry, because older writers would ignore the field.
- **Reuse `orphan:` reclaiming marks.** Writers do not pin marks, so a mark refuses no commit.

## Refuting my own tests

- **(a) Genuine red? Yes**, each re-run this round with production reverted:
  - `gc_expired_lease_race.rs`: 14 of 14 pass with the fix, 10 fail without it, including all of
    (a)-(e). The 4 that still pass are the guards that must hold either way: (f), (g), (h) and
    `a_pass_that_finishes_a_chunk_only_deletes_its_entry`.
  - The DST property and its reach check both fail on the rule itself (new `custodian.rs:8701`).
  - The `network.rs` edit fails 2 tests: "a renewal landed after GC had deleted a fragment of the
    object: Some((11127, 11036))".
- **(b) Production path? Yes.** The legs drive the real `reconcile_step`, `create_leased`, both leased
  overwrites and `renew_pending`. Only the stores are in-memory, as in the crate's other tests. The
  `network.rs` legs run the real PUT and GC over simulated gRPC D servers.
- **(c) Fixture includes the fault? Yes.** The writer really commits inside the pass, at the scan or
  the delete. Every racing leg also has an expired chunk nobody claims, which must be reclaimed, so a
  GC that deletes nothing fails.

One limit: I did not measure whether the new `network.rs` reach check would fail alone on the base. The
per-seed assertion fails there first, and that is what catches the bug.

## Checks run this round

| Check | Result |
|---|---|
| `engine/xtask.sh ci`, this patch in the worktree | **exit 0, all checks passed** |
| `run-verify.sh`, this `patch.diff` on the base | PASS (14 green; 10 red without the fix) |
| `xtask dst`, unfixed base + the `network.rs` edit | red, as it should be: 2 tests |
| `xtask dst`, unfixed base + the new DST property | red, as it should be: the 2 new tests, and the seed replay that calls one |
| `patch.diff` applied to a clean base | identical to the worktree |
| `cargo fmt --all --check`, `git diff --check`, `typos`, gitleaks (the commit hook) | clean |

The red legs ran in a scratch clone, not in the host's checkouts.

`network.rs` is the only existing test whose assertions changed. In `crates/dst/tests/custodian.rs` the
patch only adds lines: the property and its reach check, their two registrations, and one call at the
end of `committed_regression_seeds_stay_green`.
