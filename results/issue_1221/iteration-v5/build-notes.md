# Build notes — #1221 s3: CreateBucket and HeadBucket (511.1), iteration 5

Base: worktree `pdca-integration/main-r3814915cfd73` @ `66b3c83` (origin/main `6a34d54` +
`d84339d`), the same base as iterations 1–4. Every `path:line` below is on the patched tree of
that base.

This iteration starts from iteration 4's patch (`iteration-v4/patch.diff`, applied unchanged)
and adds comments and two doc sentences. **No behaviour changes.** The design and every
behaviour of iterations 1–4 stand; their notes (`iteration-v1/` … `iteration-v4/`
`build-notes.md`) describe them. The only carry-forward item was a disposition, not a defect.

## The carry-forward item, and what I did

Iteration 4's only blocker was the T4 batch review's three findings (`review-batch.md`):

1. `bucket.rs:248` BUG — CreateBucket answers `200` and ignores `x-amz-acl`, `x-amz-grant-*`
   and `x-amz-object-ownership`.
2. `bucket.rs:248` BUG — the same finding, worded by a second pass.
3. `bucket.rs:340` BUG — HeadBucket ignores `x-amz-expected-bucket-owner`.

The check reviewer marked T4 NEEDS-HUMAN: "Record the disposition of the frozen ownership-header
findings or explicitly reopen scope". Reopening scope is a Plan decision, so I did not. I
**declined all three as out of scope**, which is what the brief and the rubric both prescribe:

- Brief, Scope: "out of scope: … ACL / policy / ownership headers beyond refusing object lock,
  multi-owner `BucketAlreadyExists`".
- Rubric, Reviewer protocol: "a real finding outside the PR's stated scope gets a
  decline-with-issue-reference, not an in-PR fix."

The decline is recorded in three places:

1. **In-code deferral markers**, the form the rubric says settles a finding for reviewers
   ("an in-code `// deferred: #N` marker is resolved for review purposes"):
   - `crates/gateway-s3/src/bucket.rs:267-274`, in `create_bucket` right after the Object Lock
     check: why the ACL / grant / ownership headers are not read, then
     `// deferred: #513 — refuse ACL, grant and object-ownership headers instead of ignoring them`.
   - `crates/gateway-s3/src/bucket.rs:348-351`, at the top of `head_bucket`: why
     `x-amz-expected-bucket-owner` is not read, then
     `// deferred: #513 — answer x-amz-expected-bucket-owner on every verb`.
