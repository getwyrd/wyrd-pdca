# Build notes — issue 1125 / health-probe-port-race (iteration 2)

Target: getwyrd/wyrd @ main, origin/main `c4644a2`. Pre-patch line numbers are `@c4644a2`;
post-patch line numbers are `+L` (the patched `crates/server/tests/health_probe.rs`).
The patch is **test-only**: one file, `crates/server/tests/health_probe.rs`. No production
code, CLI, default health-bind policy, or other test file is touched.

## Iteration 2: what changed, and why

The carry-forward asked for one thing: bound the new regression test's two shutdown joins,
and check their results instead of discarding them with `let _ =`. The T4 batched review's
three blocking findings were all this one finding, at `health_probe.rs:1118` of the v1 patch
(`review-batch.md` lines 11-13): "serve-task joins lack timeouts". Everything else in the v1
patch is kept unchanged, as the carry-forward asked, including the reserve/retry design and
the stress harness. I applied `iteration-v1/patch.diff` to the worktree. Before editing, I
confirmed the result was byte-identical to the bundle's `health_probe.rs`.

The only change against v1 is the teardown of
`a_taken_health_port_is_retried_on_a_fresh_address` (`+L1117-1134`, replacing v1's
`:1117-1120`):

```rust
    drop(client);
    let _ = shutdown.send(());
    tokio::time::timeout(Duration::from_secs(10), handle)
        .await
        .expect("the retried server's serve() returns after shutdown")
        .expect("the retried server's serve task joins")
        .expect("the retried server exits cleanly at shutdown");
    let _ = foreign_shutdown.send(());
    tokio::time::timeout(Duration::from_secs(10), foreign_handle)
        .await
        .expect("the foreign server's serve() returns after shutdown")
        .expect("the foreign server's serve task joins")
        .expect("the foreign server exits cleanly at shutdown");
```

- **Both joins are bounded** with `tokio::time::timeout`, so a shutdown that hangs fails the
  test after 10 s instead of hanging it forever.
- **The results are checked at three levels.** `Elapsed` means a hang. A `JoinError` means
  the serve task panicked. `Err` from `serve` means it failed. Each one fails the test with a
  message that names the server.
- **The pattern is the file's own.** I copied it from
  `a_connected_watch_stream_does_not_pin_shutdown` (`health_probe.rs:502-513 @c4644a2`,
  `+L612-623`), which uses the same 10 s bound and the same `.expect` chain. So no new
  convention is introduced.
- **Why 10 s, which is more than "a few seconds".** The serve task's shutdown is itself
  bounded in production by the data drain plus `HEALTH_SHUTDOWN_GRACE` (2 s,
  `crates/server/src/dserver.rs:99`). That grace applies once in the health server's shutdown
  future (`dserver.rs:1256-1260`) and once in the join (`dserver.rs:1331`). So the worst
  case for a clean exit is a little over 4 s. 10 s keeps headroom on a loaded CI runner, so
  the bound is never a flake source, which is what this issue is about. It is also the value
  the existing join in the same file uses. In practice the whole 14-test binary finishes in
  about 2 s.
- **`drop(client)` before shutdown** (`+L1122`). The test is done with the probe client, so
  it hangs up first. Shutdown then never waits on it, and the bound only has to cover the
  drain and the grace. This changes nothing the test asserts.
- **`let _ = shutdown.send(())` is kept on purpose** (`+L1123`, `+L1129`). `send` fails only
  if the receiver is gone. The receiver lives in the `stop` future that `serve` owns, so a
  failed send means `serve` has already returned, and the checked join right after it then
  reports *why*. That is more useful than a bare "send failed" panic. The comment at
  `+L1117-1121` says this.

The remaining `let _ = handle.await;` teardowns in the other tests
(`+L437, 504, 570, 687, 782, 837, 905, 974, 1239`) are origin/main's, and their lines are
untouched by this patch. The carry-forward scoped the fix to the new test's two joins
("Keep everything else"), and the brief asks for a narrow, test-only fix. If a reviewer raises
them, they are out of this PR's scope (a pre-existing pattern), and the right response is a
decline that points to a tracking issue.

