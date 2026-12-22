<!-- pdca:split-proposal v1 -->
# Split proposal — issue 674

> Plan cap (`wyrd-pdca-P1`): `scripts/plan-cap --track alpha --need 3` on 2026-12-22 →
> "planned 1/6 (cap, track alpha) — room for 5, need 3: Plan intake open". No override needed.
> Line numbers are getwyrd/wyrd @ `origin/main` `6f1e868`. Children 2 and 3 build on a branch that
> already holds the earlier children; re-locate lines there.

**Split #674 into three children that land in order: core's readers, the custodian's readers, then
the stores' refusal.** Only the last one changes what a running system does.

**Accepting this confirms one decision.** #674's "Out of scope" says "Any caller-side change".
Children 1 and 2 are caller-side changes. The parent brief left that departure for the human to
confirm; accepting the split confirms it. If you decline it, do not accept: go back to the brief.

## Why this slice is oversized

It is three changes with one invariant, and the readers must be ready before the stores refuse.

- **The stores' refusal (child-3)** is what the issue asks for: a contract clause, five
  implementations and a conformance clause. It has its own red test. It cannot land first, because
  every reader that contains a bad row today would then stop on it.
- **Core's readers (child-1)** carry the new error type and the ceiling constant. They are few, but
  they include the segment resolver, which every custodian pass goes through.
- **The custodian's readers (child-2)** are the bulk: about 13 files, each walk with its own rule
  for a row it cannot read.

**The brief's reader list is incomplete.** Checking it against the code found these, now assigned:

- `crates/core/src/metadata/resolve.rs`: the segment range read already turns an over-ceiling row
  into a per-object fault (`:277`), and so does the placement move (`:1162`). Root re-reads turn an
  undecodable root into one too (`:140`, `:624`). GC contains only that typed fault
  (`gc.rs:1431`). Left alone, one oversized `seg:` row would end every pass that resolves it.
- `retirement/marks.rs` (`:246`, `:752`, `:1012`) and `retirement/sessions.rs` (`:280`, `:621`,
  `:950`, `:956`, `:975`): more users of the shared page check.
- Three more stored positions that recover from a bad value: the reaper cursor (`reaper.rs:812`),
  and the owned-walk position and bookmark (`sessions.rs:614`, `:647`).
- `get` readers that classify a bad `orphan:` mark: `premark.rs:164`, `:542`,
  `reconstruction/staged.rs:342`, `marks.rs:301`.
- **Writes that need the bad value's exact bytes.** The orphan-identity lap record and marker
  (`orphan_identity.rs:568`, `:588`) and a move's vacated mark (`premark.rs:579`) are replaced or
  pinned under a precondition on the bytes read. A refused read has no bytes. The parent brief does
  not cover this. Child-2 §4 states a default for each; **please check those defaults**. Named reads
  in core have the same gap (child-1 §3).

**The architecture documents support the split and add work to it.** Checked at `6f1e868`:

- `06-runtime-view.md:31` requires every fault in an object's own bytes to be typed, so that a
  maintenance pass can tell "this object is unreadable" from "the store is failing". `:33` requires
  the pass to go on, and `:82` requires an oversized resume record to restart the walk. A store that
  refuses before the readers are ready would break all three. That is why child-3 is last.
- `AGENTS.md` ("Docs currency") makes updating the living architecture document in the same PR a
  merge requirement when a port changes. Each child names its paragraphs.
- ADR-0044 wants a marker on a conformance clause whose decision is not ratified (child-3 §3).
- No new ADR or proposal is needed: ADR-0002 keeps component interfaces implementation-first. No
  stored record changes shape, so ADR-0050's metadata format is untouched.
- ADR-0044 and ADR-0045 are still **Proposed**. `AGENTS.md` calls ADR-0045 "current working
  practice", and the briefs cite it as that.

**Against the sizer:** I agree with its three outcomes and its order. I differ in two places. Its
core list misses `resolve.rs`, and it says the reader children's tests are only ever green on main.
Child-2 can have a real red, because child-1 has already put the error type on its base.

**Other cuts I rejected:**

