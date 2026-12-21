# core,server: a resolved id is used only while its name binds it (687.2)

> Do reads ONLY this file. Second of four children of #687, split at Plan round 2 on 2026-12-17.
> The maintainer put **segmented resolution in scope** and **ListObjects out** (getwyrd/wyrd#1244).
> Line numbers are getwyrd/wyrd @ `origin/main` `41ef9cf`.

- **Slug:** name-resolution-holds-its-binding
- **Track:** alpha
- **Defect:** a name is resolved to an inode id in one read, and the id is then used in later
  reads with no check that the name still binds it. If the name is deleted and its id re-issued
  anywhere in that sequence, an overwrite commits over another object, and a GET or HEAD serves
  another object's bytes or metadata under the old name (a data leak).
  - **Flat overwrite:** `crates/server/src/lib.rs:368-374` resolves, reads the record, and
    commits requiring only that record's bytes (`write::commit_overwrite` →
    `crates/core/src/metadata/ops.rs:532-535`). The dirent is not in the batch.
  - **Reads:** `read::read_path` (`crates/core/src/read.rs:625-634`) sits behind the gateway's
    whole-object GET (`lib.rs:471`) and `cluster_store_get` (`cli/store.rs:428`).
    `read::committed_inode` (`read.rs:578-593`) sits behind the streamed GET, ranged GET and HEAD
    (`lib.rs:647`, `:743`, `:855`). The gateway then calls the chunk-map resolver with
    `inode_key(inode_id)` (`lib.rs:660`, `:753`).
  - **Resolver restart:** when a generation is retired mid-resolve, the resolver restarts by
    inode key alone (`crates/core/src/metadata/resolve.rs:466`; `resolve_current_chunk_map`
    `:605-640`). Round 1 pinned only the first read, and this restart escaped it (round-1 review
    finding 1).

  The staged supersede flip already pins the dirent with the record
  (`crates/core/src/staged_publication.rs:1062-1064`). That is the model.
