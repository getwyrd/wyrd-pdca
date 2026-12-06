# Build notes — issue 1125 / health-probe-port-race

Target: getwyrd/wyrd @ main, origin/main `c4644a2`. Pre-patch line numbers are `@c4644a2`;
post-patch line numbers are `+L` (the patched `crates/server/tests/health_probe.rs`).
The patch is **test-only**: one file, `crates/server/tests/health_probe.rs`. No production
code, CLI, default health-bind policy, or other test file is touched.

## The defect, confirmed

`reserve_addr()` (`health_probe.rs:73-80 @c4644a2`) binds `127.0.0.1:0`, reads the port and
drops the listener. The server binds that address only later, inside the spawned `serve` task
(`crates/server/src/dserver.rs:993`). Any bind of an OS-assigned port in that window can be
handed the freed port. That includes another test's `DServer::bind(.., "127.0.0.1:0")`
(`health_probe.rs:202 @c4644a2`), another `reserve_addr()`, or a foreign process. When that
happens, `serve` fails with `AddrInUse` in the background: it revokes its lease and returns
`Err` (`dserver.rs:995-998`). The test then dials a socket that is not its own.

I reproduced both CI symptoms on unpatched origin/main with the stress run described below:

- `ConnectionReset` (79×) and `ConnectionRefused` (1×): the test dialed a foreign listener,
  or one that had already gone. This is the #1125 class. CI reported it as "cannot connect"
  in `shutdown_publishes_not_serving_before_draining`; with my churner it mostly appears
  as a reset, because the churner's sockets do listen.
- `Unimplemented`: the test dials another server's data plane. This is the bundle-1142
  symptom in `checks_still_answer_with_watch_streams_held_open`.

The stress run also turned up a **third, smaller instance of the same race**.
`a_health_bind_failure_revokes_the_registration` (`:883 @c4644a2`) reserves a port and then
re-binds it as its blocker (`:893-896 @c4644a2`). It failed once in the 100-run baseline,
when its blocker bind lost the port.

## The change (every hunk, with citations)

1. **`WitnessedStore`** (`+L154-196`). This is a delegating `ChunkStore` over
   `Arc<ControllableStore>` that fires a `watch` witness on entry to `health()` (`+L194`).
   It fires on *entry* because a `Stalling` read never returns. It is the proof that **this**
   server holds its configured probe port:
   - `serve` binds the probe listener first (`dserver.rs:993`).
   - Only then does it spawn the readiness refresher (`dserver.rs:1035-1041`). The refresher
     is the only `health()` caller on that path (`dserver.rs:1087`).
   - A failed bind returns before the refresher exists (`dserver.rs:995-998`).
   - The other `health()` caller is the data plane's own `Health` RPC
     (`crates/chunkstore-grpc/src/server.rs:209`). It needs a data-plane client, and none
     exists before the helper returns.
   - So the witness fires iff the probe bind succeeded.
2. **`HEALTH_BIND_ATTEMPTS = 8`** (`+L199-202`). This bounds the retry.
3. **`type Served`** (`+L215-222`). The helpers now **return** the configured probe address
   they bound, as well as endpoint, shutdown and handle, because a retry can change it.
4. **`serve_controllable` / `serve_controllable_bounded`** (`+L224-254`, replacing
   `:161-229 @c4644a2`). These are thin wrappers now, and they no longer take a `health_bind`.
5. **`serve_controllable_trying_first`** (`+L256-347`) is the core of the fix. Per attempt
   it does the following:
   - Takes the next address: `first`, then fresh `reserve_addr()` reservations (`+L277-280`).
   - Builds the server over a `WitnessedStore` with `with_health_bind(addr)` (`+L291`).
   - **Keeps the original assertion** that `health_bind() == Some(addr)`
     (`+L297-301`, the same assertion as `:212-216 @c4644a2`).
   - Registers and spawns `serve` exactly as before.
   - Waits, bounded at 5 s, for the witness (`+L313-322`).
   - If the witness fired, it returns the address, so the test dials exactly the configured
     address.
   - If the witness's sender was dropped, `serve` ended without reading health. The helper
     joins the task, bounded at 5 s (`+L326-330`), and downcasts the error. On `AddrInUse`
     it logs (captured by libtest) and retries on a fresh address (`+L332-339`). Any other
     error panics (`+L340`). A real failure is never masked.
   - After 8 lost ports it panics and lists the addresses (`+L343-346`).
6. **`reserve_addr` doc** (`+L69-76`). It used to say "the tiny re-bind window is tolerated
   (loopback, single test process)". That was false, and the doc now says what the window is
   and who handles it. The body is unchanged.
7. **Module doc** (`+L22-26`) and **`health_client` doc** (`+L349-352`) are updated to match.
   I left `health_client`'s retry loop unchanged and did **not** lengthen any timeout.
