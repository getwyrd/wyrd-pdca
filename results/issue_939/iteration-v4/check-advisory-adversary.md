# Adversarial review — #939 smoke scenario (iteration 4)

**Bottom line:** I could not break either iteration-3 fix (the prefix-guard status check, and paging that stops at the first page that already disagrees) or the ownership invariant. I did find one new false FAIL that the guard check introduced: operator misconfiguration (wrong credentials, a missing `--bucket`) now exits 4 and blames the server, while the new docs say exit 2.

**Evidence re-run.** I re-ran the green half in a scratch copy of `$PDCA_TARGET`: `smoke_loopback` 35/35 and `cli_surface` 21/21 pass, with `cli_surface` unmodified. The red half comes from `gate-logs/C4-verify.log`: all 35 legs fail on an assertion (exit 3 where 0 or 4 is expected, with the base binary's "no scenario drives the S3 client yet" message), not on a compile error. The red is real but coarse. The base binary exits 3 on every leg, so the red alone does not show that each iteration-3 leg would catch a regression of its own fix. The C5 mutant run (deliberately broken copies of the code, run against the tests) covers that gap: the mutants of `Pages::add`, `disagrees` and the guard's `Fatal` arm are all caught.

## Findings

- NEEDS-HUMAN [human] — **Misconfiguration is reported as a server `protocol` FAIL (exit 4), and the new docs say exit 2.** `crates/validate/src/smoke.rs:289-306` now judges the prefix-guard listing by the `ListObjectsV2` row, so any non-200 status there is fatal `protocol`. I reproduced this with the real binary against the in-process gateway, using the test's relay:
  - a wrong `AWS_SECRET_ACCESS_KEY` → exit 4, `fatal: protocol on ListObjectsV2: the listing of the run prefix before any write: answered 403; the row defines 200`;
  - an unknown access key id → the same, 403;
  - `--bucket no-such-bucket` → exit 4, `... answered 404; the row defines 200`.

  In each case the gateway gave the correct S3 answer for the request. That answer proves an operator mistake, not a server defect. So this breaks the brief's invariant ("never reports a result its answers do not prove") and `EXIT_FAIL`'s own doc, "a run whose answers proved a failure" (`crates/validate/src/lib.rs:64-67`). The new docs paragraph (`docs/design/architecture/05-building-block-view.md:307`) lists "bad arguments or credentials" under exit 2, and the binary does not do that.

  Per the iteration-3 carry-forward, the guard's status was not judged before this round, so this behaviour comes from that fix. The builder followed the sign-off's literal words ("a 201 (or any non-200) there is FAIL `protocol`"). A human needs to decide whether "any non-200" was meant to cover 403, 404 and 301 (auth, missing bucket, wrong region). The options:
  - keep FAIL and correct the docs' exit-2 wording; or
  - narrowly carve out a guard 4xx `<Error>` whose code is `AccessDenied`, `InvalidAccessKeyId`, `SignatureDoesNotMatch`, `NoSuchBucket` or `PermanentRedirect` as refused (exit 2) or INCONCLUSIVE, keeping 201/203 and 5xx as FAIL. Auth vectors are #745 and out of scope, which favours the narrow carve-out or the docs fix over new auth handling.

  Either way, add a leg. None of the 35 legs checks the exit status for misconfiguration, which is why the gap between docs and behaviour went unnoticed.

- Note (not blocking, no rebuild asked): **after `CreateBucket` is answered 2xx, the FAIL report never names the probe bucket the endpoint may now hold.** `smoke.rs:962-964` sends the probe, and the report at `smoke.rs:1223-1236` lists keys only. I reproduced it: the run printed `fatal: unexpected-support on CreateBucket` and ten "left in place" keys, and nothing after the echo names `wyrd-validate~probe~8d2aca9422d7d124`. Safety still holds: a rerun with the same `--run-id` stops INCONCLUSIVE at the absence check. The brief also asks for keys only. So this is only about report clarity: one line naming the probe bucket as possibly created would tell the operator why the next run stops.

## Refutation attempts that failed

- **Fix (1), guard listing.** A 201 guard is FAIL, and the guard is the run's first and last request (`crates/validate/tests/smoke_loopback.rs:2260-2308`; logic at `smoke.rs:289-306`). A guard whose body is cut, or that has no listing, still writes nothing (`smoke.rs:307-310`). The guard is given its own entries as `expected`, so a correct 200 can never turn into a false `oracle`. An empty listing is only unsettled, so the run goes on (`crates/validate/src/matrix.rs:1121-1129`).
- **Fix (2), paging.** I tried each of these against the code:
  - an unexpected key;
  - a wrong size;
  - the same key twice on one page;
  - the same key on two pages;
  - a v1 `NextMarker` that points backwards (it re-lists earlier keys, so it shows up as a duplicate);
  - a later page that is cut off or errors.

  `disagrees` (`crates/validate/src/smoke/observe.rs:308-322`) counts each expected entry, the same rule as the matrix's `listing` (`matrix.rs:1342-1355`). It runs before any continuation request (`observe.rs:280`). A later page that fails loses only entries already shown to agree. No case asked for another page after one that disagreed.
- **Ownership.** Delete targets come only from `written` (`smoke.rs:538-545`). A key leaves the record only on `Absence::Proved` (`smoke.rs:694-698`, `:756-759`), and for requested keys that check matches the matrix's `follow_up` step for step (`matrix.rs:1413-1446`). I could not get a key dropped without a clean 404.
- **The 14 surviving mutants** (`gate-logs/C5-mutants.log`). I checked each one; none hides a false PASS or a lost key:
  - The `absence()` guards (`smoke.rs:895-896`) and `arrived_none` (`:913-915`) are dead code for a HEAD: the client never yields `Body::Bytes` or `Body::Cut` for a HEAD answer, and the malformed-404 legs reach `Body::Unreadable`.
  - `Ran::shortfall`'s `<` (`:1078`) is only reachable on paths that are already fatal, unproved or halted.
  - `observe.rs:43` swaps `Empty` for an empty `Bytes`, which every matrix check treats the same.
  - `other_tag` (`smoke.rs:921`) and `HeadSeen::name` (`crates/validate/src/s3.rs:704`) are cosmetic.
- **The C4 diff-coverage red** comes from the patch's base: it sits on the integration line named in the brief's ordering note, not on `origin/main`. It says nothing against the fix.

<!-- pdca:leaf-complete -->
