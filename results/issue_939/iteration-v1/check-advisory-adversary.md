# Adversarial review — #939 (validate: the `smoke` scenario)

I re-ran the green leg in a scratch copy of `$PDCA_TARGET`: all 16 legs of
`crates/validate/tests/smoke_loopback.rs` pass. I then added two probe legs of my own (they are
not part of the patch). One breaks a stated invariant in the production code. The other shows
that the suite does not defend the PASS verdict. The other findings come from the frozen
`gate-logs/C5-mutants.log`.

- NEEDS-HUMAN [impl] — **The report says "nothing left" while three keys are still on the gateway.**
  `crates/validate/src/smoke.rs:659-664` (`follow_up`) drops a key from the run's record as soon
  as the follow-up `HEAD` comes back with status 404. It does not check the rest of that answer.
  The matrix judges the same answer and rejects it as `protocol` (`crates/validate/src/matrix.rs:1440`,
  `no_body`). I reproduced this with a relay that fakes the bulk delete (as the (D)
  acknowledged-not-done leg does) and answers each later `HEAD` with
  `HTTP/1.1 404 Not Found` followed by stray bytes after the head. Result: exit 4,
  `fatal: protocol on DeleteObjects: answered 404 with a body`, and then
  `left in place: nothing (every key this run wrote was proved deleted)`
  (`smoke.rs:1031-1034`). Meanwhile `smoke-zz-404/s1/1`, `/4096` and `/65536` are still on the
  gateway, and none is listed. That breaks the brief's (D) rule ("never says nothing was left")
  and the invariant "never reports a result its answers do not prove". T4 flagged the same
  status-only check in `probe_key_absent` (`smoke.rs:597-606`). This is a second instance of
  it, and it actually produces a false report. Fix both the same way: drop a key only when the
  matrix's own follow-up check passes (404, no body). Add this relay case as a leg.

- NEEDS-HUMAN [impl] — **No leg defends the PASS verdict against a run that stopped without
  proof.** No test reaches the sweeps and then ends INCONCLUSIVE. Because of that, the mutants
  at `smoke.rs:861`, `:862` and `:863` (`&&`→`||` in `Ran::verdict`) all survive, and so do
  `why_inconclusive` / `unproved` (`:878-902`). I applied the `:863` mutant, which turns the
  check into "… `|| self.elapsed >= self.duration`". All 16 legs stayed green. My probe leg went
  red: once 1 s has passed, its relay closes the connection on the `HEAD` that follows the
  single `DELETE`. Under the mutant the binary exits **0 (PASS)**, with
  `unproved: DeleteObject`, `DeleteObjects: not exercised`, and four keys left in place. The
  production code correctly exits 3 for this case. Add that leg, or one like it, so a broken
  PASS gate turns the suite red.

- NEEDS-HUMAN [impl] — **Recording of the keys that probes name is never tested.** The mutants
  `probe_key -> None` and `-> Some("xyzzy")` (`smoke.rs:767-781`, used at `:581-584`) survive.
  In (B)(i) (`crates/validate/tests/smoke_loopback.rs:1372-1401`) the relay answers `CopyObject`
  itself, so no copy is written. That leg never checks that `<run-id>/s1/probe-CopyObject` is
  listed as left in place. (A) (`:1176-1207`) never checks the `HEAD`s that prove each probe key
  absent. Concrete case: an endpoint that really implements `CopyObject` writes the copy under
  the run prefix. With the mutant, the FAIL report leaves that key out, which breaks "every key
  the run wrote and did not prove deleted is listed". Add `assert_left_in_place` for the probe
  key to (B)(i), and a 404 `HEAD` of each probe key to (A).

- NEEDS-HUMAN [impl] — **Half of the probe-bucket absence check has no test.** The mutants
  that delete the `400` arm or flip `code == "InvalidBucketName"` to `!=`
  (`smoke.rs:397`, `:403`) survive. The flipped mutant treats any `400` *except*
  `InvalidBucketName` (for example `400 InvalidArgument` or `400 AuthorizationHeaderMalformed`)
  as proof that no such bucket exists, and then goes on to send `CreateBucket`/`DeleteBucket`.
  The only leg here (`smoke_loopback.rs:1722-1756`) answers the listing with `200`. Add
  negative legs: `400` with another code, and `404 NoSuchKey`, must each end INCONCLUSIVE with
  no write. Add one positive leg: `400 InvalidBucketName` lets the run continue.

- **Where the gate evidence is weaker than it reads (not a refutation).** `check-gates.json`
  C4-verify says "red without the fix, green with it (16 test(s) ran red)". Every red in
  `gate-logs/C4-verify.log` is the base binary exiting 3 (or refusing `--server-version`)
  before it sends any request. That shows the feature was missing. It does not show that each
  leg catches the defect it is named for; the surviving mutants above show where legs do not.
  C4-diff-cov measured nothing because the bundle is built on the integration line, not
  `origin/main`, which the brief's *Ordering note* expects. That is an artifact of the base
  branch, not evidence against the fix.

- **Overlap with T4 (already blocking, not re-filed).** T4 already covers memory growth across
  sweeps (`smoke.rs:674-680`), the unbounded GET buffer (`smoke/observe.rs:155`), the
  status-only check in `probe_key_absent`, and follow-up `HEAD`s sent before the bulk delete is
  judged (`smoke.rs:648`). `delete_one` (`smoke.rs:631-640`) does the same thing: it sends its
  `HEAD` before it judges the `DELETE` answer. The docs paragraph says "the first … fatal
  class stops the run with no further request", which `delete_one` does not do. The extra
  request is a read, so nothing is deleted or overwritten. Fix it together with T4's `:648`
  finding.

- **What I tried and could not break:**
  - The bucket probes always use the forbidden `~` name, never `--bucket`, and the run checks
    the name is absent before any write (`smoke.rs:116-126`, `:283-288`, `:371-414`).
  - The occupied-prefix guard refuses on any entry or on "more follow" (`:242-274`).
  - Both malformed ETags (`*` and unquoted) are refused before they could be sent back.
  - The version source works: header, flag wins, and unknown builds are refused.
  - `--duration` parsing: units are right, zero is refused, and overflow is caught by
    `checked_mul` (`crates/validate/src/args.rs:315-338`).
  - `--workers` and `--scenario` are refused before any connection.
  - After a flipped byte the run stops and keeps the objects in place.
  - Cleanup deletes only keys from the run's own record, never from a listing.
  - `cli_surface.rs` is unchanged and CI is green.

<!-- pdca:leaf-complete -->