8. **10 helper call sites** (`+L414, 453, 524, 589, 656, 707, 799, 854, 923, 1164`; the 11th `reserve_addr` use on origin/main is item 9). Each
   `let health_bind = reserve_addr().await; let (endpoint, ..) = serve_controllable(.., health_bind, ..)`
   becomes `let (health_bind, endpoint, ..) = serve_controllable(..)`. The test bodies after
   that line are unchanged.
9. **`a_health_bind_failure_revokes_the_registration`** (`+L992-998`, `+L1034`). The blocker
   now binds `127.0.0.1:0` itself and keeps holding it, and `occupied` is read from it.
   There is no reserve-then-rebind window any more. The meaning is unchanged: a concrete,
   occupied probe port, `serve` fails, and the lease is revoked.
10. **New regression test `a_taken_health_port_is_retried_on_a_fresh_address`**
    (`+L1037-1121`).
    - A **foreign D server's data plane** holds a port. It has no health service, so it is
      exactly the bundle-1142 culprit.
    - The helper is handed that port first (`Some(taken)`, `+L1088`).
    - The test asserts that the returned address answers `grpc.health.v1` SERVING.
    - It asserts that the address is **this** server's probe: the probe flips to NOT_SERVING
      when *this test's* store goes Unhealthy.
    - It asserts that the address is not the taken port (`+L1112`).

Untouched, as the brief required: `an_ephemeral_health_bind_refuses_at_the_builder`
(`+L1128`, `:939 @c4644a2`), `dserver.rs`, `cli.rs`, and every other test file.

## Why a test-side fix suffices (and why I did not use the production fallback)

The success criterion allows option (a): a test whose health bind fails retries with a fresh
address, transparently, before it asserts anything. That is what is implemented. The witness
makes "before it asserts anything" exact: the helper returns only after this server's
listener holds the port. From then until shutdown the port is held, so nothing can take it.
No production change was needed.

Alternatives I ruled out:

- **Pre-bound `std::net::TcpListener` builder method (production).** This would make the race
  impossible. But it is a new public builder method on `DServer`, roughly 20-30 lines in
  `dserver.rs`. By the rubric's docs-currency rule it probably also needs an
  architecture-doc touch. It also defeats what the tests prove:
  - The probe would bind an OS-assigned port that the test reads back. The brief forbids
    exactly that ("not an OS-assigned port read back").
  - The production bind path the tests cover (`TcpListener::bind(health_bind)` at
    `dserver.rs:993`) would no longer run in this binary.
  
  The brief allows it only as a last resort, and the test-side fix makes it unnecessary.