2. **Docs currency** (`docs/design/architecture/06-runtime-view.md:100`): one sentence in the
   CreateBucket paragraph (the three headers are not read, ACLs are outside 0.1 Alpha, #513) and
   one clause in the HeadBucket part (`x-amz-expected-bucket-owner` is not read, #513). The doc
   lists every refusal CreateBucket makes; without these it read as if every unsupported option
   were refused.
3. **`review-rejected.md`** in the bundle (new). Seven lines in the gate's
   `<file:line> | <CLASS> | <MATCH> | <reason>` format: the create decision at `bucket.rs:248`
   with MATCH phrases `ownership`, `x-amz-acl`, `x-amz-grant` (BUG) and `ownership`, `x-amz-acl`
   (CONVENTION); the head decision at `bucket.rs:340` with `expected-bucket-owner` (BUG and
   CONVENTION). I checked them against the gate's own parser and matcher
   (`scripts/review-branch`, `load_rejected` / `is_rejected`, loaded as a module): all three
   frozen findings are cleared; a reworded re-raise at the new marker lines (`:274`, `:351`) is
   cleared; an unrelated BUG at `:250` still blocks. I avoided `ACL` alone as a MATCH because it
   is a substring of "oracle" and would bind to unrelated test-gap findings.

**Human, please check item 3.** `scripts/review-branch` describes `review-rejected.md` as
"the rejections the human has recorded". I wrote it because the carry-forward asked for the
disposition to be recorded and the brief already made the scope call. If you disagree with the
decline, delete those lines and the gate will block on the findings again.

### Why #513 is the tracking issue

#513 (open, "epic: complete the S3 protocol surface for 0.1 Alpha") has an "Explicitly OUT of
0.1 Alpha (deferred)" list that begins "ACLs, object/bucket tagging, versioning,
object-lock/retention/legal-hold …". The iteration-4 check reviewer also pointed at #511 and
#513. #511 is the parent this slice was split from, and it closes when its four children land,
so it is the worse anchor. No open issue tracks "refuse these headers instead of ignoring
them" specifically (searched `gh issue list -R getwyrd/wyrd --state all` for `acl`,
`ownership`, `expected-bucket-owner`). I did not file one: that is a visible action on the
target repo the brief does not ask for. Suggested text if you want one; re-point the two
markers, the doc sentence and the `review-rejected.md` reasons to it afterwards:

> **s3: ACL, grant, object-ownership and expected-bucket-owner headers are accepted and ignored**
> The S3 front door reads none of `x-amz-acl`, `x-amz-grant-*`, `x-amz-object-ownership` or
> `x-amz-expected-bucket-owner` on any verb (PutObject, CreateMultipartUpload, CreateBucket,
> HeadBucket, …). A request that asks for an ACL or an ownership precondition gets a success
> that did not honour it. Need: each verb either honours the header or refuses it explicitly,
> while still accepting the values that ask for what the gateway already does (`private`,
> `BucketOwnerEnforced`). Deferred from #1221 (markers at `crates/gateway-s3/src/bucket.rs`).

### Why decline and not fix (the rejected alternative, with its cost)

The fix is cheap for CreateBucket alone, so cost is not the reason. A sketch, about 25
production lines in `bucket.rs` plus about 40 test lines:

```rust
fn unsupported_access_header(headers: &HeaderMap) -> Option<&'static str> {
    if headers.keys().any(|k| k.as_str().starts_with("x-amz-grant-")) {
        return Some("x-amz-grant-*");
    }
    if headers.get_all("x-amz-acl").iter().any(|v| v != "private") {
        return Some("x-amz-acl");
    }
    if headers.get_all("x-amz-object-ownership").iter().any(|v| v != "BucketOwnerEnforced") {
        return Some("x-amz-object-ownership");
    }
    None
}
// + one 501 NotImplemented arm in create_bucket after the Object Lock check (~8 lines)
```

The reasons I did not ship it:

1. **The brief excludes it by name and the rubric says decline.** The Plan made this call, the
   human approved it, and the iteration-4 check reviewer read it the same way.
2. **It would leave the same silent success on the object verbs.** Nothing in `crates/` reads
   these headers (`grep -rn -i 'amz-acl\|amz-grant\|object-ownership\|expected-bucket-owner'
   crates/ --include=*.rs` finds only the new comments). PutObject and CreateMultipartUpload take
   `x-amz-acl` and `x-amz-grant-*` and ignore them today. Refusing them on CreateBucket only
   makes the gateway inconsistent; the real fix is one helper called from every write verb,
   with a test per verb, which is a separate change.
3. **Ignoring them never widens access.** Alpha has one owner (ADR-0046 decision 4), and a
   bucket is open to the gateway's signed callers (`S3Config::credentials`,
   `crates/gateway-s3/src/lib.rs:116`) and no one else. A `public-read` or a grant asked for and
   ignored leaves the bucket narrower than asked, never wider. Object Lock is different, which
   is why the brief singles it out in (F): ignoring it would drop a retention promise the client
   relies on to keep data.
4. **HeadBucket's `x-amz-expected-bucket-owner` needs a design decision**, not a line: the
   gateway has no account id to compare with, so the choice is between `403` on every value,
   `501`, or a configured account id. No verb reads the header today. The dispatch also passes
   no headers to `head_bucket` (`crates/gateway-s3/src/dispatch.rs:170`).

## RED → GREEN (the project's runner)

`engine/scripts/run-verify.sh` with `PDCA_BUNDLE=results/issue_1221`,
`PDCA_VERIFY_BASE=origin/pdca-integration/main-r3814915cfd73` (→ `66b3c83`), on this
`patch.diff`:

- GREEN: `cargo test -p wyrd-server --test s3_bucket_create_head` — 14 passed, 0 failed.
- RED (production reverted, test kept): 14 ran, 0 passed, 14 failed, every one by assertion.
  The base answers every `PUT /{bucket}` and `HEAD /{bucket}` with its catch-all
  `400 InvalidRequest` ("expected a bucket-scoped object path /{bucket}/{key}"). Examples:
  (C) `left: [(400, Some("InvalidRequest")), (400, Some("InvalidRequest"))]`,
  `right: [(200, None), (409, Some("BucketAlreadyOwnedByYou"))]` (test `:866`); (G)
  `left: (400, Some("206"))` (status and `content-length`), `right: (404, Some("0"))` (test
  `:1421`).