## The defect, confirmed (unchanged from v1)

`reserve_addr()` (`health_probe.rs:73-80 @c4644a2`) binds `127.0.0.1:0`, reads the port and
drops the listener. The server binds that address only later, inside the spawned `serve` task
(`crates/server/src/dserver.rs:993`). Any bind of an OS-assigned port in that window can be
handed the freed port. That includes another test's `DServer::bind(.., "127.0.0.1:0")`
(`health_probe.rs:202 @c4644a2`), another `reserve_addr()`, or a foreign process. When that
happens, `serve` fails with `AddrInUse` in the background: it revokes its lease and returns
`Err` (`dserver.rs:995-998`). The test then dials a socket that is not its own. Both CI
symptoms reproduce. Connection failures (the #1125 class) appear in every baseline stress run
below. `Unimplemented` (the bundle-1142 class) appeared once in v1's 100-run baseline, and it
is deterministic in the red leg of the regression test below.

## The change (every hunk, with citations)

Hunks 1-9 and 10's body are v1's, unchanged. The line numbers are re-checked against the
iteration-2 file, and everything up to `+L1116` is identical to v1.

1. **`WitnessedStore`** (`+L154-196`). This is a delegating `ChunkStore` over
   `Arc<ControllableStore>` that fires a `watch` witness on entry to `health()` (`+L194`). It
   fires on *entry* because a `Stalling` read never returns. It proves that **this** server
   holds its configured probe port:
   - `serve` binds the probe listener first (`dserver.rs:993`).
   - Only then does it spawn the readiness refresher (`dserver.rs:1035-1041`). The
     refresher is the only `health()` caller on that path (`dserver.rs:1087`).
   - A failed bind returns before the refresher exists (`dserver.rs:995-998`).
   - The data plane's own `Health` RPC (`crates/chunkstore-grpc/src/server.rs:209`) needs a
     data-plane client, and none exists before the helper returns.
2. **`HEALTH_BIND_ATTEMPTS = 8`** (`+L199-202`) bounds the retry.
3. **`type Served`** (`+L215-222`). The helpers now **return** the configured probe address
   they bound, because a retry can change it.
4. **`serve_controllable` / `serve_controllable_bounded`** (`+L224-254`, replacing
   `:161-229 @c4644a2`). These are thin wrappers now, with no `health_bind` parameter.
5. **`serve_controllable_trying_first`** (`+L256-347`) is the core of the fix. Per attempt
   it does the following:
   - Takes the next address: `first`, then fresh `reserve_addr()` reservations
     (`+L277-280`).
   - Builds the server over a `WitnessedStore` with `with_health_bind(addr)` (`+L291`).
   - **Keeps the original assertion** that `health_bind() == Some(addr)` (`+L297-301`, the
     same assertion as `:211-215 @c4644a2`).
   - Registers and spawns `serve` exactly as before.
   - Waits, bounded at 5 s, for the witness (`+L316-322`). If it fired, the helper returns
     the address, so the test dials exactly the configured address.
   - If the witness's sender was dropped, `serve` ended without reading health. The helper
     joins the task, bounded at 5 s (`+L326-330`). On `AddrInUse` it logs and retries on a
     fresh address (`+L331-339`). Any other error panics (`+L340`).
   - After 8 lost ports it panics and lists them (`+L343-346`).
6. **`reserve_addr` doc** (`+L69-76`). The doc now states the window honestly, in place of
   "the tiny re-bind window is tolerated". The body is unchanged.
7. **Module doc** (`+L22-26`) and **`health_client` doc** (`+L349-352`) are updated to match.
   `health_client`'s retry loop and every existing timeout are unchanged.
8. **10 helper call sites** (`+L414, 453, 524, 589, 656, 707, 799, 854, 923, 1178`). Each
   `let health_bind = reserve_addr().await; let (endpoint, ..) = serve_controllable(.., health_bind, ..)`
   becomes `let (health_bind, endpoint, ..) = serve_controllable(..)`. The test bodies are
   otherwise unchanged.
9. **`a_health_bind_failure_revokes_the_registration`** (`+L992-998`, `+L1034`). The blocker
   binds `127.0.0.1:0` itself and keeps holding it, so there is no reserve-then-rebind window.
   The test means what it meant before: a concrete, occupied probe port, `serve` fails, and
   the lease is revoked.
10. **New regression test `a_taken_health_port_is_retried_on_a_fresh_address`**
    (`+L1037-1135`).
    - A **foreign D server's data plane** (no health service) holds a port, and the helper
      is handed that port first (`Some(taken)`, `+L1088`).
    - The test asserts that the returned address answers `grpc.health.v1` SERVING, and
      that it is **this** server's probe: it flips to NOT_SERVING when this test's store goes
      Unhealthy.
    - It asserts that the address is not the taken port (`+L1112-1115`).
    - Iteration 2 adds the bounded, checked teardown (`+L1117-1134`) described above.

`an_ephemeral_health_bind_refuses_at_the_builder` (`+L1137-1147`, `:934-944 @c4644a2`) is
untouched, and so are `dserver.rs`, `cli.rs`, and every other test file.

## Why a test-side fix suffices (unchanged from v1)

The success criterion allows option (a): retry on a fresh address, transparently, before
asserting anything. The witness makes "before" exact: the helper returns only once this
server's listener holds the port, and from then until shutdown nothing can take it.

Alternatives I ruled out:

- **A pre-bound `std::net::TcpListener` builder method (production).** It would be a new
  public `DServer` method, roughly 20-30 lines in `dserver.rs` plus an architecture-doc
  touch under the docs-currency rule. It would also bind an OS-assigned port that the test
  reads back, which the brief forbids ("not an OS-assigned port read back"). And it would
  stop exercising `TcpListener::bind(health_bind)` at `dserver.rs:993`.
- **Confirming by dialing alone.** Every `DServer` probe publishes the same names, so a
  colliding server would answer the dial. The witness is causal, not inferred from whatever
  answers.
- **Non-ephemeral ports, or a distinct `127.x.y.z` per test.** These do not stop foreign
  fixed-port or wildcard binds. They do not coordinate parallel processes. Only `127.0.0.1`
  exists by default on macOS.
- **Longer timeouts, or serial execution.** The brief forbids both, and neither helps.

## Verification

### Statistical stress (the brief's posture b): red on origin/main, green after

I recreated the v1 harness under `$PDCA_SCRATCH/pdca-builder-1125-stress/`, which the
harness reclaims, so it is reproduced here.

`churn.py` (the competing process) keeps a rotating pool of LISTENING sockets on OS-assigned
loopback ports:

```python
import collections, socket, sys
pool_size = int(sys.argv[1]) if len(sys.argv) > 1 else 2000
pool = collections.deque()
while True:
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    try:
        s.bind(("127.0.0.1", 0)); s.listen(1)
    except OSError:
        s.close(); continue
    pool.append(s)
    if len(pool) > pool_size:
        pool.popleft().close()
```

`stress.sh <test-binary> <runs> <logdir> <churners> <pool> [binary args]` starts `<churners>`
copies of `churn.py` (`python3 -I`). It then runs the compiled `health_probe` binary `<runs>`
times, each run under `timeout 120` with libtest's default full parallelism (16 threads on
this host). It counts failing runs, logged retries, failing tests and error kinds. I built
both binaries with `cargo test -p wyrd-server --test health_probe --no-run` and copied them
into scratch. The base binary was built from `git show HEAD:crates/server/tests/health_probe.rs`
(origin/main `c4644a2`), and the file was then restored and confirmed byte-identical with
`cmp`. Invocation: `stress.sh <bin> N <logs> 2 1500 [--nocapture]`. The host's ephemeral
range is 32768-60999.

