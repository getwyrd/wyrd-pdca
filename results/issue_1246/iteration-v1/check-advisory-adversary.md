# Adversarial review — #1246 (a resolved id is used only while its name binds it)

Line numbers are the patched tree at `$PDCA_TARGET`. I ran two probe tests: appended to a scratch copy of
`crates/server/tests/name_binding_across_id_reuse.rs`, reusing its `World`/`Hooked` fixture,
then run on the patched tree and on the base (production files reverted, test kept).

## Refutations

- NEEDS-HUMAN [human] — **Flat GET/HEAD of a key being overwritten now fails where the base served it.**
  `crates/core/src/metadata/resolve.rs:823` answers only if the root's bytes are unchanged across the
  dirent re-read, and `:804` allows 3 attempts. An in-place overwrite of the *same* name changes the root
  bytes (version goes up), so it now costs an attempt. Probe `adv_hot_overwrite_head_still_served`:
  `bkt/a` stays bound to N throughout, and each root read is preceded by an overwrite of `bkt/a`
  (version+1, same chunks). **Base: HEAD answers size 12. Patch: `NameBindingUnstable` ("the name's
  binding kept changing under the read after 3 attempts").** The gateway does not classify that type
  (`crates/gateway-s3/src/error.rs:218`), so it becomes a 500. The minimum trigger is one overwrite inside
  each of the 3 confirm windows (about 2 metadata round trips each), which is reachable for a hot key on
  TiKV/FDB. Before this patch a flat read never restarted. For segmented objects the budget also drops
  from 1 resolve + 3 restarts (`resolve.rs:623` loop after the first pass) to 3 in total. Every flat GET
  and HEAD also pays 2 extra metadata reads (dirent + root re-read). Decision 7(h) says "an overwrite met
  mid-resolve is served"; here it is reported as an error. The fix needs a human call: accept this
  trade, split or raise the budget for "dirent held, root moved", or add a snapshot-read seam.
  The fixed scripted hooks in the new test cannot surface this. A seeded run with a concurrent
  overwriter would (see the DST bullet).

- NEEDS-HUMAN [human] — **Empty-object ABA reproduced: GET/HEAD of `bkt/a` answer an empty object `bkt/a`
  never bound.** `resolve.rs:823`, a gap the code doc admits at `:770-773`. Probe `adv_empty_aba_head` /
  `adv_empty_aba_get` is the (F) hook (`arm_on_record(every=true, reissue(a→x), reissue(x→a, A2))`)
  with `bkt/x` written **empty**. Both `x` records are byte-identical,
  `{"size":0,"chunk_map":[],"state":"Committed","version":1}`, because `write_new_object` stamps no
  etag or `modified`. So the root re-read matches, and **HEAD answers size 0 and GET answers 0 bytes for
  `bkt/a`**, while `bkt/a` binds the 16-byte A2 at the end. This also fails on the base, so it is not a
  regression. But the brief's invariant ("on every path") is not met, and the T4 batch finding at
  `resolve.rs:823` is real, not theoretical. The trigger needs 4 re-issues of N inside one lookup. The
  harm is a wrong answer (existence and emptiness), not another object's bytes. Empty objects are common
  (S3 "folder" markers), and CLI-written ones are always byte-identical. No read-only check can close
  this. Options: accept and document it; confirm with a require-only commit of `{dirent, root}`; or add
  a consistent multi-key read to `MetadataStore`, which is a seam change (ADR-0010/0016).

- NEEDS-HUMAN [impl] — **The living doc overstates the guarantee.** `docs/design/architecture/06-runtime-view.md:31`
  (the new step-2 text) says a name deleted and its id handed to another object "answers 'no such
  object', never that object". It leaves out the empty-object exception that `resolve.rs:770-773` states
  and the probe above shows. Add the caveat, or drop it if the previous bullet gets closed.

- NEEDS-HUMAN [impl] — **Errors about another object can come out before the binding check.** In
  `resolve.rs:812` (`decode(&root)?`) and `:816` (`serve(...).await?`), an error propagates before
  `pin.holds` at `:823` runs. Concrete case: `bkt/a` is deleted and N re-issued to a segmented `bkt/x`
  whose `seg:` range is damaged while its root still names G_x. A GET of `bkt/a` then returns `x`'s typed
  `SegmentAbsent{nonce: <x's nonce>}` as a 500 instead of `NoSuchKey`. That names another object's group
  under `a`'s key, the outcome leg (D) calls a failure. The PUT has the same shape at
  `crates/core/src/metadata/ops.rs:580`: `retirement::judge` runs on the re-issued id's record before
  the dirent pin can turn the commit into `Conflict`, so an unretirable `x` makes the PUT of `bkt/a` fail
  with a terminal typed refusal about `x`, where a retryable `Conflict` belongs. Fix: on an error, re-check
  the name pin and treat a moved binding as a restart or `Conflict`.

- NEEDS-HUMAN [impl] — **A typed error is lost on the restart.** `resolve.rs:812` decodes the root with
  raw `decode`. The base's restart decoded with `decode_root_record` (`resolve.rs:629`, typed
  `RootRecordUndecodable`). A segmented read that is superseded onto an undecodable root now raises an
  untyped error, against the doc's "every fault a resolve raises about an object's own bytes is typed".
  Low impact (the gateway answers 500 either way). Use `decode_root_record` at `:812`.