- *Two children, stores and readers* (the parent brief's idea): the reader half is about 19
  production files, over the 15-file budget that held this brief.
- *Two children, custodian first, then core with the stores*: one cycle fewer, but the largest and
  riskiest child would then be the one with no machine-checked red.
- *Four children*: the custodian could divide into the passes that protect or repair data (`gc`,
  `restore`, `backfill`, `rebalance`, `reconstruction`, `premark`, `desired_state`) and the ledger
  drains (`reaper`, `retirement*`, `orphan_identity`). Both need the shared page check in `gc.rs`,
  so they would stack, not run in parallel. That is a fourth wave for no parallel gain. If child-2
  is still held as too large, cut it there.

## Wave sketch

Three waves, one child each. Nothing runs in parallel.

- **Wave 0: child-1.** Depends on nothing. It defines the error type the other two use.
- **Wave 1: child-2.** Depends on child-1 for the type, and for the resolver returning a per-object
  fault. Its red test also needs child-1 on its base.
- **Wave 2: child-3.** Depends on both. It switches the refusal on, so every reader must be ready.

There is no `Conflicts with`: every pair is already ordered by `Depends on`. There is no
`Merges with` either: each child is safe on `main` alone, provided the PRs merge in this order.
**Child-3's PR must not merge before the other two.** The driver merges nothing in stack mode, so
that is on the human.

<!-- pdca:child child-1 -->
- **Slug:** oversized-value-error-and-core-readers
- **Track:** <leave as is — `pdca split --accept` writes the parent's track in>
- **Defect:** no caller can tell "this one row's value is too large to read" from "the store is
  failing". There is no type for it, and `wyrd-core`'s readers `?` every read error. So when a store
  starts refusing oversized values (#674, the last sibling of this split), one bad row would stop
  gateway startup, the lease sweep and every pass that resolves a segmented object. Today each of
  those contains and names such a row.
- **Success criterion:** `crates/core/tests/oversized_value_readers.rs` passes on **two** stores: a
  test-local wrapper over `RedbMetadataStore::in_memory()` that refuses values over 100,000 bytes
  with the new typed error (Design §1), and plain in-memory redb. On both, for a value of 100,001
  bytes that does not decode:
  (a) an oversized `inode:<id>` with the highest id still sets the recovered floor to that id and is
  named, with healthy rows on both sides of it handled;
  (b) `sweep_expired_leases` lists an oversized `pending:` row as skipped and still reclaims the
  expired leases on both sides of it;
  (c) an oversized `seg:` row under a live root is `ChunkMapError::SegmentValueOverCeiling`, from a
  resolve and from `repoint_chunk`; under a root that has moved on, the resolve restarts;
  (d) an oversized root met on a re-read is `ChunkMapError::RootRecordUndecodable`.
  `cargo xtask ci` is green.
- **Falsifiability:** the wrapper store produces the red: with the new type present and the reader
  edits removed, the `?` lets the typed error escape and (a)-(d) fail on the wrapper legs. The
  plain-redb legs are green on `origin/main` by design. They pin today's behaviour and become the
  live path when the sibling that makes redb refuse lands.
- **Verification posture:** net-new type. The test must name it, so C4-verify's red leg cannot
  compile and scores UNVERIFIABLE. That is expected here, not a defect. Do captures the red by hand:
  apply only the `wyrd-traits` and constant changes plus the test, run it, and paste the failing
  output into `build-notes.md`.
- **Production reach:** no shipped store raises the error yet; only the test wrapper does. The
  sibling that adds the contract clause wires in every store. Production behaviour is unchanged by
  this child.
- **Invariant to restore:** a fault confined to one stored row is attributed to that row and never
  stops the work on healthy rows (`docs/principles.md` §5 C-1; ADR-0045 decision 3), over every
  reader in `wyrd-core`, including when the store itself reports the fault.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** `n/a` on a shipped store. On the wrapper store: seed `inode:1`, an oversized
  `inode:9` and `inode:3`, then call `metadata::high_water_marks`. It returns the store's error, not
  `9`.
- **Scope:** the typed error, the one ceiling constant, and `wyrd-core`'s handling of that error
  (Design §1-§4). / out of scope: any store raising it, the `MetadataStore` contract text and the
  conformance suite (sibling); any `wyrd-custodian` file (sibling); changing `get` / `scan` /
  `scan_page` return types; moving a reader between `scan` and `scan_page`; any write-side change.
- **External dependencies:** none
- **Test file:** `crates/core/tests/oversized_value_readers.rs` (NEW, the patch's only added
  `*/tests/*.rs`)
- **Difficulty:** medium
- **Do model:** opus
- **Citations expected:** path:line on the target branch for every change. Peer for the type:
  `ScanCapExceeded`, `crates/traits/src/lib.rs:288-324`.
- **Ordering note:** first of three. PR #1273 (issue 560) edits the buffered PUT paths in
  `crates/core/src/write.rs`; this child edits only `sweep_expired_leases` there, so no conflict is
  declared.
- **Disposition hint:** new-feature

## Design

**§1. The type and the constant, in `wyrd-traits`.** A public constant of 100,000 bytes. Exactly the
ceiling is admissible; one byte over is not. `wyrd_core::metadata::MAX_VALUE_BYTES`
(`crates/core/src/metadata.rs:510`) becomes that constant, so the two cannot drift.

The typed error is defined once and is downcastable, like `ScanCapExceeded`. It carries:

- every oversized key the read met, as full key bytes in key order, each with its value's length,
  and the ceiling;
- for `scan` and `scan_page`, every admissible row of the same read, in key order. These are the
  rows the read would have returned had the oversized keys been absent;
- for `scan_page`, the page's `next`. An oversized row **counts as a row of the page**: it uses a
  slot of `limit`, and `next` is what the page would have carried had the value been small. If it
  did not count, a short page would wrongly say the prefix was exhausted.

`Display` names the first oversized key, rendered injectively (as `escape_ascii` does in
`paging.rs:36-42`), and how many there were. The oversized value itself is never carried.

**§2. The rule for readers.** An oversized row takes the branch an undecodable value under the same
key takes today. Every admissible row of the read is handled as before. A reader that stops on both
keeps stopping.

**§3. The readers found at Plan.**

- `checked_page` (`crates/core/src/metadata/paging.rs:26-45`) passes the store's error straight up.
  It must hand oversized keys to its caller in their place in the walk, and hold the page contract
  over the **merged** key sequence. Logging and skipping is not enough: the caller needs the key.
- `high_water_marks` (`ops.rs:791-850`) reads the key "first and unconditionally" into the floor. An
  oversized row must still raise it, then be attributed as an undecodable record is.
- `sweep_expired_leases` (`write.rs:752-784`): into `skipped`. The reclaim of the others still
  commits.
- `read_group_range` (`resolve.rs:244-296`): an oversized `seg:` row becomes the `GroupRange::Anomaly`
  that `:277` already builds, with the length from the error. The checks on key grammar, group and
  claim that run before it keep their order. `retired_or` still decides retired or corrupt.
- `repoint_chunk` (`resolve.rs:1155-1169`): the same fault from the `get`.
- Root re-reads by id (`resolve.rs:140`, `:624`): `RootRecordUndecodable`, through the
  same arm a decode failure takes. GC contains an object only if the resolver answers a
  `ChunkMapError` (`crates/custodian/src/gc.rs:1431`), so an untranslated error ends the pass.
- Named reads (`resolve.rs:749-767` and the error arm after `:914`) report a fault in a record only
  once one commit shows the name still binds that record's exact bytes. A refused read has no bytes,
  so that check cannot be made. The architecture settles this case: "a check that cannot be made
  reports its own failure, never the error it could not confirm" (`06-runtime-view.md:31`). Default:
  if the name's dirent has changed, restart or answer `Moved` as today; otherwise return the store's
  typed error unchanged, never `RootRecordUndecodable`.

**§4. Architecture document.** `docs/design/architecture/06-runtime-view.md:31` describes the
resolver and the named reads. Say there how both answer for a value the store refuses. `AGENTS.md`
("Docs currency") requires it in the same PR.

**§5. Audit.** `build-notes.md` lists every `get`, `scan` and `scan_page` caller in
`crates/core/src` and `crates/server/src` that does anything with an unreadable value other than
`?`, and how it now handles the error. Include `staged_publication.rs:1131`,
`multipart/complete.rs:1253` and the `Stop::Record` / `Stop::Store` split in `multipart/`: where a
stop would now be reported as a store fault instead of a damaged record, say so. A reader that fits
no rule is a NEEDS-HUMAN item there, never a silent choice.

## STOP discipline

Draft only until Check sign-off. A draft PR may be opened for CI. It must not be marked ready.
<!-- pdca:end child-1 -->

<!-- pdca:child child-2 -->
- **Slug:** custodian-readers-contain-oversized-values
- **Track:** <leave as is — `pdca split --accept` writes the parent's track in>
- **Defect:** the custodian's readers contain and report a row whose value they cannot decode, but
  they `?` a store that refuses to return it. So once stores refuse values over 100,000 bytes (#674,
  the last sibling), one oversized `inode:`, `pending:`, `orphan:`, `part:` or cursor row would fail
  every GC, restore, backfill, rebalance, reconstruction or retirement pass until a human repaired
  it.
- **Success criterion:** `crates/custodian/tests/oversized_value_readers.rs` passes, RED on this
  child's base and GREEN with the change. It drives the public entry points (`reconcile_step`,
  `backfill::reconcile`, `restore::reconcile_after_restore`, `desired_state`) over a test-local
  wrapper on in-memory redb that refuses values over 100,000 bytes with the typed error child-1
  added to `wyrd-traits`. It shows:
  (a) **equivalence:** for each changed reader, a run with an oversized row under key K gives the
  same contained / unresolvable / held / skipped result and counters as a run with a short
  undecodable value under K. Message text may differ;
  (b) **no healthy row lost:** healthy rows on both sides of the oversized one, in the same page or
  the same `scan`, are handled as before;
  (c) **protection:** an oversized owned entry whose key names its chunk holds that chunk whole; an
  oversized `part:` record makes the staged class incomplete;
  (d) **positions:** an oversized GC orphan, retirement or reaper cursor, owned-walk position or
  bookmark restarts its walk from the head and is replaced or cleared, as an unusable one is today;
  (e) **replaced or left records:** an oversized orphan-identity lap record or marker is replaced by a
  new lap, and an oversized mark on a position a committed object's move vacates does not stop it.
  Each case also runs on plain in-memory redb with 100,001 bytes that do not decode.
  `cargo xtask ci` is green.
- **Falsifiability:** RED on the plain cargo runner. The error type is already on this child's base,
  so the test compiles there, and each `?` lets the error end the pass. The plain-redb legs are
  green before and after; they become the live path when redb itself refuses. Readers with no public
  entry point are tested in their existing test modules, which C4-ci runs.
- **Production reach:** no shipped store raises the error yet; only the test wrapper does. The
  sibling that adds the contract clause wires in every store. Production behaviour is unchanged by
  this child.
- **Invariant to restore:** an oversized row never turns a contained row into a stall and never hides
  a healthy one, over every reader in `wyrd-custodian`. Sources: `docs/principles.md` §5 C-1;
  ADR-0045 decision 3 as the custodian applies it ("the stall decision 3 rules out",
  `crates/custodian/src/gc.rs:1996`); `scan_page` clause 4, no skipped key.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** on the wrapper store, seed two healthy committed objects with an oversized
  `inode:` row between them and run a GC step. It returns the store's error; with a short undecodable
  value there, it reports the row and goes on.
- **Scope:** how `wyrd-custodian`'s readers handle the typed error (Design §1-§6). / out of scope:
  the error type and the core readers (child-1); any store raising it, the contract text and the
  conformance suite (sibling); moving a reader between `scan` and `scan_page` (its snapshot must not
  change); making `draining_servers` report what it skips.
- **External dependencies:** none
- **Test file:** `crates/custodian/tests/oversized_value_readers.rs` (NEW, the patch's only added
  `*/tests/*.rs`)
- **Difficulty:** high
- **Do model:** opus
- **Citations expected:** path:line on the target branch for every change. Peer for the branch an
  oversized key must reach: `referenced_fragments`, `crates/custodian/src/gc.rs:1388-1408`.
- **Depends on:** child-1
- **Ordering note:** needs child-1's error type, and its resolver change, so that an oversized `seg:`
  row or root reaches the custodian as a `ChunkMapError`. Must land before the sibling that makes
  stores refuse.
- **Disposition hint:** new-feature

## Design

**The rule.** An oversized row takes the branch an undecodable value under the same key takes today,
and every admissible row of the read is handled as before. The typed error names each oversized key
and, for `scan` and `scan_page`, carries the read's other rows and the page's `next`. A reader that
stops on an undecodable value keeps stopping. Line numbers are `origin/main` `6f1e868`.

**§1. Whole-`scan` readers.** Handle the carried rows, and send each oversized key to its branch:

- the five `inode:` walks: `gc.rs:1388` (into `unresolvable`), `restore.rs:1399`, `backfill.rs:127`,
  `rebalance.rs:343`, `reconstruction.rs:686`;
- the `pending:` readers: `gc.rs:2006`, and `restore.rs:1551`, which also **holds** the key's chunk;
- `draining_servers` (`desired_state.rs:166`), which skips silently today and keeps doing so.

**§2. Paged walks.** `checked_page` (`gc.rs:2261-2296`) must hand oversized keys to its caller in
their place in the walk, and hold its budget and progress checks over the **merged** key sequence.
Logging and skipping there is not enough, because each caller needs the key for its own state. Its
callers:

- the staged class through `staged_page` (`gc.rs:1734`, `:1833`, `:1905`; rules at `:1561-1600`),
  and restore's (`restore.rs:1020`, `:1180`, `:1209`, `:1225`, `:1253`);
- the `orphan:` ledger (`gc.rs:2113`), and `marked_among` (`gc.rs:2318`), which asks only whether a
  key exists, so an oversized mark counts as marked;
- `reaper.rs:755`, `:844`, `:1229`, `:1289`, `:1334`;
- `retirement.rs:789`, `:905`, `:1280`, `:1293`, `:1312`; `retirement/marks.rs:246`, `:752`, `:1012`;
  `retirement/sessions.rs:280`, `:621`, `:950`, `:956`, `:975`;
- `orphan_identity.rs:1101`, `:1188`, `:1200`, `:1212`, `:1347`, `:1487`, `:1629`.

Several of these ask only "is there a row?" or delete by key. An oversized row is a row for them.
`retirement_owed` (`gc.rs:2029`) reads `scan_page` directly for the same question.

**§3. `get` readers.**

- Stored positions: `gc.rs:2085`, `retirement.rs:875`, `reaper.rs:812`, `sessions.rs:614`, `:647`.
  Take the unusable-position branch. The reaper's error arm holds and returns, so without this it
  would hold on every pass.
- Records that are classified when they do not decode: `premark.rs:164`,
  `reconstruction/staged.rs:342`, `marks.rs:250`, `:276`, `:301`, `:526`, `:734`, `restore.rs:1179`,
  `reaper.rs:506`, `orphan_identity.rs:432` and the gate at `:473`. Take the undecodable branch.
- `Observed` (`orphan_identity.rs:1894-1927`) remembers every row it hands out, so that a drop can
  require the exact bytes. It must remember the carried rows too.

**§4. Writes that need the refused bytes.** Three places put a precondition on the value they read. A
refused read has no bytes. The defaults below keep today's outcome, because waiting for a human would
be a state nothing exits (C-1). For plan review to confirm:

- *lap record and marker* (`orphan_identity.rs:568`, `:588`, `:611-614`, `:680`): leave out the
  precondition on the refused key only, and replace the record as today. The fence precondition stays,
  and every commit after the begin still requires this lap's own bytes. The begin comes before
  anything is judged. If a racing pass certified meanwhile, the cost is one extra lap.
  `06-runtime-view.md:96` promises that a restore landing mid-pass makes the pass write nothing. Argue
  in `build-notes.md` why that still holds for everything the pass judges, and add a seeded
  simulation leg to `crates/dst/tests/custodian.rs` for two passes racing over an oversized lap record
  (ADR-0009). If the argument fails, it is a NEEDS-HUMAN item.
- *a committed object's vacated mark* (`premark.rs:542`, `Vacated::Kept` at `:579`): go on with the
  move, leave the mark untouched, name it, and leave out its pin. Never overwrite it (ADR-0045
  decision 3). Withholding the move would leave a damaged chunk unrepaired for good.
- *an upload part's vacated mark* (`reconstruction/staged.rs:342`): withhold and name it, as the code
  and `06-runtime-view.md:88` already say for one that cannot be read.

`build-notes.md` opens with these three.

**§5. Audit.** `build-notes.md` lists every `get`, `scan` and `scan_page` caller in
`crates/custodian/src` that does anything with an unreadable value other than `?`, with its branch
for the typed error: contained, or stops as today. A missed reader is this change's main risk. A
reader that fits no rule is a NEEDS-HUMAN item there, never a silent choice.

**§6. Architecture document.** Update `docs/design/architecture/06-runtime-view.md` in the same PR
(`AGENTS.md`, "Docs currency") where this child changes what it says: at least `:96`, for a lap record
or marker the store refuses. `:33`, `:82` and `:88` already state the rules this child keeps.

## STOP discipline

Draft only until Check sign-off. A draft PR may be opened for CI. It must not be marked ready.
<!-- pdca:end child-2 -->

<!-- pdca:child child-3 -->
- **Slug:** metadata-read-value-ceiling
- **Track:** <leave as is — `pdca split --accept` writes the parent's track in>
- **Defect:** a `MetadataStore` read hands its caller a value of any size. FoundationDB refuses
  values over 100,000 bytes on write, but redb has no limit and TiKV's is far higher, so one corrupt
  or hostile row is copied whole into every reader's heap. No caller can prevent it: a length check
  can only run after the copy.
- **Success criterion:** (a) on redb, a value of 100,001 bytes is refused by `get`, by `scan` over
  its prefix and by `scan_page` over its prefix, each with the typed error naming the key, while a
  value of exactly 100,000 bytes round-trips byte-identically. RED on this child's base, GREEN with
  the change. (b) The new conformance clause (Design §3) passes on every implementation `run_all`
  drives in `cargo xtask ci`: redb plain, and redb, sim-TiKV and sim-FDB under madsim. (c) The
  plain-redb legs of `crates/core/tests/oversized_value_readers.rs` and
  `crates/custodian/tests/oversized_value_readers.rs` (from child-1 and child-2) still pass, now that
  redb really refuses. (d) `cargo xtask ci` is green.
- **Falsifiability:** (a) goes RED on the plain cargo runner against
  `RedbMetadataStore::in_memory()`: redb accepts the value on commit and today's reads copy it out
  with no length check (`crates/metadata-redb/src/lib.rs:205`, `:217`, `:282`). (c) goes red if any
  containing reader was missed. The live FDB and TiKV conformance runs are env-gated and skip without
  a cluster (`WYRD_FDB_CLUSTER_FILE`, `WYRD_TIKV_PD_ENDPOINTS`), so those legs are off-Check. Their
  code is built here; say in `build-notes.md` what exercised it.
- **Invariant to restore:** no read returns a value over the ceiling, on any implementation, and a
  healthy key beside an oversized one is still delivered exactly once. Source: the trait's operational
  envelope, which already says a backend's limits "surface as `Err`"
  (`crates/traits/src/lib.rs:1326-1335`), and `scan_page` clause 4.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** on in-memory redb, commit a 100,001-byte value under `p:k`, then `get`, `scan` and
  `scan_page` it. All three return the value.
- **Scope:** the contract clause, its implementation in every backend and simulated store, and the
  shared conformance clause (Design §1-§4). / out of scope: reader changes (child-1 and child-2; a
  reader they missed is a finding to report, not to patch quietly); a byte budget on `scan_page`
  (follow-up issue); any write-side change; changing return types; redb's own transient page read;
  the coordination stores.
- **External dependencies:** none
- **Test file:** `crates/metadata-redb/tests/value_ceiling.rs` (NEW, `#![forbid(unsafe_code)]`, the
  patch's only added `*/tests/*.rs`). The error type and constant are already on this child's base,
  so the test may downcast. It must not name anything this child adds.
- **Difficulty:** high
- **Do model:** opus
- **Citations expected:** path:line on the target branch for every change. Peer for a shared clause:
  `contract_scan_page_limit_bounds_the_page` and `run_all`,
  `crates/metadata-conformance/src/lib.rs:1176`, `:1526-1548`.
- **Depends on:** child-1, child-2
- **Ordering note:** last of three, and the only one that changes production behaviour. Its PR must
  not merge before the other two: without them every containing reader stops on an oversized row.
- **Disposition hint:** new-feature

## Design

**§1. The contract clause** (`crates/traits/src/lib.rs:1247-1294`, plus the envelope prose at
`:1326-1335`, which now states the ceiling as contractual beside the `scan` cap and termination). The
constant and the typed error exist already.

- `get` of an oversized value is the typed error naming the key.
- `scan` meeting oversized values is the typed error carrying every oversized key and every
  admissible row, all from the one consistent cut (clause 4). It stays complete or fails loudly
  (clause 5). The `scan` cap counts oversized rows as rows, and `ScanCapExceeded` takes precedence.
- `scan_page` is the typed error carrying the page's admissible rows, its oversized keys and its
  `next`. The page rules hold over the **merged** key sequence: at most `limit` keys, in order,
  strictly after `after`, `next` the last merged key or `None`. A walker resumes from the carried
  `next` and loses no healthy row.
- A backend may refuse the value on **write** instead. The read clause then holds with nothing to do,
  provided the refusal is definite (§3).

**§2. Per store.**

- **redb** (`crates/metadata-redb/src/lib.rs:200-291`): check the length on the borrowed bytes before
  copying, so an oversized value is never copied, returned or accumulated.
- **TiKV** (`crates/metadata-tikv/src/lib.rs:1155`, `:1183`, `:1275`): TiKV stores values this large,
  and the client has already received the bytes, so the check runs on receipt. It bounds what is
  returned and accumulated. `scan_page` fills one page from several chunks; the counting rule holds
  across them.
- **FDB** (`crates/metadata-fdb/src/lib.rs:1794`, `:1831`, `:1898`): it cannot store one. Add the read
  check anyway, so the store holds the clause itself and not through its server's configuration. The
  refusal is final, never retried.
- **Simulated stores** (`crates/dst/tests/support/mod.rs`): each holds the clause, by refusing on
  write or on read.

**§3. Conformance.** One new clause in `run_all`, so every driver picks it up:

1. Commit keys A < B < C under one prefix in one batch. Then commit ceiling + 1 bytes under K, with
   A < K < B, **alone in its own batch**.
2. Whatever that commit returned, `get(K)` is `Ok(None)` or the typed error naming K, never
   `Ok(Some(_))`.
3. If it returned `Ok`: `get`, `scan` and `scan_page` are each the typed error naming K. `scan`
   carries exactly A, B, C. A `scan_page` with `limit` ≥ 4 carries A, B, C and the right `next`. A
   walk with `limit` = 2, resumed from each `next`, delivers A, B and C once each and names K once.
4. If it returned `Err`: that counts as a refusal only if it is **definite**. The same batch must
   return `Err` a second time, and the reads must show K absent (`scan` is A, B, C) or the typed error
   as in step 3. A commit error alone proves nothing, since it can mean the write was applied.
5. A value of exactly the ceiling round-trips byte-identically wherever it is accepted.

Mark the clause `PROVISIONAL(#674)` beside its definition. ADR-0044 requires that of a shared clause
whose decision is not ratified, and this one rests on the issue alone. The marker does not make the
clause optional.

Show that the clause can fail: a deliberately broken store in the suite's existing
`crates/metadata-conformance/tests/demonstrated_red.rs`.

**§4. Fallout to expect.**

- Existing tests that read an over-ceiling value back through redb now fail and must be updated. One
  is known: `crates/core/src/metadata/placement_move.rs:457-480` takes a whole-store `scan(b"")`
  around an oversized row. List each in `build-notes.md`. Never weaken what a test asserts.
- Comments that say this bound is still missing need correcting: `crates/core/src/metadata/resolve.rs`
  `:24-32` and `:218-222`.
- The living architecture document changes in the same PR (`AGENTS.md`, "Docs currency"):
  `docs/design/architecture/05-building-block-view.md:262` describes the store's read surface and
  needs the refusal, and `06-runtime-view.md:31` says a value's size is bounded only by "each
  backend's native value limit", which stops being the whole story.
- TiKV is a stood-down fallback (ADR-0042, #443): keep it buildable and holding the clause, and add
  nothing more there. FoundationDB is the production store.
- Not bounded, and the contract text should say so: redb reads a row's pages before its length is
  visible, and the TiKV client receives the value first. One bad row costs one transient read, not a
  retained copy per reader.
- Stores in the field: none. 0.1 Alpha is not tagged.

At sign-off, file the `scan_page` byte budget as a follow-up issue, and ask whether
`draining_servers` should report the rows it skips.

## STOP discipline

Draft only until Check sign-off. A draft PR may be opened for CI. It must not be marked ready.
<!-- pdca:end child-3 -->