| Binary | N | Failing runs | Notes |
|---|---|---|---|
| origin/main `c4644a2` (iteration 1) | 50 | **25/50** | v1 evidence, kept as the carry-forward asked |
| origin/main `c4644a2` (iteration 1) | 100 | **50/100** | v1: every one of the 11 `reserve_addr` tests failed at least once |
| patched, v1 (iteration 1) | 100 | **0/100** | v1: 136 retries = 100 deterministic + 36 real races |
| **origin/main `c4644a2` (re-run, iteration 2)** | 50 | **27/50** | 10 of the 11 `reserve_addr` tests failed at least once (34 failing tests across 27 runs). Errors: `Check`/`Watch` answered with `Unknown: transport error … ConnectionReset` (32×), and `Cancelled … connection closed` (2×). Every one of them dialed a churner's socket instead of the probe |
| **patched, iteration 2 (final, shipped)** | 100 | **0/100** | all 100 runs `14 passed`. **154 retries logged = 100 deterministic (the regression test) + 54 real lost-port races**, every one absorbed before the test asserted anything |

Failure rate on origin/main: 54% (27/50) in this re-run, and 51% (102/200) across all three
baseline runs. If the fix did nothing, 0 failures in 100 runs would have a probability of about
0.49^100 ≈ 1e-31, so the green leg is not luck.
The fixture really does inject the fault: in the final run the churner stole a probe port 54
times, and each steal was retried without the test seeing it.

