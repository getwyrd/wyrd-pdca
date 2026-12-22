- **Slug:** custodian-readers-contain-oversized-values
- **Track:** alpha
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
- **Depends on:** 1280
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
