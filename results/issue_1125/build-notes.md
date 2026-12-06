# Build notes — issue 1125 / health-probe-port-race (iteration 3)

Target: getwyrd/wyrd @ main, origin/main `c4644a2`. Pre-patch line numbers are `@c4644a2`.
Post-patch line numbers are `+L`, in the patched `crates/server/tests/health_probe.rs`.
The patch is **test-only**: one file, `crates/server/tests/health_probe.rs`. It touches no
production code, no CLI, no default health-bind policy, and no other test file.

## Iteration 3: what changed, and why

The carry-forward asked for one thing. The regression test
`a_taken_health_port_is_retried_on_a_fresh_address` must prove that the retry **happened**,
not only that the outcome is right. It must show that the first attempt was handed `taken`
and was refused, that the helper then retried on a fresh address, and that there were at least
2 attempts. A version without the retry must fail the test. The v2 adversary showed the gap.
Their mutant made the helper never try `first`, and the v2 test still passed 1/1.

I applied `iteration-v2/patch.diff` to the clean worktree (`c4644a2`). I confirmed the result
was byte-identical to the bundle's v2 `health_probe.rs` (`cmp`). Then I changed only the
following. Everything else is kept as the carry-forward asked: the reserve/retry design, the
witness, the 8-attempt budget (not raised), the bounded and checked joins, and the stress
harness.

1. **The helper reports the addresses it lost.**
   - `serve_controllable_trying_first` now returns `(Served, Vec<SocketAddr>)` in place of
     `Served` (`+L281`). The second element is the `lost` vector that v2 already built for
     its exhaustion panic (`+L283`, pushed at `+L346`), so no new state is added.
   - The success return passes it out: `return ((health_bind, endpoint, tx, handle), lost);`
     (`+L332`).
   - The doc comment states the contract (`+L271-274`). Each entry was configured on an
     attempt whose probe bind was refused with `AddrInUse`, and the entries are in the order
     tried. The helper pushes to `lost` only in the `AddrInUse` arm (`+L340-347`). Every other
     `serve` outcome panics (`+L348`), and success returns. So the attempts were exactly `lost`
     followed by the returned address.
2. **`serve_controllable_bounded` drops the report** (`+L246-255`):
   `let (served, _lost) = …; served`. The 13 other tests and their call sites are unchanged
   from v2.
3. **The regression test asserts that the retry happened** (`+L1095`, `+L1104-1124`). It does
   this right after the helper returns, before anything is dialed:
   - `assert_eq!(lost.first(), Some(&taken), …)` (`+L1111-1116`). Because the attempts were
     exactly `lost` followed by the returned address, this says that the first attempt was
     handed `taken` and that its probe bind was refused with `AddrInUse`.
   - `assert!(attempts >= 2, …)` with `attempts = lost.len() + 1` (`+L1110`,
     `+L1117-1120`). This is the carry-forward's stated form. It follows from the line above
     (a non-empty `lost` gives `attempts >= 2`). I kept it as its own assertion so that the
     sign-off's requirement can be read in the test as written. It costs 4 lines.
   - `assert_ne!(health_bind, taken, …)` (`+L1121-1124`). This is v2's existing assertion,
     moved up from after the dials. The returned server came from a later attempt on another
     address.
   - The doc comment (`+L1054-1057`) now describes what the test proves, and why a helper
     without the retry fails it.