### Deterministic regression test (the brief's posture a), re-run on the iteration-2 file

- **Green** with the fix: `timeout 900 cargo test -p wyrd-server --test health_probe` gives
  14/14 passed, in 2.01 s.
- **Red** with the fix reverted. I replaced `serve_controllable_trying_first` from the
  witness wait onward (`+L313-346`) with origin/main's single-attempt behaviour (spawn
  `serve`, return at once, with no wait and no retry). I kept the new test and ran the
  binary:
  ```
  test a_taken_health_port_is_retried_on_a_fresh_address ... FAILED
  panicked at crates/server/tests/health_probe.rs:357:18:   <- wait_for_check's expect in the reverted variant
  Check RPC succeeds (the health service is registered): Status { code: Unimplemented, ... }
  test result: FAILED. 13 passed; 1 failed
  ```
  This is exactly the bundle-1142 symptom. I then restored the fixed file and confirmed it
  byte-identical (`cmp`).
- **The new bounded joins bind (iteration-2 specific).** I replaced
  `let _ = foreign_shutdown.send(());` with a line that keeps the sender alive and never
  sends, so the foreign `serve` cannot shut down. The test then failed after 10.03 s at the
  new join:
  ```
  panicked at crates/server/tests/health_probe.rs:1131:10:   <- the foreign join's first .expect; +L1132 in the shipped file (its comment gained a line afterwards)
  the foreign server's serve() returns after shutdown: Elapsed(())
  test result: FAILED. 0 passed; 1 failed
  ```
  With v1's `let _ = foreign_handle.await` the same mutation hangs the test forever, which
  is exactly the review finding. File restored, `cmp` identical.

The literal origin/main file cannot run the new test, because there the helper takes the
address as a parameter instead of returning it. So the red leg reverts only the helper's
retry and witness logic. The patch modifies an existing test file and adds none, so C4-verify
takes its green-only fallback path. The red evidence is the stress table and the forced
reverts above.

### Refuting my own test

- **(a) Genuine red?** Yes. With the helper reverted to single-attempt, the new test fails
  with `Unimplemented`. origin/main's binary fails under stress (table above). For the
  iteration-2 change itself, a hung foreign shutdown fails the test at the new bounded join
  (`Elapsed`), where v1 would hang.
- **(b) Production path?** Yes. Every test drives the real `DServer::bind` →
  `with_health_bind` → `register` → `DServer::serve` composition. The bind that loses the
  race is production's `TcpListener::bind(health_bind)` (`dserver.rs:993`), and the retry
  reacts to production's `AddrInUse` (`dserver.rs:997`). The foreign server is a real
  `DServer`. The new joins await the real `serve` futures' results. `WitnessedStore` only
  delegates and observes.
