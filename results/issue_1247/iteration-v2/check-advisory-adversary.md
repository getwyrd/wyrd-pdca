# Adversarial review — #1247 (inode allocator stops trusting the counter)

I tried to break the fix and its proof. I could not break the production code. I found one real hole in the test evidence and one wrong count in the gate summary.

## Findings

- NEEDS-HUMAN [impl] — **Neither `u64::MAX` guard is tested. Either one can be broken and all 11 tests still pass.** `crates/core/src/inode_alloc.rs:226` computes `id + 1`. Two guards keep that from overflowing: the `NO_SUCCESSOR => FIRST_ID` arm in `start_of` (`inode_alloc.rs:164`) and the `next < NO_SUCCESSOR` bound in `after` (`inode_alloc.rs:174`). Leg (D) always puts records at **both** `u64::MAX` and `u64::MAX - 1` (`crates/server/tests/inode_allocator_safety.rs:309-310`). That means the walk always finds `u64::MAX` occupied and steps past it, so neither guard decides anything. I ran each mutant against the 11 binding tests in a scratch copy, and both passed:
  - Mutant 1 (delete the arm at `:164`): set the counter to `u64::MAX - 1` on an empty redb store and allocate twice. The real code returns `u64::MAX - 1`, then `1`. The mutant panics on the second call with `attempt to add with overflow` at `inode_alloc.rs:226`. This is the normal way to reach a counter of `u64::MAX`: handing out `u64::MAX - 1` writes exactly that, with no stray record involved.
  - Mutant 2 (`<` → `<=` at `:174`): put a record at `inode:<u64::MAX - 1>` only, with no `inode:<u64::MAX>`, and set the counter to `u64::MAX - 1`. The real code returns `1`. The mutant panics with the same overflow at `:226`.

  Nothing else would catch these. The DST leg never gets near the top of the id space, `inode_alloc.rs` has no `#[cfg(test)]` unit tests, and C5-mutants is deferred to the settled round. This is the exact defect leg (D) exists for ("no panic, no `Ok(0)`"), so the test should prove it without a stray record too. Fix: add a no-stray case to leg (D) (counter at `u64::MAX - 1` on a free id, then at `u64::MAX`, then at an occupied `u64::MAX - 1` with `inode:<u64::MAX>` absent), or add core unit tests for `start_of` and `after`.

- **The gate summary overstates the red count.** `check-gates.json` row C4-verify says "11 test(s) ran red". `gate-logs/C4-verify.log` shows the red leg as `1 passed; 10 failed`. The test that passes on the base is `no_commit_starts_after_the_budget_and_one_in_flight_runs_to_its_end`, and brief leg (G) predicts that. So the evidence is fine (10 red, 1 expected green on the base). Only the harness's count is wrong. This doesn't block the fix.

- **Minor stale comment** (no action needed for this PR): `crates/metadata-fault-conformance/src/lib.rs:461` still says its contention model works "exactly as `alloc_inode` does (`crates/server/src/cli.rs`'s budgeted backoff loop)". The allocator now lives in `crates/core/src/inode_alloc.rs` and reads two more keys per attempt.

## Attacks that did not land

- **Red→green rerun.** I rebuilt the patched tree and all 11 tests passed. On the base, each leg fails for the reason the brief predicts:
  - (A) and (B) answer `Conflict`.
  - (C) hands out obligated id 7.
  - (D) overflows at `store.rs:99`.
  - (E) fails to parse the counter.
  - (F) hangs until the 20 s harness limit.
  - The walk leg hands out occupied id 1.
  - The slow-read leg starts a commit at 3 s.
- **Production path.** The tests call `wyrd_server::cli::alloc_inode`, which hands off directly to core `allocate` with the production `AllocClock`. They also go through `Gateway::{put_object, recover}`. None of it is a parallel copy of the allocator.
- **Budget.** Every store call is checked against the deadline before it starts (`inode_alloc.rs:208`, `:240`, `:265`, `:324`, `:330`), and the backoff never sleeps past it (`:257`). Last round's slow-read finding is now covered by `no_read_starts_after_the_budget`, which delays every kind of call. The DST now asserts that no call starts after the deadline (`crates/dst/tests/concurrency.rs`, the `*start < deadline` check). That closes last round's complaint that the 2510 ms bound was too loose.
- **Obligation scan.** An empty `scan_page` result is always the end of the range (`crates/traits/src/lib.rs`, clause 3, "An empty page is therefore always terminal"), so `limit = 1` is enough. Generation obligations only exist in `Bytes` mode (`crates/core/src/multipart/retire.rs:1317`), so scanning one mode covers them all.
- **DST strength.** Removing `require_absent(inode_key(id))` from the claim commit (`inode_alloc.rs:225`) passes the binding test but fails the DST leg at `concurrency.rs:1143` ("handed out while durable state keyed by it existed"). The DST has real teeth.
- **Contention cost.** Healthy allocations now make 4 store calls instead of 2. A burst probe (paused time, every call delayed) measured how many allocations succeed within one 2 s budget: at 5 ms per call, 31 on the base vs 27 patched; at 1 ms, 35 vs 34. The drop is small. The ceiling itself comes from the base's backoff, which has no jitter.
- **Reused ids through multipart.** A replayed Complete returns only the stored ETag and timestamp (`crates/server/src/multipart.rs`, `seam_publication`). The drain afterwards uses `(inode, version - 1)` right after the flip. A reused id doesn't reach either.
- **Reworked tests.** `gateway_lease_expiry.rs` still forces a losing PUT, now by refusing the dirent commit, and keeps the future-lease assertion. `s3_http_wire.rs` keeps its with-`recover` round trip and adds a check that `recover` seeds the counter above the legacy inode before any PUT. Neither test was weakened.

<!-- pdca:leaf-complete -->