**Why only the prefix is pinned, not `lost == [taken]`.** The v2 adversary suggested
`lost == [taken]`. Under real port churn, though, the second attempt's fresh reservation can
itself be stolen. The helper then loses it too and retries again. That is the recovery under
test, and `lost` becomes `[taken, x]`. An exact-equality assertion would then fail the test
over port allocation, which is the defect class this issue removes (the brief's invariant: "a
test fails only for a reason about the code it tests"). The fresh-address losses are real: v2's
patched stress run logged 54 of them across 100 runs. Pinning the first entry is enough to bind
the requirement. I also did not assert that `health_bind` is absent from `lost`: a lost port can
be freed by its thief and handed out again by a later reservation. Only `taken` is held for the
whole test, by the foreign server.

## Verification

### Deterministic regression test: forced reverts (iteration 3)

The literal origin/main file cannot run this test, because there the helper takes the address
as a parameter instead of returning it. So the red legs revert or break only the helper's retry
behaviour, keep the new test, and run it. I ran every leg with
`timeout 900 cargo test -p wyrd-server --test health_probe [-- --exact a_taken_health_port_is_retried_on_a_fresh_address]`,
which is the same `cargo test -p <crate> --test <target>` form that
`engine/scripts/run-verify.sh` uses, with a timeout. After each leg I restored the fixed file
and confirmed it byte-identical (`cmp`). The mutation script was `mutate.py`, under
`$PDCA_SCRATCH/pdca-builder-1125-mutants/`.

| Leg | Mutation (helper only; test kept) | Result |
|---|---|---|
| **green** | none (the shipped file) | **14/14 passed** in 2.01 s |
| M1 `skip-first` | the v2 adversary's mutant: `let _ = first.take(); let health_bind = reserve_addr().await;` (the helper never tries `taken`) | **FAILED** at `health_probe.rs:1109` (the mutant's line, which is `+L1111` here): `the first attempt is handed the taken port 127.0.0.1:41749 and refused; the helper made 1 attempt(s) and lost []`, `left: None, right: Some(127.0.0.1:41749)` |
| M1 control | the **same** M1 mutant applied to the **v2** test file | **passed 1/1**. This reproduces the adversary's finding: v2 could not see this mutant, and v3 does |
| M2 `one-attempt` | `HEALTH_BIND_ATTEMPTS = 1` (`taken` is tried, with no retry) | **FAILED** at `+L351`: `the health probe lost all 1 addresses it tried to another bind: [127.0.0.1:33743]` |
| M3 `single-attempt-no-wait` | origin/main's single-attempt shape: spawn `serve` and return at once, with no witness wait and no retry | **FAILED** at the new assertion: `the helper made 1 attempt(s) and lost []`, `left: None, right: Some(127.0.0.1:44301)`. Before this iteration, the same shape failed later, at the dial, with `Unimplemented` |

So each version without the retry fails the test: one that skips `taken`, one that tries it
once and stops, and one that never waits or retries at all. M1 and M3 fail at the
iteration-3 assertion itself.

### Statistical stress (the brief's posture b)

The harness is v2's, unchanged: `churn.py` and `stress.sh` under
`$PDCA_SCRATCH/pdca-builder-1125-stress/`, reproduced in `iteration-v2/build-notes.md`
§Verification.
- `churn.py` keeps a rotating pool of LISTENING sockets on OS-assigned loopback ports.
- `stress.sh <bin> <runs> <logs> <churners> <pool> [args]` runs the compiled `health_probe`
  binary repeatedly with libtest's default full parallelism (16 threads on this host), with
  each run under `timeout 120`.

Invocation: `stress.sh <bin> N <logs> 2 1500 --nocapture`.

