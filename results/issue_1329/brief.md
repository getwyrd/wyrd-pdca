# Brief — issue 1329 / metadata-seam-multi-read-adr-delivered

> **No code ships from this bundle.** What #1329 asked for is on `main`, except that two points of the ADR's
> contract have no clause in the shared suite. The brief records the evidence, so that sign-off can decide
> whether to close the issue.

- **Slug:** metadata-seam-multi-read-adr-delivered
- **Track:** foundations
- **Defect:** nothing left to build, if the human accepts one gap (see *Verification posture*). #1329
  asked whether the metadata store interface should gain a read of
  several keys at once (`get_many`) and a precondition that a key range is empty. Its deliverable is an ADR
  that settles both, and, if accepted, conformance clauses that run on every implementation, the simulated
  stores included.
- **Success criterion:** each deliverable is on `main` @ `40298bb`:
  (1) `docs/design/adr/0051-multi-key-read-on-the-metadata-seam.md` (PR #1341) decides both: `get_many` is
  added, with semantics and per-backend cost, and the range precondition is not, with reasons and what
  would reopen it;
  (2) `get_many` is a required method of `MetadataStore` (`crates/traits/src/lib.rs:1848`; #1343, closed);
  (3) the shared suite, which the redb, FoundationDB and TiKV crates and the simulated stores
  (`crates/dst/tests/conformance.rs`) run, has clauses for points 1 to 4 of the ADR's contract: by
  position, one cut and current, the cap, and the value ceiling
  (`crates/metadata-conformance/src/lib.rs:2221-2226`);
  (4) point 5, "whole or `Err`" (a retry starts the whole read again at a fresh version), is tested where a
  retry exists: in unit tests of FoundationDB's read loop (`crates/metadata-fdb/src/lib.rs:2275` onward).
  redb and TiKV have no retry inside `get_many`: one read transaction, and one `batch_get` whose error ends
  the call (`crates/metadata-tikv/src/lib.rs:1181-1207`). The shared suite has no clause for it, and none
  for point 6 ("a read, not a guard");
  (5) the human accepts (4) in place of the shared clauses that the ADR promised for all six points
  (`0051-…:174-179`), or a follow-up issue owns them.
- **Falsifiability:** the criterion fails if one of those files or clauses is missing on `main`. Plan
  looked at each. No gate evaluates it: a close runs none.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** nothing depends on this. A close brief does not count towards the intake cap.
- **Surfaces:** data
- **Difficulty:** low
- **Scope:** close the issue as delivered. / out of scope: the callers (#1345, #1346 closed; the rest of
  #1328 is its own bundle; #1351 is open); the allocator gap #1249, which stays open and which the ADR
  hands back to the metadata model.
- **Repro instruction:** read the ADR, then `grep -n get_many crates/metadata-conformance/src/lib.rs`.
- **External dependencies:** none
- **Test file:** none, no code ships
- **Verification posture:** a close with no production change, so no red-to-green test exists. The human
  confirms facts (1) to (4) at sign-off. **Two things to decide there.** First, (5): the issue asked for
  "conformance clauses that run on every implementation, including the simulated stores", and for points 5
  and 6 there are none. PR #1344 gave the reason for point 5: the suite can only use a store through its
  interface, and cannot make one read inside a `get_many` fail. Plan recommends accepting that. No issue
  owns the gap today, so if it should be closed, file one first. Second, ADR-0051 still says
  `status: Proposed`, as do ADR-0044, 0045 and 0048 to 0050. If the issue should stay open until the ADR is
  marked Accepted, do not accept this close.
- **Citations expected:** none beyond the above
- **Prior-art check (triage cycles):** by path: PR #1341 (the ADR), #1344 (`get_many`), #1347 to #1349
  (its callers), all merged.
- **Disposition hint:** likely-close

## STOP discipline

Nothing to build and nothing to publish. The tracker action is the human's.

Plan-review response (2026-12-28): the finding holds; brief revised. The brief no longer says that everything was delivered. It
separates the points that every store is tested on from point 5, which only FoundationDB's own unit tests
cover, and it adds point 6, which has no clause either. Accepting that gap is now a decision for the human
at sign-off, with a recommendation.