- **Success criterion:** the NEW file `crates/server/tests/name_binding_across_id_reuse.rs`
  passes, in-process (redb, `FsChunkStore`, `MemCoordination`, Tokio test). Reuse is set up by
  writing the second object at the deleted id **directly** with
  `wyrd_core::write::write_new_object` (it takes `inode_id`, `crates/core/src/write.rs:385-397`),
  not through the allocator. That way the test means the same before and after child-3.
  **Addressing.** Every gateway verb takes a `<container>/<name>` key and first reads the
  container record (`container_exists`, `crates/server/src/lib.rs:430-438`, called at `:646`,
  `:742`, `:854`; a key with no `/`, or with no container record, answers `NoSuchContainer`
  before any dirent read). So each leg first creates container `bkt` through the gateway
  (`ObjectGateway::create_container`, `lib.rs:1032`), and the objects are `bkt/a` and `bkt/x`,
  bound at `dirent_key(ROOT, "bkt/a")` and `dirent_key(ROOT, "bkt/x")`. Below, "`a`" and "`x`"
  are short for those keys. `cluster_store_get` takes the same key (it has no container check).
  **Fixture vs behaviour.** Each leg first establishes its fixture and checks it before arming
  the hook: the container exists, `a` reads back its own bytes, and every raw fixture commit
  answers `Committed`. A fixture step that fails panics with a message starting `fixture:`, so a
  setup failure can never be read as the behaviour under test. Each leg runs the operation
  through a `MetadataStore` wrapper (around redb) with a one-shot hook that acts on the inner
  store **before answering** the read it is armed on. Every leg asserts its hook fired, so a hook
  that is never reached fails the leg instead of passing it. In every leg, the operation either
  acts on an object that name `a` bound when it read it, whole, or answers not-found / conflict /
  an error. It never acts on another name's object:
  - **(A) Flat overwrite.** Armed on the first `get` of `inode_key(N)` that follows a `get` of
    `dirent_key(ROOT, "bkt/a")`: unlink `a`, write `x` (bytes `X`) at N. Then
    `put_object("bkt/a", C)` runs. Afterwards `x` reads back `X` with its record unchanged; `a`'s
    PUT either fails or commits, and if it commits, `a` reads back `C`.
  - **(B) Whole-object GET** (`Gateway::get_object` → `read::read_path`, `lib.rs:471`; and
    `cluster_store_get`): same hook. Never returns `X` under `a`.
  - **(C) Streamed GET, ranged GET, HEAD** (through the `ObjectGateway` trait): same hook, re-armed
    per verb. Never answer with `x`'s bytes, size or ETag for `a`.
  - **(D) Segmented resolver restart.** `a` (id N) is segmented, built the way
    `segmented_object_read.rs:63-136` builds one: `write_flat`, then `reshape_into_segments`
    (a raw batch). The hook is armed on the resolver's read of `a`'s `seg:` range (group G_a),
    i.e. **after** the name was resolved and the root read, so a check placed only before
    resolution does not pass this leg. Before answering, it changes the inner store with **raw
    `WriteBatch` commits, not the public `unlink`**: public `unlink` judges retirement before it
    commits and cannot remove a segmented object this way
    (`crates/core/src/metadata/ops.rs:194-213`, `retirement.rs:265-269`, `:365-373`). One raw
    batch deletes `dirent_key(ROOT, "bkt/a")`, puts a segmented root for `x` at `inode_key(N)`
    under a different group G_x with its `seg:` rows and fragments, and puts
    `dirent_key(ROOT, "bkt/x")` → N. (`a`'s own `seg:` rows may stay: the resolver re-reads the
    root after a complete segment read too, `resolve.rs:378-379`.) Each raw commit must answer
    `Committed` (`fixture:`).
    **What proves the restart path ran.** Reading `inode_key(N)` again after the `seg:` read is
    **not** enough: `root_dropped` reads that key to classify the anomaly
    (`resolve.rs:136-147`) before, and apart from, the restart (`:605-610`). The evidence is:
    (1) the wrapper sees a read of `inode_key(N)` after G_a's `seg:` read that answers `x`'s root
    (group G_x), so the resolver reached the "superseded" decision, where the base restarts; and
    (2) on the base, the leg's RED is `x`'s bytes served under `a`, which only the restart can
    produce (the first pass reads G_a only). Name both in `build-notes.md`.
    **Outcome with the fix.** The GET of `a` (streamed and ranged) never serves `x`'s bytes or
    framing. It passes only with not-found (`Ok(None)`, the gateway's `NoSuchKey`) or with the
    fix's own typed error for a binding that moved, named in `build-notes.md`. Any other error
    (a decode error, a `fixture:` panic, `MapResolutionUnstable`) fails the leg.
  - **(D′) Control: a restart for a name that still binds its id.** Same `a` and same hook, but
    the raw batch replaces `a`'s root at N with a **new segmented generation of `a` itself**
    (new group G_a2, new bytes `A2`) and leaves `dirent_key(ROOT, "bkt/a")` untouched: an
    overwrite, not a delete. The streamed and ranged GET of `a` must serve `A2` with its framing,
    and the wrapper must see a `seg:` range read of G_a2: that read happens only inside the
    restart, so it proves the restart ran directly. This leg is green on the base too; it is
    there so a fix that refuses every restart (and so breaks decision 7(h): an overwrite met
    mid-resolve is served, not reported missing) fails.
  - **(E) Id re-issued twice inside one lookup.** Armed on the first `get` of `inode_key(N)`
    after the dirent read, and acting on both sides of it: before the inner read, unlink `a` and
    write `x` at N; perform the inner read (it returns `x`'s record); then unlink `x` and write a
    new `a` (bytes `A2`) at N; then return `x`'s record. Any later dirent re-read now sees
    `a → N`, byte-equal to the first. HEAD and GET of `a` never answer with `x`'s bytes, size or
    ETag; an answer of new-`a` (`A2`, with new-`a`'s size and ETag together) is correct. This is
    the leg that makes a dirent byte compare alone fail (round-1 finding: that path was never
    executed by any test).
  - **(F) A binding that never settles.** A hook that re-issues N on every record read. The
    lookup ends in bounded time with not-found or an error, never with `x`'s data.
- **Falsifiability:** assertion-red, in-process, no network. On `41ef9cf` the overwrite commits
  over `x` because its CAS requires only the record it just read, which is `x`'s (A); the reads
  serve the record they read, which is `x`'s (B, C, E, F); the segmented restart re-reads by inode
  key and lands on `x` (D). The test names only API public on the base. Record the base commit
  and RED counts in `build-notes.md`.
- **Invariant to restore:** a record is served or overwritten for name N only if N was bound to
  that record's id when the record was read, on every path including a resolver restart (parent
  invariant (iii)). **Structure (maintainer decision 2026-12-17):** exactly one place in core
  turns a name into a served generation and holds the binding over everything it returns,
  restarts included. Every name-addressed read in the gateway gets its record from there,
  including the two direct `inode_key` resolver calls (`lib.rs:660`, `:753`). The inode-keyed
  resolver stays for the custodian, which addresses by inode on purpose (`gc.rs:1425`,
  `backfill.rs:156`, `rebalance.rs:372`, `reconstruction.rs:702`, `restore.rs:1418`,
  `orphan_identity.rs:1388`).
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** wave 1 or 2. Independent of child-1 but conflicts with it (`lib.rs`,
  `ops.rs`). Child-3 depends on this. If this child returns to Plan under the STOP rule, child-1
  is unaffected, and child-3 and child-4 wait.
- **Surfaces:** data
- **Difficulty:** high
- **Do model:** opus
- **Size budget:** medium: core `read.rs`, `resolve.rs`, `write.rs`/`ops.rs`, gateway `lib.rs`
  call sites, one new test file. Aim under 60 KB.
- **Scope:** the flat overwrite pins the dirent in its commit batch (the way
  `staged_publication.rs:1062-1064` does). `read_path`/`read_object`, `committed_inode`, HEAD and
  the streamed and ranged GET get their generation from the one core lookup. The resolver's
  restart after a mid-resolve retirement keeps the name binding. A dirent byte compare alone is
  not enough, per (E). The ListObjects site (`lib.rs:1145`) gets `// deferred: #1244`.
  / out of scope: the allocator (child-3), the CLI minter (child-1), ListObjects itself (#1244),
  the custodian's inode-keyed resolves, chunk reading and streaming, recovery.
  **STOP rule:** no new persisted key namespace or record kind, and no reordering of the write
  phases (intent → fragments → commit). If holding the binding across the restart cannot be done
  without either, stop, say so in `build-notes.md`, and return to Plan.
- **Repro instruction:** on `origin/main` (`41ef9cf`), create container `bkt` and put `bkt/a`
  (inode N). Begin a HEAD of `bkt/a` through a store wrapper that pauses **inside**
  `committed_inode`, on its `get` of `inode_key(N)` (`read.rs:586`), which comes after the
  dirent read (`read.rs:583`). Before that `get` answers: delete `a`, and `write_new_object` a
  different object `bkt/x` at N. Resume: the `get` returns `x`'s record, and HEAD answers with
  `x`'s size and ETag for `bkt/a` (`lib.rs:855-863` builds the answer from that record with no
  further read). Pausing after `committed_inode` returns would be too late: its record is
  already read.
- **External dependencies:** `typos`
- **Test file:** `crates/server/tests/name_binding_across_id_reuse.rs` (new)
- **Citations expected:** cite `path:line` on the target branch for every change. Peer callsites
  to mirror: `staged_publication.rs:1062-1064` (dirent pinned with the record);
  `resolve.rs:605-640` (the restart being bound). For building a segmented object in a server
  test through public API: `write_flat` and `reshape_into_segments`,
  `crates/server/tests/segmented_object_read.rs:63-136`. For a gateway over real backends:
  `open_gateway`, `crates/server/tests/gateway_recover_totality.rs:133-139`.
- **Prior-art check (triage cycles):** parent #687 (bundle `results/issue_687/`; siblings
  #1245 child-1, #1247 child-3, #1248 child-4, per `split-lineage.json`). The maintainer
  decisions quoted above (segmented resolution in, ListObjects out as #1244, one core lookup)
  were taken with the maintainer at the parent's Plan round 2 on 2026-12-17 and are recorded in
  the parent brief's header; they are not on the tracker thread. Round 1's legs 8–9
  (`iteration-v1/patch.diff`, `crates/server/tests/inode_allocator_safety.rs`) and its
  `read.rs:545` pin are the starting point. The review showed the restart escaping that pin
  (`iteration-v1/check-review.md` finding 1).
- **Disposition hint:** likely-fix
- **Conflicts with:** 1245

Plan-review response: all four findings accepted and the brief revised: the repro now pauses on the `inode_key(N)` read inside `committed_inode` (`read.rs:586`), not after it returns; every leg creates container `bkt` and uses `bkt/<name>` keys, with fixture failures kept apart from the behaviour under test (`fixture:` panics); leg (D) builds its state with raw `WriteBatch` commits, not the public `unlink`; its restart evidence is now the supersede decision plus the base's RED, the accepted outcomes are narrowed to not-found or the fix's own typed error, and a control leg (D′) proves the restart directly through a `seg:` read of the new group.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — C4 Verification (red→green) — Obtain a complete required-CI result — the independent focused run passes all 15 tests, but the frozen full gate timed out before completing its remaining checks; the timeout is not established as a patch defect (`reviewer-green-pinned.log:27`, `gate-logs/C4-ci.log:7`, `gate-logs/C4-ci.log:3761`).; C5 Causal adequacy — Close the empty-object identity gap — repeatable root bytes make the separate name/root rereads insufficient to establish that the name bound the returned generation (`crates/core/src/metadata/resolve.rs:823`, `crates/core/src/write.rs:179`, `crates/core/src/write.rs:288`).; T5 Judgment — Add seeded Tier-0 regressions for the new reuse and named-overwrite behavior — the added Tokio/redb scenarios do not discharge the repository's mandatory concurrency-test fidelity rule (`crates/server/tests/name_binding_across_id_reuse.rs:579`, `AGENTS.md:203`, `crates/dst/tests/network.rs:532`).; C4-ci — The captured run reached workspace tests but was killed after 7200 seconds; later dependency, conformance and DST completion is not evidenced. The independently passing stalled suite does not replace the full gate (`gate-logs/C4-ci.log:7`, `gate-logs/C4-ci.log:3761`, `reviewer-capacity.log:14`).; **The living doc overstates the guarantee.** `docs/design/architecture/06-runtime-view.md:31` (the new step-2 text) says a name deleted and its id handed to another object "answers 'no such object', never that object". It leaves out the empty-object exception that `resolve.rs:770-773` states and the probe above shows. Add the caveat, or drop it if the previous bullet gets closed.; **Errors about another object can come out before the binding check.** In `resolve.rs:812` (`decode(&root)?`) and `:816` (`serve(...).await?`), an error propagates before `pin.holds` at `:823` runs. Concrete case: `bkt/a` is deleted and N re-issued to a segmented `bkt/x` whose `seg:` range is damaged while its root still names G_x. A GET of `bkt/a` then returns `x`'s typed `SegmentAbsent{nonce: <x's nonce>}` as a 500 instead of `NoSuchKey`. That names another object's group under `a`'s key, the outcome leg (D) calls a failure. The PUT has the same shape at `crates/core/src/metadata/ops.rs:580`: `retirement::judge` runs on the re-issued id's record before the dirent pin can turn the commit into `Conflict`, so an unretirable `x` makes the PUT of `bkt/a` fail with a terminal typed refusal about `x`, where a retryable `Conflict` belongs. Fix: on an error, re-check the name pin and treat a moved binding as a restart or `Conflict`.; **A typed error is lost on the restart.** `resolve.rs:812` decodes the root with raw `decode`. The base's restart decoded with `decode_root_record` (`resolve.rs:629`, typed `RootRecordUndecodable`). A segmented read that is superseded onto an undecodable root now raises an untyped error, against the doc's "every fault a resolve raises about an object's own bytes is typed". Low impact (the gateway answers 500 either way). Use `decode_root_record` at `:812`.; **The #686 ownership regression test now guards code no production path calls.** `crates/core/tests/streamed_read_chunk_map_ownership.rs:135,171,195,217` drive `resolve_chunk_map_owned` (`resolve.rs:540`), which no production code calls after this patch (grep finds only tests). The production streamed GET (`crates/server/src/lib.rs:675`) now goes through `resolve_named_chunk_map`, so nothing checks that the primary read path still *moves* a flat chunk list instead of copying it. Point a pointer-identity test at the shared owned step (`resolve_snapshot_owned`) or the named path.; `crates/core/src/metadata/resolve.rs:823`: The new validation treats repeated root bytes as proof of continuous generation identity, but empty objects have no unique chunk/group identity and can reproduce the same root after inode reuse (explicitly acknowledged at `crates/core/src/metadata/resolve.rs:770`). Separate name/root comparisons can therefore accept an unrelated empty generation and return its framing. Use a coherent, atomic validation of the name/root pair or an equivalent identity guarantee that covers empty objects. This corroborates the frozen T4 finding.; `crates/server/tests/name_binding_across_id_reuse.rs:939`: The size/ETag assertion does not distinguish ETags across the flat reuse fixtures. Their writes use `write_new_object` (`crates/server/tests/name_binding_across_id_reuse.rs:386`), whose plan leaves object metadata at its default, so both the intervening object and the replacement have `etag: None`. Returning the replacement's size with the intervening object's ETag would pass. Give the fixture generations distinct nonempty ETags and assert them in the flat HEAD, streamed, and ranged cases.; `crates/server/tests/name_binding_across_id_reuse.rs:579`: The new concurrent lookup and named-overwrite regressions run only as scripted Tokio/redb tests; the diff adds no seeded Tier-0 DST coverage. The standing test-fidelity rule explicitly requires that coverage for concurrent/destructive paths. Add seeded simulation coverage alongside these integration tests. This corroborates the frozen T4 finding.; **The new binding check does not cover repeating empty-object roots.** `crates/core/src/metadata/resolve.rs:823` validates the dirent and root through separate reads. Empty generations have no unique chunk identifier, and creation resets the version to 1 (`crates/core/src/write.rs:288`), so root bytes can repeat during inode reuse, as acknowledged at `crates/core/src/metadata/resolve.rs:770`. Both comparisons can pass without the requested name ever having bound the returned generation. HEAD and GET can consequently return another object's empty content and response metadata. Make the name/root validation atomic or otherwise safe against repeating values, and add an empty-generation regression asserting that foreign framing is never returned. This leaves the new isolation mitigation incomplete; it is not an accepted §14.8 disclosure. Threat model: §14.4 Information disclosure and §14.5 Cross-tenant read / traversal (namespace defence).; **The new concurrency defence lacks seeded abuse-case coverage.** `crates/server/tests/name_binding_across_id_reuse.rs:579` and the other new cases use scripted Tokio/redb hooks. The existing DST writer race still calls the inode-addressed overwrite and reads only after the writers finish (`crates/dst/tests/concurrency.rs:106`), so it does not establish binding preservation during reuse or resolver restart. Add seeded Tier-0 coverage of named reads and named overwrite commits racing binding changes, asserting that responses belong to the requested name and unrelated objects remain unchanged. Threat model: §14.6 Abuse-case tests and §14.7 Threat → test map; standing rubric: Test fidelity.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1246/review-. Deferred, not addressed here: 8 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1246/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — C5 Causal adequacy — Complete error attribution before treating the isolation fix as adequate—PUT still validates early errors by dirent alone, and failed atomic validation can still return an unvalidated record-specific error (`crates/server/src/lib.rs:390`, `crates/core/src/metadata/resolve.rs:878`, `crates/core/src/metadata/ops.rs:576`).; T4 Contribution — Supply the affected-path merged-history and closed/rejected-work review—the supplied target has one synthetic commit and no remote, so the brief's lineage cannot establish that prior-art check (`reviewer-grounding.log:6`, `reviewer-grounding.log:24`, `brief.md:148`).; **The #686 "move, not copy" guard on the named path tests a copy of production code, not production code.** `crates/core/src/metadata/named_resolution.rs:52-56` calls `resolve_named` with its own closure. That closure mirrors the one at `crates/core/src/metadata/resolve.rs:821`. The test records buffer pointers *inside* that closure, so it only sees the record after `resolve_named` hands it over. I verified this: changing `serve(record, root_key.clone())` to `serve(record.clone(), root_key.clone())` at `resolve.rs:853` adds a full deep copy of the chunk list to every streamed GET, and `the_named_lookup_moves_a_flat_chunk_list_out_of_the_record_it_decoded` still passes. A `.clone()` added inside `resolve_named_chunk_map`'s own closure (`resolve.rs:821`) is also invisible, because the test never calls `resolve_named_chunk_map`. Fix: give the test an observation point at the decode inside `resolve_named` (a `cfg(test)` hook on the decoded record), and route the test through `resolve_named_chunk_map`, or through a named fn that both production and the test call.; **The PUT still decides two of its outcomes by comparing dirent bytes alone, the check brief (E) rejects** (this backs up the gating T4 finding). At `crates/server/src/lib.rs:390-392`, the "no record" and "record will not decode" arms ask `name.holds`, which re-reads only the dirent.; **The threat-model row claims more than the code does.** `docs/design/architecture/14-threat-model.md:108` says an error or refusal about the record read is reported only while the name still binds it, and names only the object listing (#1244) as not covered. CompleteMultipartUpload is also a write by name, and it does not do this. Its `read_target` (`crates/core/src/multipart/complete.rs:1966-1990`) reads dirent → id → record and stops with `Stop::Target("the dirent names inode N, which has no record")`, or `Stop::Unretirable` about whatever N now holds, without re-checking the name. That stop then reaches the client (`complete.rs:1589-1591`, `:1771-1776`).; `crates/server/src/lib.rs:390`: The new PUT error fallback validates only the dirent, so a delete/recreate that restores identical dirent bytes can incorrectly attribute an earlier missing or undecodable inode to the current binding. It then returns `DanglingDirent` or the stale decode error instead of retryable `Conflict`. Preserve the raw inode observation and atomically validate it (including absence) together with the name before attributing the error. The new test at `crates/server/tests/name_binding_across_id_reuse.rs:1400` covers deletion only, leaving this case untested. This corroborates the single underlying issue reported three times in the frozen T4 review.; `crates/core/src/metadata/ops.rs:585`: Optional simplification: `superseding_leased` has only one caller, despite its comment describing it as shared by both overwrite paths. Inline its preparation/commit match into `commit_chunk_map_superseding_leased`; `superseding_leased_batch` already provides the actual shared implementation. This removes an extra forwarding layer and duplicated argument plumbing without changing behavior.; **Binding-validation failures release unverified object-specific errors.** `crates/core/src/metadata/resolve.rs:878` and `crates/core/src/metadata/ops.rs:576` treat `NamePin::binds` returning an error like a confirmed binding, returning the original decode/segment/retirement error. If inode reuse exposed another object's record and the confirmation transaction fails, its details escape without establishing ownership. Segment errors include the group's identity (`crates/core/src/metadata/chunk_map.rs:467`); the S3 layer logs the error with the requested key (`crates/gateway-s3/src/error.rs:137`), although its wire response is generic. Return the validation failure or a neutral binding error without attaching the unverified record error. Add read and overwrite regressions covering confirmation failure; the current wrapper simply delegates commits (`crates/server/tests/name_binding_across_id_reuse.rs:239`). Threat model: §14.5 “A name's id issued again under a read or write of that name,” §14.4 Information disclosure, and §14.6–§14.7 abuse-case coverage.; **PUT's decode-error attribution still relies on the directory entry alone.** `crates/server/src/lib.rs:390` checks only `name.holds()` after `read_inode` fails. Delete/recreate can restore identical directory-entry bytes while that inode read encountered another object's malformed record, so line 392 returns its decode details under the requested name. The analogous absent-record case reports a spurious `DanglingDirent`. Retain the observed raw root bytes or absence and validate them atomically with the name before attributing the fault; a moved binding should produce `Conflict`. Extend the PUT error regression at `crates/server/tests/name_binding_across_id_reuse.rs:1398` to cover recreation and an intervening malformed record. This corroborates the frozen T4 finding. Threat model: §14.5 “A name's id issued again under a read or write of that name,” §14.4 Information disclosure, and §14.6–§14.7 abuse-case coverage.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1246/review-. Deferred, not addressed here: 8 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1246/review-
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Confirm the affected-file merged-history and closed/rejected-work review — the supplied target has one synthetic commit and no remotes, and lineage plus clean patch-review passes cannot establish that prior-art check (`reviewer-grounding.log:14`, `brief.md:148`, `gate-logs/T4-batch-review.log:10`).; **Two "name comes back" error cases are covered only by accident.** Mutant 1: I changed the GET error check at `resolve.rs:949` from `pin.binds(store, Some(&root))` to `pin.holds(store)`, a check of the dirent bytes alone, which brief (E) rejects. 29 of 30 tests still pass. The only one that fails is `streamed_get_whose_binding_check_fails_never_reports_the_other_objects_error` (`crates/server/tests/name_binding_across_id_reuse.rs:1682`), and only because the weakened code never sends the commit that the wrapper is set up to fail. Mutant 2: the same change to the PUT refusal check at `crates/core/src/metadata/ops.rs:581` is likewise caught only by the check-failure leg. The (H) GET legs (`:1383`, `:1399`) and the PUT refusal leg delete `bkt/a` and never bind it again, so a dirent-only check passes them. A concrete case nothing tests directly: N is re-issued to a damaged segmented `bkt/x` before the record read, then `bkt/x` is removed and a new `bkt/a` is bound at N after it (the (E) shape). A dirent-only check would then report `x`'s `SegmentAbsent` under `bkt/a`. Add a GET leg and a PUT leg of that shape, so each property has its own test instead of relying on the check-failure wrapper.. Deferred, not addressed here: 7 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — C4 Verification (red→green) — Obtain a completed required CI run — independent red→green passes all 33 tests, but frozen full CI timed out after 7200 seconds; the isolated custodian-suite pass cannot establish completion of the remaining checks (`reviewer-green-pinned.log:43`, `gate-logs/C4-ci.log:7`, `reviewer-custodian.log:23`).; T4 Contribution — Confirm prior art by all 12 affected file paths against merged history and closed/rejected work — the actual path-filtered investigation finds only one synthetic commit and no remote; the supplied lineage cannot establish that audit (`reviewer-grounding.log:9`, `reviewer-grounding.log:14`, `brief.md:148`).; **Three new arms are untested. A mutant of each survives the full `wyrd-core` + `wyrd-server` suites** (frozen diff-cov also lists these lines as MISS):. Deferred, not addressed here: 7 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — T4 Contribution — Confirm prior art for all 13 affected paths against merged history and closed/rejected work — the path-filtered investigation exposes only one synthetic commit and no remotes, so the supplied lineage cannot establish that audit (`reviewer-grounding.log:4`, `reviewer-grounding.log:14`, `brief.md:148`).. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