| Binary | N | Failing runs | Notes |
|---|---|---|---|
| origin/main `c4644a2` (iterations 1 and 2) | 50 + 100 + 50 | **102/200** (51%) | kept from v1/v2, as the carry-forward asked. Connection failures (the #1125 class) and wrong-server answers appeared, and 10-11 of the 11 `reserve_addr` tests failed at least once |
| patched v1 / v2 (iterations 1 and 2) | 100 + 100 | **0/200** | kept from v1/v2 |
| **patched, iteration 3 (shipped)** | 100 | **0/100** | all 100 runs `14 passed`. **151 retries logged = 100 deterministic (the regression test, one per run) + 51 real lost-port races.** Every real race was absorbed before its test asserted anything. The regression test passed in all 100 runs under churn. The retry log line names only the port, not the test, so I cannot tell whether any of the 51 hit the regression test's own second attempt. The prefix-only assertion is what tolerates that case (see above) |

Failure rate on origin/main: 51% (102/200). If the fix did nothing, 0 failures in 100 runs
would have a probability of about 0.49^100 ≈ 1e-31. So 0/100 is not luck. The binary was
built with `cargo test -p wyrd-server --test health_probe --no-run` from the shipped file
(`cmp`-identical to `fixed-v3.rs`) and copied to `health_probe-v3`. The extreme 4-churner
envelope from the v2 review (11/50 runs exhausting the 8-attempt budget) was accepted at
sign-off as outside the requirement. So I did not re-run it, and the budget is unchanged.

## Refuting my own test

- **(a) Genuine red?** Yes. With the retry removed in three different ways (M1, M2 and M3
  above), the regression test fails each time. Two of those failures are at the new assertion
  this iteration adds. The M1 control shows the v2 test passing the same mutant, so the new
  assertion is what binds. origin/main's binary also fails under stress (51%, above).
- **(b) Production path?** Yes. The test drives the real
  `DServer::bind` → `with_health_bind` → `register` → `DServer::serve` composition. The bind
  that is refused is production's `TcpListener::bind(health_bind)` (`dserver.rs:993`). `lost`
  records production's own `AddrInUse` (`dserver.rs:995-998`), as the helper reads it from the
  real `serve` task's result (`+L334-346`). The foreign server is a real `DServer`.
  `WitnessedStore` only delegates and observes.
- **(c) Fixture includes the fault?** Yes. A real foreign `DServer` data plane holds `taken` for
  the whole test, and `taken` is the first address the helper is handed. `lost.first() ==
  Some(&taken)` is the evidence that the fault was hit, and not curated out. Under stress, the
  churners really steal probe ports (the retry count beyond the 100 deterministic ones, above).

## Commit-readiness

I ran all of these on the final iteration-3 worktree.

- `cargo fmt -p wyrd-server -- --check`: clean.
- `cargo clippy -p wyrd-server --all-targets -- -D warnings`: clean.
- `typos crates/server/tests/health_probe.rs`: clean.
- **The target's pre-commit hooks** (`.pre-commit-config.yaml`):
  - `forbid-machine-local-files`: its regex does not match the path.
  - `gitleaks` over `git diff`: no leaks.
  - The `gitleaks-staged-blobs` equivalent
    (`gitleaks stdin --no-banner --redact --ignore-gitleaks-allow < health_probe.rs`): no leaks.
- `patch.diff` is `git diff` of the worktree against `c4644a2`. It reverse-applies cleanly
  (`git apply --check -R`).
- New crate roots: none. The file keeps its `#![forbid(unsafe_code)]`.
- **Full gate:** `PDCA_WORKTREE=<worktree> timeout 3600 ./engine/xtask.sh ci` (`cargo xtask
  ci`) on the **final** file: **exit 0, "xtask ci: all checks passed"**.
  - The workspace test step ran `tests/health_probe.rs`: 14 tests, all ok, including
    `a_taken_health_port_is_retried_on_a_fresh_address`, in 2.01 s.
  - The only warnings were `cargo deny` config notices from the unchanged deny config
    (`license-not-encountered`, `unknown-advisory`, `advisory-not-detected`), the same as
    v2's. They are not failures.
  - Log: `$PDCA_SCRATCH/pdca-builder-1125-mutants/xtask-ci-v3-final.log`.
- **A note on the evidence file.** The forced-revert legs and the stress binary were built
  from `fixed-v3.rs`. The shipped file differs from it in one comment only (`+L246`, a grammar
  fix: "Lost ports are only recovered from here; …"), which I made after those runs. The
  behaviour is identical, and the final `cargo xtask ci` above ran the shipped file. An
  earlier full `xtask ci` on `fixed-v3.rs` had also passed (exit 0).

### Self-review against the repo's review rubric

- **Test fidelity / count-based assertions:** the rubric forbids "a count-based assertion that
  can pass while the property fails". `attempts >= 2` alone would be one: two lost fresh
  addresses with `taken` never tried would satisfy it. So it is paired with the identity
  assertion `lost.first() == Some(&taken)`, which runs first and pins the property. The count
  is never the only check.
- **Await discipline:** this iteration adds no awaits. Every await in the patch stays bounded,
  as in v2.
- **No silent skips:** only `AddrInUse` is recorded and retried. Every other `serve` failure,
  exhausting the budget, and a teardown hang, error or panic all still fail the test.
- **No shared mutable global state:** `lost` is local to one helper call.
- **Docs currency:** no port, API, RPC, CLI flag or persisted field changed, so no
  architecture doc is due.
- **Clock:** no new correctness-lifecycle clock read.
- **Out of scope:** the pre-existing `let _ = handle.await;` teardowns in the other tests are
  origin/main's, and their lines are untouched. This is the same as v2.

## Scratch left for the harness

Everything throwaway is under the harness-owned `$PDCA_SCRATCH`
(`/var/tmp/pdca/wyrd-pdca-0b1bd2ee/issue_1125`):

- `pdca-builder-1125-mutants/`: `fixed-v3.rs` (the restore copy used by the mutation legs),
  `fixed-v3-final.rs` (the shipped file), `mutate.py`, the per-leg logs (`skip-first.log`,
  `one-attempt.log`, `single-attempt-no-wait.log`, `v2-skip-first.log`), `v3.diff`, and both
  `xtask-ci-v3*.log`.
- `pdca-builder-1125-stress/`: v2's harness, plus `health_probe-v3` and `logs-v3/`.

Under the builder's filesystem rule the harness reclaims that root, so I ran no `rm`. Nothing
was written to `/tmp`, or outside the worktree, the bundle and `$PDCA_SCRATCH`.