- **(c) Fixture includes the fault?** Yes. In the regression test the foreign server actually
  holds the first port the helper is handed. Under stress the churner really takes probe
  ports: the logged retries in the fixed run, beyond the 100 deterministic ones, are real
  lost-port races that were absorbed.

## Commit-readiness

All of these were run on the final iteration-2 worktree.

- `cargo fmt -p wyrd-server -- --check`: clean.
- `cargo clippy -p wyrd-server --all-targets -- -D warnings`: clean.
- `typos crates/server/tests/health_probe.rs`: clean.
- **The target's pre-commit hooks** (`.pre-commit-config.yaml`):
  - `forbid-machine-local-files`: does not match `crates/server/tests/health_probe.rs`.
  - `gitleaks` over `git diff`: no leaks.
  - The `gitleaks-staged-blobs` equivalent (`gitleaks stdin --no-banner --redact
    --ignore-gitleaks-allow < health_probe.rs`): no leaks.
- `git apply --cached --check patch.diff` against an index equal to `c4644a2`: applies
  cleanly.
- New crate roots: none. The file keeps its `#![forbid(unsafe_code)]`.
- **Full gate:** `PDCA_WORKTREE=<worktree> timeout 3600 ./engine/xtask.sh ci` (`cargo xtask
  ci`): **exit 0, "xtask ci: all checks passed"**.
  - The workspace test step ran `tests/health_probe.rs`: 14 tests, all ok, including
    `a_taken_health_port_is_retried_on_a_fresh_address`, in 2.02 s.
  - The only warnings were `cargo deny` config notices from the unchanged deny config
    (2× `advisory-not-detected`, 2× `unknown-advisory`, 1× `license-not-encountered`). They
    are not failures.
- The patch differs from v1 only in the new test's teardown (`diff` of the two patch.diff
  files, ignoring `index` lines). That is `+L1117-1134`: 18 lines in place of v1's 4 (two
  `let _ = ….await` joins and their two `send`s), so the hunk grows by 14. The only other
  difference is the shifted header of the hunk after it.

### Self-review against the repo's review rubric

- **Await discipline:** every await on external work in the patch is now bounded and fails
  closed. That covers the helper's witness wait (5 s) and its retry join (5 s), plus
  `health_client` (5 s) and `wait_for_check` (5 s). Iteration 2 adds the regression test's
  two teardown joins (10 s each, checked), which were the only unbounded ones the patch added.
- **No silent skips or swallowed errors:** only `AddrInUse` is retried. Every other `serve`
  error, a serve-task panic, exhausting the 8 attempts, and now a teardown hang, error or
  panic all fail the test with the cause.
- **Test fidelity:** the production composition is unchanged and exercised. There is no new
  shared mutable global state.
- **Docs currency:** no port, API, RPC, CLI flag or persisted field changed, so no
  architecture doc is due.
- **Clock:** there is no new correctness-lifecycle clock read, only tokio test-side bounds.
- **Out of scope:** the pre-existing unbounded teardowns in the other tests are left alone
  (see above).

## Scratch left for the harness

Everything throwaway lives under the harness-owned `$PDCA_SCRATCH`
(`/var/tmp/pdca/wyrd-pdca-0b1bd2ee/issue_1125`):

- `pdca-builder-1125-stress/` (352 MB). It holds `churn.py`, `stress.sh`, the two copied
  `health_probe` binaries, the per-run logs `logs-base/` and `logs-fixed/`, `summary.txt`,
  and `xtask-ci.log`.
- `pdca-builder-1125-fixed.rs`, the restore copy used for the forced-revert legs.

Under the builder's filesystem rule, cleanup belongs to the harness, which reclaims that root,
so I ran no `rm`. Nothing was written to `/tmp` or outside the worktree and the bundle.
