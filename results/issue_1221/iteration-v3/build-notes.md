# Build notes — #1221 s3: CreateBucket and HeadBucket (511.1), iteration 3

Base: worktree `pdca-integration/main-r3814915cfd73` @ `66b3c83` (origin/main `6a34d54` +
`d84339d`), the same base as iterations 1 and 2. Every `path:line` below is on the patched tree
of that base.

This iteration starts from iteration 2's patch (`iteration-v2/patch.diff`, applied unchanged)
and fixes the two blocking findings of the iteration-2 carry-forward. The design of iterations 1
and 2 stands (the record, the seam, the `require_absent` commit, the S3 projection in
`bucket.rs`, the validator migration); their notes (`iteration-v1/build-notes.md`,
`iteration-v2/build-notes.md`) still describe those parts. Only the deltas are below, then the
refute-your-own-test answers for the whole test file.

## Carry-forward findings — what changed for each

1. **`photos-an` was created (reserved `-an` suffix).** The gateway's naming rule now refuses a
   name ending in `-an`, S3's suffix for account-regional-namespace buckets.
   - The reserved lists moved out of the expression into two named constants with a doc line
     per entry: `RESERVED_PREFIXES` (`crates/gateway-s3/src/bucket.rs:78`) and
     `RESERVED_SUFFIXES` (`bucket.rs:85-92`, `-an` at `:91`), used at `bucket.rs:68-73`.
   - The `InvalidBucketName` message now names the reserved prefixes and suffixes as a reason
     (`bucket.rs:227-231`).
   - The test-side copy of the rules is kept in line, as the brief asks:
     `crates/validate/tests/smoke_loopback.rs:1385-1394` adds `-an` (`:1391`). Its two callers
     (`:1879`, `:3762`) check that smoke's probe-bucket names are forbidden. Those names hold a
     `~` (`PROBE_BUCKET_STEM`, `crates/validate/src/smoke.rs:139`), so they are forbidden either way and neither
     caller's result changes. No name in `s3_client_smoke_verbs.rs`'s tables ends in `-an`
     (checked: `FORBIDDEN_BUCKET`, `MORE_FORBIDDEN_BUCKETS`, `OUTPOSTS_ALIAS` ends `--op-s3`),
     so `S3_ALLOWED_BUCKETS` is unchanged.
   - Unit test `naming_rules_allow_and_refuse_as_s3_does` (`bucket.rs:342`) now refuses every
     reserved prefix and suffix, `photos-an` included, and allows `japan`, `photos-and`,
     `photos-an1` and `an-photos`, so the rule is a suffix match, not a substring match.
   - Leg (D) (`crates/server/tests/s3_bucket_create_head.rs:965`) sends every reserved prefix
     and suffix, `photos-an` included (`:987`), over HTTP → `400 InvalidBucketName`, and asserts no
     `bucket:` record. A positive control follows (`:996`): `PUT /photos-and` → `200` and its record.
   - Docs: `docs/design/architecture/06-runtime-view.md` (the CreateBucket paragraph) says a
     reserved suffix such as `-an` is `InvalidBucketName`.
   - I could not reach AWS's naming-rules page from here. I took the `-an` rule from the review
     finding, which cites that page, and from the carry-forward. If AWS's list differs, the
     constant is the one place to change.

2. **No test drove the create commit's error path** (`bucket.rs:290` on iteration 2, now
   `bucket.rs:308`; `crates/server/src/lib.rs:841`). New leg
   `c_a_create_or_head_the_store_cannot_settle_is_an_internal_error` (test `:898`). The test's
   store wrapper `Held` gains a `Fault` setting (test `:83-98`, a field of `Hold` at `:101-104`, applied in `get`
   at `:177-179` and in `commit` at `:227-235`). The error is the seam's own `wyrd_traits::CommitUnknownResult`
   (`crates/traits/src/lib.rs:231`, public on the base), built by `unknown_result` (test `:241`).
   Three cases, each on a fresh store:
   - **Commit not applied, outcome unknown** → `PUT /photos` is exactly `500 InternalError`; no
     record; `HEAD /photos` → `404`, `content-length: 0`.
   - **Commit applied, outcome still unknown** (a real backend whose commit landed after its
     RPC timed out) → `PUT /photos` is still exactly `500 InternalError`, never `200`; the
     record is there and decodes to `photos`; `HEAD` → `200`, `content-length: 0`; a second
     `PUT` → `409 BucketAlreadyOwnedByYou`.
   - **The bucket read fails** → `PUT /photos` is `500 InternalError` and commits nothing;
     `HEAD /photos` → `500` (HEAD has no body, so the status is all there is to check). This
     also covers `head_bucket`'s error arm (`bucket.rs:333`), which diff-coverage listed as
     missed on iteration 2.
   - Docs: the same runtime-view paragraph now says an unknown commit outcome is
     `500 InternalError`, never `200` or `409`.

   No production change was needed: `create_container` already returns the commit's error with
   `?` (`crates/server/src/lib.rs:841`) and `create_bucket` already answers it through
   `gateway_error_response` (`bucket.rs:308`), which classifies `CommitUnknownResult` as
   `500 InternalError` (`classify`, `crates/gateway-s3/src/error.rs:218-232`). The finding was that nothing
   held that in place; the mutations below show the new leg does.

