# Adversarial review: #1246 (a resolved id is used only while its name binds it)

**Verdict: I could not break the core safety property.** I did find three uncovered arms
whose mutants survive (one of them is a rubric defect class), one availability regression
under overwrite churn, and a large per-read cost on empty objects.

## What I re-ran

I worked in a scratch copy of `$PDCA_TARGET` with the patch applied, and in a second copy
with the production files reverted to base. The scratch copies are now removed.

- `name_binding_across_id_reuse`: 33/33 pass on the patch. The red side is in the frozen
  `gate-logs/C4-verify.log`: 28 fail on base, and the 5 that pass are the by-design controls.
- `cargo test -p wyrd-server -p wyrd-core`: everything passes on the patch.
- The whole DST tier (`--cfg madsim`, `MADSIM_TEST_NUM=50`, all 12 `wyrd-dst` test binaries)
  plus `cargo clippy -p wyrd-dst --all-targets`: pass. That includes the new seeded race
  `named_reads_and_overwrites_never_reach_the_other_object_{sim_tikv,sim_fdb}` and its by-id
  red twin. The frozen C4-ci run never reached this tier.

## Refutation attempts that failed (the fix held)

- **Can a non-empty root's bytes come back?** If they could, the two-read check at
  `crates/core/src/metadata/resolve.rs:935` would be unsound. Both CLI put paths now mint
  random-epoch chunk ids (`crates/server/src/cli/put_get.rs:108`,
  `crates/server/src/cli/store.rs:375`). CopyObject is refused. A placement move by the
  custodian (the background maintenance service) can repeat a root's bytes, but only while
  the same object stays at the id, so the name still binds it. I found no path that writes
  another object's non-empty root bytes at the same id.
- **Does the overwrite leak writes outside its pinned batch?** `retirement::judge`/`retire`
  (`crates/core/src/metadata/retirement.rs:255-337`) only read and build the batch. Nothing
  is committed before the batch that carries the name pin.
- **Is the atomic check atomic on each backend?** Yes. redb checks the preconditions inside
  one serialized write transaction (`crates/metadata-redb/src/lib.rs:298-324`), and TiKV uses
  locking reads inside one transaction (`crates/metadata-tikv/src/lib.rs:1386-1404`).
- **Do the tests drive production code?** Yes. The tests call the real `Gateway` over real
  redb. The DST readers call `resolve_named_record`, `resolve_named_chunk_map` and `read_path`
  directly. The DST overwriter rebuilds the gateway's PUT composition by hand, but server
  leg (A) covers the real `put_object`.

## Findings

- NEEDS-HUMAN [impl] — **Three new arms are untested. A mutant of each survives the full
  `wyrd-core` + `wyrd-server` suites** (frozen diff-cov also lists these lines as MISS):
  - `crates/core/src/metadata/resolve.rs:928`: change `Err(err) => Err(err.into())` to
    `Err(_) => return Ok(None)` and every test stays green. That includes all 33 new tests,
    `segmented_object_read` and `gateway_recover_totality`. Under that mutant, a GET or HEAD of
    a bound name whose root record will not decode answers `NoSuchKey`. That is the silent
    skip that the rubric's *Absent or unsupported entries* class and the *Metadata validation
    boundaries* rule both forbid.
  - `crates/core/src/metadata/resolve.rs:919`: change `decode_root_record(&root)` to a raw
    `decode::<InodeRecord>(&root)` and it survives. So the round-1 "typed, not raw" fix has
    nothing guarding it.
  - `crates/core/src/metadata/ops.rs:582`: change the confirmed `Err(refusal)` to
    `Ok(CommitOutcome::Conflict)` and it survives. Under that mutant, a PUT of `bkt/a` over its
    own unretirable segmented generation answers a retryable `Conflict` forever instead of the
    typed refusal, so a client retries without end.

  Fix: add a GET leg and a HEAD leg over a bound `bkt/a` whose root is undecodable bytes,
  asserting the typed `RootRecordUndecodable`. Add a PUT leg over a bound, unretirable
  segmented `bkt/a` with no hook, asserting the typed refusal and not `Conflict`.