- NEEDS-HUMAN [impl] — **The #686 ownership regression test now guards code no production path calls.**
  `crates/core/tests/streamed_read_chunk_map_ownership.rs:135,171,195,217` drive `resolve_chunk_map_owned`
  (`resolve.rs:540`), which no production code calls after this patch (grep finds only tests). The
  production streamed GET (`crates/server/src/lib.rs:675`) now goes through `resolve_named_chunk_map`, so
  nothing checks that the primary read path still *moves* a flat chunk list instead of copying it. Point
  a pointer-identity test at the shared owned step (`resolve_snapshot_owned`) or the named path.

- NEEDS-HUMAN [human] — **Seeded DST coverage** (rubric "Test fidelity"; the blocking T4 batch finding at
  `name_binding_across_id_reuse.rs:579`). The new read loop (`resolve.rs:795-830`) and the name-pinned
  overwrite are covered only by fixed scripted interleavings. The hot-overwrite failure in the first bullet
  shows this matters. Whether the rubric's "new destructive or concurrent path" MUST covers a read-side
  retry loop is a scope call.

- NEEDS-HUMAN [human] — **C4-ci is unverifiable because of the gate environment, not the patch. Verdict
  provisional.** `gate-logs/C4-ci.log:3761-3770`: the run hung in `request_capacity_planes.rs`, and the
  hung tests include d-server-only ones (`the_capacity_plane_reports_a_forced_load_shed`) that never touch
  the changed code. Here, on the patched tree, that file passes 7/7 in 0.21 s. I also ran the 29
  wyrd-server test files CI never reached (including `segmented_object_read`, `s3_head_object`,
  `s3_range_conditional` and `s3_object_metadata`): 290 passed. wyrd-core and wyrd-dst (non-madsim):
  744 passed. fmt, clippy and build passed in the CI log before the hang. I did **not** run doc tests,
  the madsim DST step, `cargo deny` or the conformance step, so re-run the gate somewhere that works.

## Checked, and could not refute

- **The red→green evidence holds and uses the production path.** I rebuilt and re-ran it: 15/15 pass on
  the patched tree. With production reverted to the base (test kept), 13 fail with the same messages as
  `gate-logs/C4-verify.log`, and the two (D′) controls pass, as the brief designs. The tests drive the
  real `Gateway` (PUT, GET, streamed, ranged, HEAD), `cli::cluster_store_get` and `read::read_path` over
  redb through a store wrapper, not a copy of the logic. The gate's "15 test(s) ran red" overstates
  slightly: 13 went red and 2 are controls that stay green.
- **The PUT path is sound.** `lib.rs:371-387` → `ops.rs` `superseding_leased`: one batch requires the
  dirent bytes **and** the prior bytes, so even an ABA on `prior` overwrites exactly what `bkt/a` binds at
  commit time. Unlike reads, an empty-record ABA here is harmless.
- **The tests are not tautological.** A dirent-only re-check fails (E). A root-only re-check fails (B/C,
  where the single re-issue leaves x's root stable). Mapping `Superseded` to not-found fails (D′). The
  `Gone → Ok(None)` arm at `resolve.rs:819` is linearizable: the name was unbound at some instant inside
  the read.
- **No unconverted name-addressed read in the gateway.** Remaining by-id reads are ListObjects
  (`lib.rs:1156`, `// deferred: #1244`, settled), the DELETE retry probe (`lib.rs:1003`, only checks the
  name) and the custodian, which is out of scope. Multipart Complete already pins the dirent
  (`staged_publication.rs:1062-1064`).

<!-- pdca:leaf-complete -->
