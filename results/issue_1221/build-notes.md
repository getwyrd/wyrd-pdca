# Build notes — #1221 s3: CreateBucket and HeadBucket (511.1), iteration 6

Base: worktree `pdca-integration/main-r3814915cfd73` @ `66b3c83` (origin/main `6a34d54` +
`d84339d`), the same base as iterations 1–5. Every `path:line` below is on the patched tree of
that base.

This iteration starts from iteration 5's patch (`iteration-v5/patch.diff`, applied unchanged)
and adds one behaviour change, its tests, and one documented decision. The design and every
other behaviour of iterations 1–5 stand; their notes (`iteration-v1/` … `iteration-v5/`
`build-notes.md`) describe them.

## The carry-forward items, and what I did

Iteration 5's T4 batch review had three blocking findings (`iteration-v5/gate-logs/T4-batch-review.log`):

1. `bucket.rs:248` BUG — `x-amz-bucket-namespace: account-regional` creates an ordinary bucket.
2. `bucket.rs:248` BUG — the same finding, worded by a second pass.
3. `bucket.rs:288` BUG — an explicit `<LocationConstraint>us-east-1</LocationConstraint>`
   creates, where AWS refuses it.

The check reviewer confirmed 1–2 as a real defect (T5, the carry-forward's fix item) and held 3
as a spec decision for the human (C1 NEEDS-HUMAN: "Choose either a documented Alpha deviation or
a revised criterion").

### 1–2. The namespace header is now refused, not ignored (fixed)

- `crates/gateway-s3/src/bucket.rs:39-51`: the header and its two S3 values as constants
  (`NAMESPACE_HEADER`, `GLOBAL_NAMESPACE`, `ACCOUNT_REGIONAL_NAMESPACE`).
- `crates/gateway-s3/src/bucket.rs:214-228`: `regional_namespace_requested`, shaped like the
  existing `object_lock_requested` (`:198-212`, fn at `:201`): absent or every value `global` → `Ok(false)`;
  any value `account-regional` → `Ok(true)`; any other value (other case, empty, not visible
  ASCII, a comma list) → `Err`. Values match exactly, as S3 spells them (rubric, *Grammar
  strictness*).
- `crates/gateway-s3/src/bucket.rs:272-291`, in `create_bucket`: `account-regional` →
  `501 NotImplemented`; a value S3 does not define → `400 InvalidArgument`. Both return before
  the seam is called, so no record is written.
- Doc comment of `create_bucket` (`:230-251`) lists it as refusal 2.
- `docs/design/architecture/06-runtime-view.md:100`: the CreateBucket paragraph now lists the
  namespace refusal next to the query-key one (docs currency).

**Why before the naming rules, not next to Object Lock as the finding suggested.** An
account-regional bucket's name ends in `-an`, which the naming rules already refuse
(`RESERVED_SUFFIXES`, `bucket.rs:103-110`, from iteration 2). With the check after the naming rules, a well-formed
account-regional create (`PUT /photos-111122223333-us-east-1-an` + the header) would get
`400 InvalidBucketName`, which tells the client its name is wrong. Checked first, it gets
`501 NotImplemented` naming the namespace, which is the true reason. The test covers both names
(`crates/server/tests/s3_bucket_create_head.rs:1381-1396`). The cost is that the two header
checks are not adjacent; the doc comment at `bucket.rs:235-238` says why.

**Why `400 InvalidArgument` for an undefined value, not `501` for everything but `global`.** The
reviewer's suggested fix was "501 whenever the header asks for anything but global". I split it
the way `object_lock_requested` already does (`true` → 501, a value that is neither → 400):
`501` says "S3 has this and the gateway does not", which is false for `regional` or an empty
value. Both answers refuse and write nothing, so the rubric property (never a silent success)
holds either way.

Tests:

- Server, in-process (`crates/server/tests/s3_bucket_create_head.rs`, leg (F),
  `f_unsupported_options_are_refused_not_ignored`, `:1363-1449`):
  - `:1381-1396`: `PUT /photos` and `PUT /photos-111122223333-us-east-1-an`, each with
    `x-amz-bucket-namespace: account-regional` → exact `501 NotImplemented`, then
    `assert_no_record` through the retained store handle (no `bucket:` key at all).
  - `:1397-1409`: `Account-Regional`, `regional` and an empty value → exact
    `400 InvalidArgument`, no record.
  - `:1444-1448`: the positive control, `PUT /albums` with `x-amz-bucket-namespace: global` →
    `200` and a record.
- Unit (`crates/gateway-s3/src/bucket.rs:614-648`, `namespace_header_values`): absent, `global`,
  `account-regional`, a repeated header where any `account-regional` decides, the refused
  values, and a non-ASCII value.

### 3. Explicit `LocationConstraint=us-east-1` (kept per the brief, documented, recorded)

I did **not** change this behaviour. Brief success criterion (E): "A `CreateBucketConfiguration`
body whose `LocationConstraint` is the configured region → `200`". On a `us-east-1` gateway that
is exactly `<LocationConstraint>us-east-1</LocationConstraint>` → `200`, and the test pins it
(`e_location_constraint_is_the_configured_region`, test `:1037-1040`, `REGION = "us-east-1"`,
`:68`). AWS's refusal (`400 InvalidLocationConstraint`) and (E) cannot both hold on a `us-east-1`
deployment. The iteration-5 check reviewer said the same: "The builder cannot settle this by
iterating, because (b) contradicts the brief as written."

What I did, which is option (a) "a documented Alpha deviation":

- Code comment at the comparison, `crates/gateway-s3/src/bucket.rs:342-346`: S3 refuses that
  spelling; this gateway deliberately serves it; the client gets exactly the region it named.
- One sentence in `docs/design/architecture/06-runtime-view.md:100` saying the same.
- Ten lines in the bundle's `review-rejected.md` (BUG and CONVENTION × five MATCH phrases, all
  anchored at `bucket.rs:348`, the comparison arm). The phrases are narrow on purpose:
  `LocationConstraint=us-east-1`, `<LocationConstraint>us-east-1`, `explicit us-east-1`,
  ``explicit `us-east-1` ``, `InvalidLocationConstraint`. I avoided bare `us-east-1`: the gate
  binds a decision to the nearest finding with the phrase (`scripts/review-branch`,
  `is_rejected`), and the new namespace leg's bucket name contains `us-east-1`, so a bare phrase
  could clear an unrelated namespace finding when no region finding is in the batch.
- The two older #513 decisions in `review-rejected.md` were re-anchored to their moved lines
  (create `:248` → `:302`, head `:340` → `:400`; markers `:274` → `:328`, `:351` → `:411`).
  Text otherwise unchanged.

**Human, please decide.** If you want AWS's refusal instead, delete the ten us-east-1 lines in
`review-rejected.md` and amend (E) at Plan ("a configured region other than `us-east-1` → 200;
an explicit `us-east-1` → `400 InvalidLocationConstraint`"). The code change is small: one arm
before the comparison at `bucket.rs:348`, about 10 lines, plus moving (E)'s positive case to an
`eu-west-1` gateway (the test already has one, `OTHER_REGION`, `:70`). I did not do it because
it fails (E) as written.

## RED → GREEN (the project's runner)

`engine/scripts/run-verify.sh` with `PDCA_BUNDLE=results/issue_1221`,
`PDCA_VERIFY_BASE=origin/pdca-integration/main-r3814915cfd73` (→ `66b3c83`), on this
`patch.diff`:

- GREEN: `cargo test -p wyrd-server --test s3_bucket_create_head` — 14 passed, 0 failed.
- RED (production reverted, test kept): 14 ran, 0 passed, 14 failed, every one by assertion. The
  base answers every `PUT /{bucket}` and `HEAD /{bucket}` with its catch-all
  `400 InvalidRequest` ("expected a bucket-scoped object path /{bucket}/{key}"); e.g. (C)
  `left: [(400, Some("InvalidRequest")), …]` at test `:866`, the rest at the `expect` helper
  `:561`, (G) at `:1457`.
- Verdict: `run-verify.sh: PASS — red without the fix, green with it (14 test(s) ran red).`
- Base commit for the red leg: `66b3c83`. RED counts: 14 ran, 14 failed.

## This iteration's fix, shown red on its own

The base red above cannot single out the namespace fix (every leg is red on the base). So I
negated only the new check and re-ran the test file (`timeout 1500 cargo test -p wyrd-server
--test s3_bucket_create_head` in the worktree), then restored the file from a copy and checked
it byte-identical with `cmp`:

- Negation: `match regional_namespace_requested(headers).map(|_| false)` at `bucket.rs:272`
  (the call kept, its answer ignored; removing the call outright fails the build on
  `dead_code`, which would prove nothing).
- Result: `13 passed; 1 failed` — only `f_unsupported_options_are_refused_not_ignored`:
  `PUT /photos in the account-regional namespace: left: (200, None), right: (501,
  Some("NotImplemented"))`. That is the reviewer's reproduction, now caught.

## The brief's required negation of (C), re-run on this tree

Dropped `.require_absent(key.clone())` from the create batch (`crates/server/src/lib.rs:839`),
ran the same command, restored from a copy and checked with `cmp`:

- `13 passed; 1 failed` — only `c_concurrent_creates_with_the_overlap_forced_admit_exactly_one`,
  at test `:866`: `left: [(200, None), (200, None)]`,
  `right: [(200, None), (409, Some("BucketAlreadyOwnedByYou"))]`.
- The patch ships with `require_absent` in place. After both restores, `git diff --binary` of
  the worktree is byte-identical to `patch.diff`.

## Refute-your-own-test

- **(a) Genuine red?** Yes. `run-verify.sh` reverted the production change and kept the test:
  14 of 14 failed by assertion. Beyond the base, removing only the namespace check turns (F)
  red with `200` for the account-regional create, and dropping only `require_absent` turns (C)
  red with two `200`s.
- **(b) Production path?** Yes. Every request goes over TCP into the real
  `wyrd_server::cli::serve_s3` → `S3Gateway` dispatch → `bucket::create_bucket` /
  `bucket::head_bucket` → the real `Gateway::create_container` / `head_container`
  (`crates/server/src/lib.rs`) → `RedbMetadataStore::in_memory`. Requests are SigV4-signed.
  Records are read back through the retained store handle, not the gateway.
- **(c) Fixture includes the fault?** Yes. The namespace leg sends the exact header value the
  reviewer reproduced with (`account-regional`) on an ordinary name and on an account-regional
  name. (C) runs over a store wrapper that holds each create's commit until both creates have
  read the record absent, so the race `require_absent` closes actually happens; the wrapper
  fails the leg if the hold times out. The other legs send the inputs that fault: forbidden
  names, other regions, malformed and Unicode-whitespace bodies, Object Lock, unsupported query
  keys, truncated and mis-signed bodies.

## Gates run on the final tree

- `./engine/xtask.sh ci` (= `cargo xtask ci` in the worktree, `PDCA_WORKTREE` set): exit 0,
  `xtask ci: all checks passed`. 252 `test result: ok` lines, none `FAILED`; both new tests ran
  (`bucket::tests::namespace_header_values ... ok`,
  `f_unsupported_options_are_refused_not_ignored ... ok`). Includes typos, docs lint and site
  render, gitlink / unsafe / blackbox guards, `cargo fmt --check`, clippy, the workspace tests,
  cargo-machete, cargo-deny (bans, licenses, sources, advisories), the statics gate,
  deploy-guard, and DST clippy + tests under `--cfg madsim`.
- `cargo fmt --all` before writing the patch; the `--check` inside `xtask ci` is clean.
- Commit hooks (`.pre-commit-config.yaml`: gitleaks plus a machine-local-file guard):
  `gitleaks stdin --ignore-gitleaks-allow` over each of the 17 changed files and over
  `patch.diff` → `no leaks found`; no machine-local file among them.
- `git diff --binary` of the worktree is byte-identical to `patch.diff`.

## Validate tests migrated or retired (unchanged since iteration 1)

Retired (`crates/validate/tests/smoke_loopback.rs`), since smoke no longer sends the
CreateBucket probe and "2xx is unexpected support" no longer describes a fault:
`d_create_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name` and
`d_a_probe_bucket_not_proved_absent_after_its_refused_create_fails_and_is_left_in_place`.
`s3_allows_bucket_name` kept (still used); `d_delete_bucket_answered_2xx_…` unchanged and green.

Migrated: `crates/validate/tests/capability_matrix.rs` (`pre_0_1_declares_exactly_todays_rows`
and nine no-body-row tests now judged against the test-local `CHECKED` profile);
`crates/validate/tests/s3_client_smoke_verbs.rs` (probe table → `InvalidBucketName` / `200`; the
two S3-allowed names in `MORE_FORBIDDEN_BUCKETS` expected `200` then `409`);
`crates/validate/src/smoke/sim.rs` (exact faulted-kind set); the `-an` entry in
`smoke_loopback.rs`'s `s3_allows_bucket_name`. Rows at `crates/validate/src/matrix.rs:333` and
`:340` → `Row::not_checked(…, 735, …)`. Full detail in `iteration-v1/build-notes.md`.

## Still held for the human (deferred-findings.json, not build work)

- The explicit-`us-east-1` decision above (recorded, yours to overturn).
- The ACL / grant / object-ownership and `x-amz-expected-bucket-owner` declines (#513),
  unchanged from iteration 5.
- The smoke tool's post-refused-CreateBucket listing check is unreachable on the shipped
  profile (`crates/validate/src/smoke.rs:982-989`, `:1036-1075`). Delete it, or keep it under a
  test-only profile. Unchanged.
- The deferrals the patch carries stay as they were: #1226 (seeded Tier-0 DST of the create
  race, `crates/server/src/lib.rs:837`), #1191 (request-body deadline, `bucket.rs:333`), #735
  (validator checking of the bucket rows).

A possible next-round finding I checked and left alone: no verb in `crates/gateway-s3/src`
validates `Content-MD5` (the only mention is the bulk-delete comment at
`crates/gateway-s3/src/bulk_delete.rs:195`, which refuses unsigned bodies for that destructive
verb instead). CreateBucket reads its body through the same `read_intact_body` as multipart
Create, which verifies the SigV4 digest or chunk signatures; under `UNSIGNED-PAYLOAD` nothing
proves the body, as for every other non-destructive verb. A gateway-wide question, not this
slice's.

## Ruled out

- **Refusing the namespace header after the naming rules** (next to Object Lock). It gives a
  well-formed account-regional create the wrong reason (`InvalidBucketName`); reasons above.
- **`501` for every value but `global`.** Wrong code for values S3 does not define; reasons
  above.
- **Refusing explicit `us-east-1` as AWS does.** Fails brief (E) as written; yours to decide.
- **A bare `us-east-1` MATCH phrase in `review-rejected.md`.** Could clear an unrelated
  finding; reasons above.