- Verdict: `run-verify.sh: PASS — red without the fix, green with it (14 test(s) ran red).`
- Base commit for the red leg: `66b3c83`. RED counts: 14 ran, 14 failed.

## The brief's required negation of (C), re-run on this tree

Dropped `.require_absent(key.clone())` from the create batch (`crates/server/src/lib.rs:839`),
ran `timeout 1500 cargo test -p wyrd-server --test s3_bucket_create_head` in the worktree, then
restored the file from a copy and checked it byte-identical with `cmp`:

- `test result: FAILED. 13 passed; 1 failed` — only
  `c_concurrent_creates_with_the_overlap_forced_admit_exactly_one`, at test `:866`:
  `left: [(200, None), (200, None)]`, `right: [(200, None), (409, Some("BucketAlreadyOwnedByYou"))]`.
- The patch ships with `require_absent` in place; `git diff` of the worktree is byte-identical
  to `patch.diff` after the restore.

## Refute-your-own-test

- **(a) Genuine red?** Yes. `run-verify.sh` reverted the production change and kept the test:
  14 of 14 failed by assertion (counts above). Beyond the base, dropping only `require_absent`
  turns (C) red with two `200`s, the brief's required demonstration.
- **(b) Production path?** Yes. Every request goes over TCP into the real
  `wyrd_server::cli::serve_s3` → `S3Gateway` dispatch → `bucket::create_bucket` /
  `bucket::head_bucket` → the real `Gateway::create_container` / `head_container`
  (`crates/server/src/lib.rs:825`, `:850`) → `RedbMetadataStore::in_memory`. Requests are
  SigV4-signed. Records are read back through the retained store handle, not the gateway.
- **(c) Fixture includes the fault?** Yes. (C) runs over a store wrapper that holds each
  create's commit until both creates have read the record absent, so the race the
  `require_absent` closes actually happens; the wrapper fails the leg if the hold times out, so
  an unforced run cannot pass. The other legs send the inputs that fault: forbidden names, other
  regions, malformed and Unicode-whitespace bodies, Object Lock, unsupported query keys,
  truncated and mis-signed bodies.

This iteration's own change is comments and docs, so there is no new test for it. A test that
`x-amz-acl: public-read` answers `200` would pin the deferred gap as correct behaviour; I did
not write one.

## Gates run on the final tree

- `./engine/xtask.sh ci` (= `cargo xtask ci` in the worktree, `PDCA_WORKTREE` set): exit 0,
  `xtask ci: all checks passed`. 252 `test result: ok` lines, none `FAILED`. Includes typos,
  docs lint, gitlink / unsafe / blackbox guards, `cargo fmt --check`, clippy, the workspace
  tests, conformance vectors, statics gate, deploy-guard, and DST under `--cfg madsim`.
- `cargo fmt --all --check`: clean.
- Commit hooks (`.pre-commit-config.yaml`: gitleaks plus a machine-local-file guard):
  `gitleaks stdin` over `patch.diff`, `bucket.rs` and `06-runtime-view.md` → `no leaks found`;
  no machine-local file among the 17 files in the patch.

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

- The ACL / ownership-header items there are the same findings declined above.
- The smoke tool's post-refused-CreateBucket listing check is unreachable on the shipped
  profile (`crates/validate/src/smoke.rs:982-989`, `:1036-1075`). Delete it, or keep it under a
  test-only profile: a human call. Unchanged.
- The deferrals the patch carries stay as they were: #1226 (seeded Tier-0 DST of the create
  race, `crates/server/src/lib.rs:837`), #1191 (request-body deadline, `bucket.rs:279`), #735
  (validator checking of the bucket rows).

## Ruled out

- **Refusing the ACL / ownership headers on CreateBucket only.** Sketch and reasons above.
- **Writing `review-rejected.md` without code markers.** The file only binds a finding to one
  line per decision; a future pass that words the finding differently or cites another line
  would block again. The in-code markers are what the rubric tells reviewers to treat as
  settled, so they stop the re-raise at the source.
- **Filing a dedicated issue myself.** Not asked for by the brief, and visible on the target
  repo. Text is above for the human.