- **Confirming by dialing alone** (the brief's second example). If something answers on
  the address, that does not identify it. Every `DServer` probe surface publishes the same
  `""`, `ChunkStore` and liveness names. So if two tests' reservations collided and the
  other server won the port, a dial would pass against the *wrong* server. The witness is
  causal, not a guess from what answers. The regression test adds the over-the-wire
  identity check on top (flipping *this* store's health).
- **Ports outside the ephemeral range, or a distinct `127.x.y.z` per test.** That only
  stops OS-assigned allocations. It does not stop a foreign fixed-port or wildcard
  (`0.0.0.0:P`) bind. It does not coordinate parallel test *processes*. And only
  `127.0.0.1` exists by default on macOS.
- **Longer timeouts, or serial execution.** The brief forbids both, and neither helps: the
  port belongs to someone else.

## Verification

### Statistical stress (the brief's posture b): red on origin/main, green after

The harness lived in `$PDCA_SCRATCH/pdca-builder-1125-stress/`, which the harness reclaims,
so it is reproduced here in full.

`churn.py` (the competing process). It keeps a rotating pool of LISTENING sockets on
OS-assigned loopback ports, so a port the test binary frees can be taken for tens of ms:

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

`stress.sh <test-binary> <runs> <logdir> <churners> <pool> [binary args]` starts
`<churners>` copies of `churn.py` and then runs the compiled `health_probe` test binary
`<runs>` times. Each run uses libtest's default full parallelism (16 threads on this host)
and is bounded by `timeout 120`. It counts the failing runs. The binary comes from
`cargo test -p wyrd-server --test health_probe --no-run`. Invocation:
`stress.sh <bin> N <logs> 2 1500 [--nocapture]`. The host's ephemeral range is
32768-60999.

| Binary | N | Failing runs | Notes |
|---|---|---|---|
| origin/main `c4644a2` | 50 | **25/50** | |
| origin/main `c4644a2` | 100 | **50/100** | every one of the 11 `reserve_addr` tests failed at least once, including `a_health_bind_failure_revokes_the_registration` (1×). Errors: 79× `ConnectionReset`, 1× `ConnectionRefused`, 1× `Unimplemented`, 1× `Unavailable` |
| patched (first build) | 50 | **0/50** | |
| patched (intermediate) | 100 | **0/100** | 148 retries logged = 100 deterministic (the regression test) + **48 real lost-port races** |
| patched (**final, shipped**) | 100 | **0/100** | 136 retries logged = 100 deterministic + **36 real lost-port races** |

So the fixture really does inject the fault. In the final run the churner stole a probe port
36 times, and every steal was retried without the test seeing it.

### Deterministic regression test (the brief's posture a)

`a_taken_health_port_is_retried_on_a_fresh_address`:

- **Green** with the fix: 14/14 tests pass in the binary.
- **Red** with the fix reverted. I replaced the body of `serve_controllable_trying_first`
  from the witness wait onward with origin/main's single-attempt `return` (spawn and return
  at once, with no wait and no retry), kept the new test, and ran it. It failed exactly as
  CI did:
  ```
  test a_taken_health_port_is_retried_on_a_fresh_address ... FAILED
  panicked at crates/server/tests/health_probe.rs:361:18:   <- line in the reverted variant; +L386 in the shipped file
  Check RPC succeeds (the health service is registered): Status { code: Unimplemented, ... }
  test result: FAILED. 13 passed; 1 failed
  ```
  Then I restored the fixed file and confirmed it byte-identical (`cmp`) to the shipped one.

The test cannot be run against the literal origin/main file, because there the helper takes
the address as a parameter and does not return it. That is why the red leg reverts only the
helper's retry and witness logic. Note on the C4-verify gate: this patch *modifies* an
existing test file and adds none. So `run-verify.sh` takes its fallback path
(`-p wyrd-server`, every test) and runs **green-only** (`engine/scripts/run-verify.sh:404-424`,
`:495-505`). The gate cannot show a red for this slice. The red evidence is the stress table
and the forced revert above.

### Refuting my own test

- **(a) Genuine red?** Yes. With the helper reverted to the single-attempt logic, the new
  test fails with `Unimplemented`, and origin/main's binary fails 50/100 under stress. With
  the fix it is 0/100, and the new test passes.
- **(b) Production path?** Yes. Every test drives the real `DServer::bind` → `with_health_bind`
  → `register` → `DServer::serve` composition. The probe bind that loses the race is the
  production `TcpListener::bind(health_bind)` at `dserver.rs:993`. The retry reacts to that
  production `AddrInUse` (`dserver.rs:997`). The foreign server in the regression test is a
  real `DServer` data plane. `WitnessedStore` only delegates and observes. It replaces no
  production behaviour, and it is the same kind of test double as the existing
  `ControllableStore`.
- **(c) Fixture includes the fault?** Yes. In the regression test the foreign server
  *actually holds* the first port the helper is handed (it is bound before the helper
  runs). In the stress run, the churner really took the port 36 times in the final 100 runs
  (logged retries) and 50/100 runs on the baseline. The fault is injected, not curated out.

## Commit-readiness

- `cargo fmt -p wyrd-server -- --check`: clean.
- `cargo clippy -p wyrd-server --all-targets -- -D warnings`: clean.
- `typos crates/server/tests/health_probe.rs`: clean.
- `gitleaks stdin` over the diff: no leaks. This is the target's pre-commit secret guard.
- New crate roots: none. The file keeps its `#![forbid(unsafe_code)]`.
- Full gate `./engine/xtask.sh ci` (`cargo xtask ci` on the patched worktree, wrapped in
  `timeout 3600`): **exit 0, "xtask ci: all checks passed"**. Its workspace test step ran
  `tests/health_probe.rs` with 14 tests, all ok, including
  `a_taken_health_port_is_retried_on_a_fresh_address`. The only warnings were `cargo deny`
  config notices (`license-not-encountered`, `unknown-advisory`, `advisory-not-detected`).
  Those come from the unchanged deny config and are not failures.

### Self-review against the repo's review rubric

- **Await discipline:** both new awaits on the serve task are bounded at 5 s and fail
  closed (panic). The final `handle.await` / `foreign_handle.await` in the new test follow
  the file's existing teardown pattern.
- **No silent skips or swallowed errors:** only `AddrInUse` is retried. Every other `serve`
  error, a panic in the serve task, and exhausting the 8 attempts all fail the test with
  the cause.
- **Test fidelity:** the production composition is unchanged and exercised. There is no new
  shared mutable global state; each attempt's witness is local.
- **Docs currency:** no port, API, RPC, CLI flag or persisted field changed, so no
  architecture doc is due.
- **Clock:** there is no new correctness-lifecycle clock read. Only tokio test-side bounds
  were added.