## Not addressed — held for the human (deferred-findings.json)

These are in `deferred-findings.json` and the carry-forward marks them "not build work":

- ACL / grant / ownership headers (`x-amz-acl`, `x-amz-grant-*`, `x-amz-object-ownership`) are
  still accepted and ignored. Two of iteration 2's four T4 blockers were this. The brief puts
  these headers out of scope ("ACL / policy / ownership headers beyond refusing object lock")
  and names no tracking issue, so a human has to choose: refuse them `501`, or decline with an
  issue number. Refusing them is not a free choice: some clients send `x-amz-acl: private` or
  `x-amz-object-ownership: BucketOwnerEnforced` (S3's own default) on every create, so a blanket
  refusal would break `mb` for them. I did not pick for the human. T4 may raise it again.
- An omitted `LocationConstraint` still creates on any configured region (C1 Spec).
- The smoke tool's post-refused-CreateBucket listing check is unreachable on the shipped
  profile (deferred finding 3). Unchanged.

## Validate tests migrated or retired

Unchanged from iteration 1 (see `iteration-v1/build-notes.md`). Retired
`d_create_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name` and
`d_a_probe_bucket_not_proved_absent_after_its_refused_create_fails_and_is_left_in_place`
(`crates/validate/tests/smoke_loopback.rs`). Migrated `capability_matrix.rs`
(`pre_0_1_declares_exactly_todays_rows` and nine no-body-row tests now judged against the
test-local `CHECKED` profile), `s3_client_smoke_verbs.rs` (probe table → `InvalidBucketName` /
`200`; the two S3-allowed names in `MORE_FORBIDDEN_BUCKETS` expected `200` then `409`), and
`crates/validate/src/smoke/sim.rs` (exact faulted-kind set). Rows at
`crates/validate/src/matrix.rs:333`, `:340` → `Row::not_checked(…, 735, …)`. This iteration
adds only the `-an` entry to `smoke_loopback.rs`'s `s3_allows_bucket_name` (item 1).

## Test — `crates/server/tests/s3_bucket_create_head.rs` (12 tests)

Legs (A)–(H) from the brief, plus the (E)/(F) tests from iteration 2 and the new (C) error leg.
It imports only base symbols (`wyrd_traits::CommitUnknownResult` is new to the import list and
is public on the base), so the red leg fails by assertion, never by a build error.

**RED → GREEN** through the project's runner (`engine/scripts/run-verify.sh`,
`PDCA_BUNDLE=results/issue_1221`, `PDCA_VERIFY_BASE=origin/pdca-integration/main-r3814915cfd73`
→ `66b3c83`, on this patch.diff):

- GREEN: 12 passed, 0 failed.
- RED (production reverted, test kept): 12 ran, 12 failed, 0 passed, every one by assertion —
  e.g. `left: (400, Some("InvalidRequest"))`, `right: (200, None)` — the base's catch-all answer
  `expected a bucket-scoped object path /{bucket}/{key}`.
- Verdict: `run-verify.sh: PASS — red without the fix, green with it (12 test(s) ran red).`
- Base commit for the red leg: `66b3c83`.

## Mutation checks (each piece broken alone, the file re-run, then restored)

Run with `timeout 1200 cargo test -p wyrd-server --test s3_bucket_create_head` in the worktree.
Each file was restored from a copy and checked byte-identical (`cmp`) afterwards.

