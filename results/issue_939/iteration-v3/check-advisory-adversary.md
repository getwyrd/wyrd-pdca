# Adversarial review — #939 `smoke` (iteration 3)

Inputs: `patch.diff`, `brief.md`, `check-gates.json`, `gate-logs/`. Grounded on `$PDCA_TARGET`
(patch applied). I re-ran two attacks for real: I copied the target into a scratch dir and added
two relay legs to a copy of `smoke_loopback.rs`, using its own `Relay`, gateway fixture and
`smoke()` helper. Each leg drives the real `wyrd-validate` binary. Both of the T4 review's
blocking findings reproduce. I found no way to make the run write, overwrite or delete anything
outside `<run-id>/` or outside the test's buckets.

## Refutations that landed

- NEEDS-HUMAN [impl] — `crates/validate/src/smoke/observe.rs:253`, `:261-273`, with
  `crates/validate/src/smoke.rs:518-539`: **proven listing corruption is lost to a later page's
  failure, so FAIL turns into INCONCLUSIVE.** The iteration-2 sign-off item (1)
  (`brief.md:309`) asked to "keep earlier fatal evidence when a later page fails". The patch
  keeps a page's *status*, but not the *entries* of earlier pages. `Pages::add` follows a 200
  page's token without comparing its entries with `expected` (`:267`). On a later page's
  `Err(cause)` it returns `no_result(cause)` and throws away `self.entries` (`:253`). The
  100-page cap does the same (`:268-273`). **Reproduced:** page 1 of the sweep's
  `ListObjectsV2` is answered 200 with `<IsTruncated>true</IsTruncated>`, a token, and one
  `<Contents>` for `adv-foreign-then-cut/aa-not-written-by-this-run` (size 3), a key the run
  never wrote. Page 2 is cut after 18 of 1000 bytes. Result: `exit=Some(3)`, 2 listing
  requests sent, `smoke INCONCLUSIVE — ListObjectsV2 not proved: the listing was cut off …`.
  No `oracle` is reported for the foreign key that page 1 already proved. The v1 listing goes
  through the same `Pages`, and so does an endless series of empty 200 pages after page 1
  (99 more requests, then INCONCLUSIVE). Fix without touching `matrix.rs`: give `Pages` the
  `expected` list. Once the entries so far contain a key that is not expected, a duplicate, or
  a wrong size, stop paging and hand the matrix those entries as the listing (its `listing()`
  check then reports `oracle`). Do the same on a later `Err`.
- NEEDS-HUMAN [impl] — `crates/validate/src/smoke.rs:257-258` (also `:292`, `:35`): **the
  occupied-prefix guard accepts any 2xx, and the run can then PASS.**
  `list_objects_v2_page` returns `Ok` for any 2xx that holds a listing. The guard looks only at
  `entries.first()` and `more`, never at the status, and then picks the profile from that
  page's `Server` header (`:292`). **Reproduced:** the relay forwards the guard listing
  (`max-keys=1`, `--bucket`) with its status rewritten to `201 Created` and passes everything
  else through. Result: `exit=Some(0)`, 65 mutating requests, `smoke PASS — every row proved
  over 5 sweeps in 1.015 s`. The `ListObjectsV2` row defines 200, and the module doc claims
  "Every answer is judged before the next request is sent" (`smoke.rs:35`; the docs paragraph
  makes the same claim). This answer was never judged. It does not break ownership: the
  listing was empty and the writes stayed under the prefix. But it is a PASS that the run's
  own answers contradict. Fix: stop the run unless the guard page's status is 200. The
  simplest form is to classify it as a `ListObjectsV2` exercise and stop on `Fatal`. The
  absence check (`smoke.rs:387-395`) already refuses every 2xx, so that path is fine.

## Attempted, could not refute

- **Ownership (§15).** I traced every mutating request:
  - Keys are recorded before the request that could create them (`smoke.rs:548`, `:637`).
  - A key is forgotten only on a `HEAD` 404 with no body (`smoke.rs:657-661`, `:719-722`).
  - Deletes name only recorded keys (`smoke.rs:503-510`).
  - Bucket probes name only the `~` name (`smoke.rs:919-924`), after the absence check.

  `absence()` (`smoke.rs:830-866`) agrees with `matrix.rs:1413-1447` (`follow_up`) on every
  body/status pair the client can produce. I found no input that makes the run forget a key it
  has not proved absent, or touch a key outside `<run-id>/`.
- **Stop at first fatal / preserve.**
  - A fatal delete answer gets no follow-up (`smoke.rs:711-714`).
  - Follow-ups stop at the first key not proved absent (`:724-726`).
  - Integrity stops the run before the next request (`judge` → `?`).

  The tests check the stopping point from the relay's own record (`assert_last`,
  `assert_stopped_and_preserved`, `smoke_loopback.rs:1226-1318`).
- **Evidence.** `smoke_loopback.rs:396` drives `env!("CARGO_BIN_EXE_wyrd-validate")`. The exit
  codes are local constants (`:110-113`), so the red leg compiles. (A) checks each wire form
  against the relay's record and the gateway's own answers (`:1390-1508`), not against the
  summary. C4-verify's 29 reds are all "the base exits 3". That proves the file is not vacuous
  against the base, but not which leg guards which defect. The brief puts that in
  `build-notes.md`'s list of demonstrated reds, which was withheld from me.
- **C5 survivors (14).** All are equivalent mutants or cannot be reached through the real
  client:
  - `smoke.rs:852-853`, `:870-872`: a HEAD's stray bytes arrive as `Body::Unreadable`, never
    `Bytes` or `Cut`. `d_a_probe_key_head_answered_a_malformed_404_is_protocol` confirms the
    `Unreadable` arm.
  - `smoke.rs:1032`: the sweep loop only ends at `elapsed >= duration`, or on a stop that has
    already set a fatal, a halt or an unproved row.
  - `smoke.rs:878`: needs an `ETag` equal to `OTHER_TAG`.
  - `observe.rs:41`: `Body::Empty` and `Bytes([])` are read the same everywhere.
  - `s3.rs:704`: the interceptor's name only.

  I would not route any of these back to Do.
- **Arguments.** `args.rs:195-219` checks the duration's units, overflow (`checked_mul`), zero,
  sign and multi-byte last characters. `--workers` refuses `+` and zero. `--server-version` is
  checked by the matrix's grammar before any connection. The `--bucket` equal to the probe
  name exits 2 with no connection (`smoke.rs:132-141`).

## Notes (not refutations)

- `crates/validate/tests/smoke_loopback.rs:2608-2632`: how strong the memory leg is depends on
  the sweep rate. It needs more than about 10 sweeps between its two samples (4 MiB threshold,
  about 0.4 MiB a sweep, 4.5 s window), so at least about 2.2 sweeps/s. Nothing asserts the
  sweep count in that window. I measured about 5 sweeps/s with two tests running at once. On a
  loaded runner, a build that keeps every sweep could pass this leg. One fix is to assert a
  minimum number of sweeps, or growth per sweep. Low priority.
- C4-diff-cov's red ("patch.diff does not apply on origin/main") comes from the setup, not the
  patch: the brief's base is the integration line, not `main` (`brief.md:164-171`). It is not
  evidence against the patch.

<!-- pdca:leaf-complete -->