- NEEDS-HUMAN [human] — **Reads of a flat object now fail under overwrite churn, where base
  served them.** `crates/core/src/metadata/resolve.rs:935` confirms a non-empty root only if it
  is byte-equal after the dirent re-read (the dirent is the name's directory entry). Any
  overwrite in that window fails the attempt, and after `NAMED_ATTEMPTS` (= 4,
  `resolve.rs:809`) the read errors.

  Probe: a flat `bkt/a`, plus a hook that overwrites `bkt/a` in place before each read of N's
  record (same id, the name never moves, done with `write::commit_overwrite`):
  - **Patch:** `head_object` (`crates/server/src/lib.rs:868`) and `get_object` (`:491`) both
    return `Err("the name's binding kept changing under the read after 4 attempts")`.
  - **Base:** both return `Ok`, with the 16-byte new generation.

  Base never failed a flat read under overwrites, because a flat root is one atomic value.
  The schedule is adversarial: it needs an overwrite in four windows in a row, each two
  store round-trips long. Still, on a networked store, a key that is PUT more often than
  that window now gets 500s on GET and HEAD. The runtime doc (`06-runtime-view.md:31`,
  "a name overwritten under it serves the new generation") holds only for a single
  overwrite. Removing this needs either a snapshot read of dirent and root together, which is
  a store-trait change, or accepting the trade-off. That is a design call.
- NEEDS-HUMAN [human] — **The empty-object check makes every GET or HEAD of a zero-byte
  object a write transaction.** The call is `resolve.rs:933`, which goes to `NamePin::binds`
  at `resolve.rs:728-735`. I measured 300 HEADs per key on file-backed redb, same machine:

  | Build | Empty object | Non-empty object |
  |---|---|---|
  | Patch | 194–216 µs | 28 µs |
  | Base | 14 µs | 22 µs |

  That is about 14× slower for empty objects. Each check is also a serialized write
  transaction, so it queues with real writers. On TiKV the check takes `get_for_update`
  locks on the dirent and the root (`crates/metadata-tikv/src/lib.rs:1391`). So HEAD traffic
  on an empty key can make a concurrent PUT or DELETE of that key lose with `Conflict`. I got
  this from reading the code; I did not measure it. Common S3 tools HEAD zero-byte "directory
  marker" objects all the time. The doc comment at `resolve.rs` (`NamePin::binds`) mentions
  the redb cost but not the TiKV lock contention. Whether this cost is acceptable is a human
  call.
- NEEDS-HUMAN [human] — **C4-ci "unverifiable" looks like an environment stall, not a patch
  defect.** The frozen run hangs in `custodian_day_one` (`gate-logs/C4-ci.log:3415-3432`).
  The same suite passes on the patch here: 15/15 in 0.18 s. I also re-ran the core and server
  suites, the whole DST tier and the DST clippy step, and all pass. I did not re-run the
  workspace test crates after `custodian_day_one`, `cargo-deny`, `cargo-machete`, or the
  conformance step. This gate blocks merges, so the call on it stays with the human.
- Informational: in `check-gates.json`, the C4-verify `path_line` says "33 test(s) ran red".
  The log (`gate-logs/C4-verify.log`) shows 28 failed and 5 passed on base, and the 5 are the
  intended controls (D′ ×2, G′, and the H and H′ controls). The red→green proof is real; only
  the count is loose.

Not raised:
- ListObjects: it carries the in-code `// deferred: #1244` marker at
  `crates/server/src/lib.rs:1164`.
- DELETE and CompleteMultipartUpload error attribution: both are stated as not covered in
  `06-runtime-view.md:31` and `14-threat-model.md`, and both are outside the brief's scope.
<!-- pdca:leaf-complete -->