| Mutation | Leg that went red | What it showed |
|---|---|---|
| `-an` removed from `RESERVED_SUFFIXES` (`bucket.rs:91`) | (D) | `PUT /photos-an`: `left: (200, None)`, `right: (400, Some("InvalidBucketName"))` |
| commit `Err` answered `AlreadyExists` (`lib.rs:841`) | new (C) error leg | `left: (409, Some("BucketAlreadyOwnedByYou"))`, `right: (500, Some("InternalError"))` |
| commit `Err` answered `Created` (`lib.rs:841`) | new (C) error leg | `left: (200, None)`, `right: (500, Some("InternalError"))` |
| `create_bucket`'s `Err` arm answers `409 BucketAlreadyOwnedByYou` (`bucket.rs:308`) | new (C) error leg | `left: (409, …)`, `right: (500, Some("InternalError"))` |
| `head_container` treats a read error as absent (`lib.rs:850-856`) | new (C) error leg | `HEAD`: `left: 404`, `right: 500` |
| `require_absent` dropped from the create batch (`lib.rs:838-840`) — the brief's required negation | (C) forced overlap | `left: [(200, None), (200, None)]`, `right: [(200, None), (409, Some("BucketAlreadyOwnedByYou"))]` |

In every case the other 11 tests stayed green. The patch ships with every piece restored
(the `require_absent` negation is not in it). Iteration 2's ten mutations (EU alias, query
allowlist, `Tags`, payload-mode arms, digest check, body cap, torn-read check, control-character
echo) are not re-run here; this iteration does not touch those paths.

## Refute-your-own-test

- **(a) Genuine red?** Yes. `run-verify.sh` reverted the production change and kept the test:
  12 ran, 12 failed by assertion. Beyond the base, each mutation in the table turns its leg red,
  including the brief's required one (drop `require_absent` → (C) red) and the two this
  iteration's findings are about (`-an` → (D) red; commit error mapped to `409` or `200` →
  the new error leg red).
- **(b) Production path?** Yes. Every request goes over TCP into the real `serve_s3` →
  `S3Gateway` dispatch → `bucket::create_bucket` / `head_bucket` → the real
  `Gateway::create_container` / `head_container` → redb. The naming rule is the gateway's own
  `s3_allows_bucket_name`, reached through dispatch. In the error leg, `Held` only returns the
  seam's real error type from the store; the 500 is produced by the production
  `gateway_error_response` and `classify`.
- **(c) Fixture includes the fault?** Yes. (C)'s wrapper forces both creates to read the record
  absent before either commits, and the leg asserts the overlap was forced. The error leg
  injects `CommitUnknownResult` both where the record did not land and where it did, so neither
  "answer 200" nor "answer 409" can pass both. (D) sends `photos-an` itself, not a stand-in.

## Gates run

- `./engine/xtask.sh ci` (= `cargo xtask ci` in the worktree) on the final tree:
  `xtask ci: all checks passed`. Every step ran, none skipped: typos, `lint_docs`,
  `render_site` link audit, gitlink/unsafe/blackbox guards, `cargo fmt --check`, clippy, build,
  `cargo test --workspace --exclude wyrd-dst`, cargo-machete, cargo deny (incl. all-features
  advisories), conformance vectors, statics gate, deploy-guard, DST clippy + tests under
  `--cfg madsim`.
- `cargo fmt --all` over every touched file; `cargo fmt --all --check` clean.
- The repo's pre-commit hook is gitleaks plus a machine-local-file guard
  (`.pre-commit-config.yaml`): `gitleaks stdin < patch.diff` → no leaks; no machine-local file in
  the patch.

## Ruled out

- **A production change for finding 2.** The code already propagated the error. Wrapping it in
  a new typed answer (e.g. `ContainerCreateAnswer::Unknown`) would add a seam variant whose only
  S3 mapping is the `500` the error already gets.
- **Re-reading the record after `CommitUnknownResult` to settle the answer.** With
  `may_still_commit = true` a re-read that finds nothing proves nothing, and a re-read that finds
  a record cannot tell this create's record from a concurrent one's. `500` is the honest answer;
  the client retries and gets `409` or `200` from the record.
- **Adding the invalid Object Lock value (`400 InvalidArgument`) to leg (F)** (diff-coverage
  listed it as missed on iteration 2). Not flagged, outside both findings, and the unit test
  `object_lock_header_values` (`bucket.rs:482`) covers the parser. Left as is.
