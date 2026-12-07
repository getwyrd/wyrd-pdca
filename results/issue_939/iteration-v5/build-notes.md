# build-notes — #939 smoke scenario, iteration 5 (carry-forward from iteration 4, item 2 only)

Base: `pdca-integration/main-rdfeb36496b2d`, tip `60e5d2c9e152a432a68690ac1e7e8bb1a2644904`
(the worktree's HEAD; `stack-base-tip` agrees). The iteration-4 patch was applied to that base
first and this iteration changes only what the carry-forward names. Every `path:line` below is
on the worktree with the patch applied.

## What the carry-forward asked, and what changed

Sign-off item (iteration 4): the prefix-guard `ListObjectsV2` treated every non-200 as fatal
`protocol` (exit 4), so a wrong secret, an unknown access key (403) or a missing `--bucket`
(404) read as a server FAIL, against `EXIT_FAIL`'s own doc and the docs paragraph, which put
bad arguments/credentials under exit 2. Fix narrowly: a guard-listing 4xx `<Error>` whose code
is `AccessDenied`, `InvalidAccessKeyId`, `SignatureDoesNotMatch`, `NoSuchBucket` or
`PermanentRedirect` is refused (exit 2) naming the likely cause, before any write; 201/203, 5xx
and every other non-200 stay FAIL `protocol`; no auth-vector handling (#745).

Production (`crates/validate/src/smoke.rs`):

- `smoke.rs:279-294` — in `go`, right after the guard listing's answer is in hand and **before**
  the release is selected from the `Server` header: if the answer is `Err(NoResult::Answered)`
  and `misconfiguration` names a cause, the run ends `Report::refused` (→ `EXIT_USAGE`, 2,
  `smoke.rs:1100`, `:1213-1216`) with "the listing of the run prefix `<prefix>` before any
  write answered HTTP `<status>`, … an S3 error, code `<Code>` …: `<cause>`. The run wrote
  nothing". The report still prints `server-version = … (from Server header)` when the 403/404
  carries one (`given.or_else(|| from_server_header(head).ok())`, `:285`).
- `smoke.rs:437-487` — `misconfiguration(answer, config) -> Option<String>`: matches only a
  typed `Outcome::Error { code: ErrorCode::Code(_) }` (`:447-453`); the status must be 4xx, or
  301 together with `PermanentRedirect` (`:454-459`); the five codes map to a likely cause that
  names the access key id and the environment variable to check (`CredentialSource::id_var` /
  `secret_var`, `access_keys.rs:32-45`), or `--bucket` / `--endpoint` / `--region`
  (`:463-485`). Every other code returns `None` and the row judges the answer as before.
  The secret is never formatted; the credential leg asserts it is absent from the output.
- `smoke.rs:77` — `Answer` added to the `crate::s3` import (exported at `s3.rs:87`).
- `smoke.rs:14-20` (module doc) and `:1100-1101` (`End::Refused`) state the new refusal.
- `crates/validate/src/lib.rs:53-58` — `EXIT_USAGE`'s doc names the five codes.
- `docs/design/architecture/05-building-block-view.md:307` (the #939 paragraph; two sentences):
  the ownership-rules sentence now says such an answer refuses the run as a bad argument would,
  exit 2, and every other non-200, a 4xx under any other code included, is FAIL; the exit-status
  list says "credentials missing or refused by the endpoint, a `--bucket` it does not hold or
  serves elsewhere". Line 305 (the pre-existing `validate` paragraph) is untouched.

Test (`crates/validate/tests/smoke_loopback.rs`, the brief's named file):

- `:394-410` — `CREDENTIALS`, `run_as(args, (id, secret))`, and `run_watched` takes the pair
  (its one other caller, the memory leg, passes `CREDENTIALS`, `:3102`).
- `:2272-2276` — `prefix_guard_of(request, bucket)`; `prefix_guard` is the `BUCKET` case.
- `:2329-2350` — `assert_only_the_guard`: the guard listing is exchange 0 and the last
  exchange (`assert_last`), answered by the named party with the named status and `<Code>`,
  and `relay.mutating()` is empty.
- `:2353` `d_credentials_the_gateway_refuses_are_a_usage_error_after_the_guard_listing_alone`
  — **real binary, real gateway, real SigV4**: the gateway verifies the signature before it
  reads anything (`crates/gateway-s3/src/lib.rs:1908`), so a wrong secret answers 403
  `SignatureDoesNotMatch` and an unknown id 403 `InvalidAccessKeyId` (`sigv4.rs:139-143`).
  Each: exit 2; the output names the code, the access key id, the variable
  (`AWS_SECRET_ACCESS_KEY` / `AWS_ACCESS_KEY_ID`), "The run wrote nothing", the release from
  the 403's `Server` header; the secret is not in the output; the guard listing is the only
  request and the gateway answered it; nothing under `<run-id>/`; every planted key outside
  the run byte-identical.
- `:2417` `d_a_bucket_the_gateway_does_not_hold_is_a_usage_error_after_the_guard_listing_alone`
  — `--bucket validate-no-such-bucket`, the gateway's 404 `NoSuchBucket`
  (`gateway-s3/src/lib.rs:1131-1138`): exit 2 naming `--bucket` and the name; the guard
  listing the only request; the bucket still has no record; planted keys unchanged.
- `:2457` `d_only_an_error_that_puts_the_invocation_at_fault_refuses_the_guard_listing` —
  the relay answers the guard listing itself (`Server` header kept so a release selects):
  `403 AccessDenied` → 2; `301 PermanentRedirect` → 2; `403 RequestTimeTooSkewed` → 4
  `protocol`; `500 AccessDenied` → 4 (status outside the range); `301 AccessDenied` → 4 (301
  only for `PermanentRedirect`). Each: the guard listing the only request, answered by the
  relay, nothing written.
- The existing 201-guard leg (`:2279`) is unchanged and green.
- `:45-50` — the module doc's (D) bullet.

## Decisions, and what was ruled out

- **Refuse before selecting the release, not after.** The sign-off text only requires exit 2;
  the order is mine. Placing the check after `from_server_header` would turn a 403 from an
  endpoint whose proxy strips `Server` into INCONCLUSIVE "pass `--server-version`", which is
  the wrong diagnosis for a wrong secret. Reading the refusal first costs one `if let` on a
  value already in hand (`:283`) and keeps the echo of the release when it is there.
- **`PermanentRedirect` at 301 as well as at a 4xx.** The sign-off says "4xx `<Error>` whose
  code is … `PermanentRedirect`"; S3 sends that code at 301. Matching only 4xx would let the
  real redirect fall through to FAIL `protocol`, the defect the item is about. The extension is
  one `&&` (`:456`) and is pinned by the table (`301 PermanentRedirect` → 2, `301 AccessDenied`
  → 4). ⚑ Human: if you want the literal 4xx-only reading, drop `redirect` at `:456-457` and
  the two 301 rows of the table at `:2467`, `:2470`.
- **Exactly the five codes.** `RequestTimeTooSkewed` and `AuthorizationHeaderMalformed` are
  also things an operator can cause, but the item says "do not add auth-vector handling (#745
  stays out of scope)" and "fix narrowly", so a 403 under either stays FAIL `protocol` (the
  table pins `RequestTimeTooSkewed`). Worth a #745 note.
- **Ruled out: handling it in the matrix** (`matrix.rs` / `capability_matrix.rs`): out of scope
  by every carry-forward, and the matrix has no notion of an invocation at fault.
- **Ruled out: a separate unauthenticated pre-flight** (a `HeadBucket` before the guard
  listing): one more request before any write, a second place to read `Server`, and the
  guard listing already carries the same 403/404; the net change would be about +40 lines in
  `go` plus a new relay-visible request every existing leg's `position(...)` counts would have
  to skip. The guard listing's own answer is enough.

## Demonstrated reds

- **Full red→green through the project's runner** (`engine/scripts/run-verify.sh`, the
  C4-verify gate, `PDCA_BUNDLE=results/issue_939`
  `PDCA_VERIFY_BASE=pdca-integration/main-rdfeb36496b2d`): `GREEN — cargo test -p
  wyrd-validate --test smoke_loopback (fix applied)` 38 passed; `RED — … (production reverted,
  test kept)` 0 passed, 38 failed, by assertion (the base binary exits 3, so every exit-0,
  exit-2 and exit-4 assertion fails); `PASS — red without the fix, green with it (38 test(s)
  ran red)`. Log: `$PDCA_SCRATCH/run-verify.log` (harness scratch, reclaimed by the harness).
- **Red 14 (this iteration's defect, the iteration-4 behaviour):** `misconfiguration` stubbed
  to return `None` for every answer → the three new legs fail with `left: Some(4) right:
  Some(2)` ("(D) wrong-secret: credentials the gateway refuses: exit status", "(D) the guard
  listing answered 403 Forbidden AccessDenied", "(D) a --bucket the gateway does not hold");
  the 201-guard leg stays green. Restored (and `touch`ed: a `mv` of the backup kept an older
  mtime and cargo reused the stubbed build until it was rebuilt), all four green again.
- **Reds (1)–(13) of the brief** were demonstrated on the iteration-4 attempt whose code this
  iteration carries forward unchanged outside `go`'s guard block and the new function; they are
  recorded in `iteration-v4/build-notes.md` and were not re-run here (no production path they
  cover changed; the full-file red above covers every leg wholesale).

## Refuting my own test

- **(a) Genuine red?** Yes, twice: with production reverted, all 38 legs fail by assertion
  (run-verify above); with only the refusal removed, the three new legs fail on the exit
  status, 4 against 2 (red 14 above).
- **(b) Production path?** Yes: every leg runs `env!("CARGO_BIN_EXE_wyrd-validate")` against
  the in-process Wyrd gateway (`S3Gateway` + `Gateway` + redb + `FsChunkStore`). The credential
  and bucket legs take the gateway's own 403/404 (its SigV4 check and its `NoSuchBucket`
  path) through a free relay that only records; only the code-table leg has the relay answer,
  and it says so in its assertions (`By::Relay`).
- **(c) Fixture includes the fault?** Yes: the wrong secret and the unknown id are sent on the
  wire and refused by the gateway's verifier, not pre-empted; the missing bucket is a name the
  gateway has no record for; the planted objects and both buckets are read back and compared
  afterwards, and `relay.mutating()` must be empty.

## Commit-readiness

- `cargo fmt -p wyrd-validate -- --check`: clean. `cargo clippy -p wyrd-validate --all-targets
  -- -D warnings`: clean (one `nonminimal_bool` from the first draft, rewritten at `:455-457`).
  `typos` over the five touched files: clean. The repo configures no commit hooks
  (`core.hooksPath` unset, no `.githooks`/pre-commit); the formatter and linters above are what
  `cargo xtask ci` runs. `cargo test -p wyrd-validate`: every target green, `cli_surface.rs`
  unmodified (21 passed), `smoke_loopback.rs` 38 passed.
- Not run here: the whole-tree `cargo xtask ci` (C4-ci runs it); the DST/conformance parts of
  it do not touch `crates/validate`.
- Two items for the human are flagged ⚑ above (the 301 reading; the #745 note). None of the
  brief's stop conditions arose: (A) passes on this base, no `unexpected-support` from the
  multipart rows, no other fatal class for the ranged-GET flip.

## Housekeeping

- `git add -N` was used on the three untracked files to produce `patch.diff`; the worktree's
  index carries those intent-to-add entries, nothing else.
- Scratch: only `$PDCA_SCRATCH/run-verify.log`, inside the harness's scratch root. No file was
  created outside the worktree, the bundle and that root; the `.keep` backup used for red 14
  was moved back over the original.
- The bundle's test copy is at both `results/issue_939/smoke_loopback.rs` (where earlier
  iterations put it) and `results/issue_939/crates/validate/tests/smoke_loopback.rs`; both are
  byte-identical to the worktree file.
