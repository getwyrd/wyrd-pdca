# Build notes — issue 1083 / orphan-identity-cleanup-gate (iteration 2)

Withheld from the reviewer. Base: `739c67f` ("pdca-integrate: issue_1019" on `48057b1`). Every
`path:line` is on the patched tree unless it says `base` or `v1` (iteration 1's
`iteration-v1/patch.diff`, the lines the carry-forward cites).

The brief is unchanged and so is the design: one private module (`crates/custodian/src/orphan_identity.rs`),
GC's gate arm, the cleanup riding the retirement leg, and the marker seeded in the existing suites.
This iteration fixes the five sign-off items, closes the surviving mutants the carry-forward names
plus most of the rest of iteration 1's 40, and fixes one more defect found on the way (the lap
record's size bound, below).

## What the change is (unchanged from v1, lines refreshed)

| Piece | Where | What |
|---|---|---|
| The gate | `crates/custodian/src/orphan_identity.rs:313` (`gate`) | Open only when `custodian:orphan-identity:marker` decodes (`Marker::decode` `:258`), names the current restore-fence generation (absent `mpufence` = 0; `read_fence` `:280`, `valid_marker` `:297`), and `now ≥ certified_at + grace`. An unreadable fence record closes it (`fence-generation-unreadable`, `:320`). |
| GC reads it | `crates/custodian/src/gc.rs:497-507`, `:516`, `:581-582` | Once per pass, two keyed reads; a closed gate named once per pass (`emit_identity_gate_closed`, `gc.rs:2473-2485`). |
| GC holds | `crates/custodian/src/gc.rs:700-709` | New first arm of the mark match: `Reclaiming`/`Stamped` while the gate is not `Open` → held, `orphan-identity-unproven`. |
| The cleanup | `orphan_identity.rs:922` (`reconcile`), `:957` (`Pass::run`) | One bounded pass of the lap. |
| Dispatch | `crates/custodian/src/retirement.rs:602-615` (`run`) | Last in the retirement leg, both arms of `reconcile_step`. |
| Module | `crates/custodian/src/lib.rs:27` | `mod orphan_identity;` |
| Widened | `gc.rs:1437`, `:1466`, `:2066`; `retirement.rs:1077` | `pub(crate)` only. |
| Docs | `docs/design/architecture/06-runtime-view.md:84` | The GC-section paragraph; two sentences added this iteration (below). |
| CLI usage | `crates/server/src/cli.rs:508` | The one-shot's exit statuses now name the cleanup (new this iteration). |

## The carry-forward, item by item

### 1. Same-upload exemption narrowed to what the obligation's payload owes

v1 (`v1 orphan_identity.rs:1150`, `:1509`) exempted **any** staged record of the mark's own session
while the own obligation was present. The sign-off reproduced the hole: a session-token mark over a
`part:` record of the same session that the obligation's payload does not name survived as "left",
so the marker certified and a later Complete supersede reclaimed 60 s inside grace.

- `Evidence::own_staged` (`orphan_identity.rs:397-417`) still keeps the first own-session record
  apart, but now **per scope** (`note_staged` `:1245-1285`): a second own-session record of
  another scope (an owned entry beside a part, two parts) goes to `Evidence::staged`, a staged
  namer like any other. One constant per position remains (P2 holds).
- `judge_one` (`:1640-1656`) reads the own obligation as before (one keyed read, counted) and
  decodes its payload; the own-session record is the obligation's own naming **only if**
  `owes(&payload, record)` (`:892-908`): an `sidx:` entry only under `{session}`, `part:` *n* only
  under `"parts":"all"` or a set holding *n* (`staged_scope` `:874-890`). Otherwise, or if the
  payload does not decode, the mark blocks (`drain-mark-also-named-elsewhere`).
- Staged-over-pending precedence is untouched: without an own obligation present, an
  own-session record is a staged namer and blocks (`:1657-1660`).
- Tests:
  - `j6_a_drain_mark_over_a_staged_record_its_payload_does_not_owe_blocks`
    (`crates/custodian/tests/orphan_identity_cleanup.rs:2085`) is the sign-off's shape.
    - Setup: a stale structured mark whose token is a per-part `{chunks}` obligation of the very
      session that stages the position (token `s:<id>:…`), owing unrelated chunks. The mark sits
      on a position of that session's part 1.
    - Every lap blocks naming `part:` and writes no marker; GC past every grace keeps the
      fragment.
    - Then the drain discharges that obligation; still blocked ("staged outranks").
    - Then a real Complete publishes and the records drain retires the part: dropped under
      `inode:200`, marker written.
    - A second Complete supersedes; GC before the drain reclaims nothing, and full passes reclaim
      only past the drain's and the marker's grace.
  - Its partner `j6_a_drain_mark_over_a_part_its_own_obligation_owes_is_left` (`:2155`) pins the
    exemption's other side. The root flip's `{parts}` obligation owes part 1, and its drain's mark
    over that part record, held mid-drain, is left and certifies, so in-progress session drains do
    not block.
  - Payload scopes (`{session}` vs `sidx:`, `{parts}` set/all vs `part:` *n*, `{chunks}` owing
    nothing) are unit-tested:
    - `a_session_payload_owes_only_the_staged_records_its_scope_names` (`orphan_identity.rs:2520`);
    - `an_own_session_record_is_kept_apart_once_per_scope` (`:2579`).

Ruled out: dropping the exemption entirely. That is the literal "staged ⇒ block" reading v1
started from, under which every in-progress session drain blocked the lap (the session-terminal
suites went `Blocked` until the drain finished, v1 notes point 3); the brief requires those to
certify. Cost of the chosen fix: one obligation decode
per own-obligation judgment (no extra read: the value was already fetched), and `staged_scope` +
`owes` (~35 lines).

### 2. Lap checkpoint validated at decode; a damaged one restarts the lap

v1's `Lap::decode` (`v1 :731`, `:749`) accepted `Judge { next > len }`, which finished the window
unjudged and could certify. It also accepted a staged range under no or an unparsable session,
which panicked at `v1 :1104` on every pass.

- `Window::consistent` (`orphan_identity.rs:800-865`, called from `Lap::decode` `:755`) checks
  ADR-0045 style, at decode:
  - Non-empty positions.
  - Evidence that fits its mark:
    - `own` only for a mark with a token;
    - `own_staged` only for a session token;
    - a committed namer is an `inode:` root;
    - another namer is a `retire:bytes:` obligation.
  - A phase a pass reaches:
    - `Staged{None, _}` only with `Done`;
    - a listing cursor under `mpu:`;
    - an `Sidx`/`Part` range only under a session key that `parse_mpu_key` accepts, with its
      cursor inside that session's `sidx_range`/`part_range`;
    - committed and pending cursors and walks under their prefix;
    - a walk after its cursor, with a table count exactly for a committed root, and its cursor
      inside the group's `seg:` range;
    - `Judge{next}` with `next < len`.

  A lap that fails any of these does not decode, so `resume` restarts it, named
  `unreadable-lap-record` (`:1038-1041`).
- The `expect` in `staged` (`:1207`) stays. Decode now guarantees a range is begun only under a
  parsable session (the in-pass path sets one before it begins a range, `:1190-1198`), so the
  `expect` states an invariant rather than trusting stored bytes. Ruled out: a runtime `match`
  that restarts the lap from inside `staged`. It would duplicate the decode check at a second site
  and leave a "can't happen" branch the mutants gate cannot reach.
- Tests:
  - Through the production resume path, `k2_a_damaged_lap_record_restarts_the_lap_and_never_certifies_past_its_marks`
    (`orphan_identity_cleanup.rs:2875`) hand-encodes lap records (`lap_record` `:2842`; the file
    reaches the lap by key bytes only) and runs passes. Each holds a window of one stale mark on a
    committed object's fragment. Cases:
    - a valid control (the start phase, as a pass stores it: resumes, no restart, dropped);
    - a judgment cursor at the window's end (`Judge{1}`), and one past it (`Judge{2}`);
    - an owned-entry range under no session;
    - a range under the unparsable session `mpu:zz`.

    Each damaged case must restart (`unreadable-lap-record`), never panic, and judge the mark
    afresh, with no marker written over it; then a Complete supersede and GC before the drain
    reclaim nothing.
  - Unit tests: `a_lap_round_trips_byte_for_byte_and_refuses_what_it_did_not_write`
    (`orphan_identity.rs:2218`, every stored phase incl. mid-`sidx:` and mid-pending-walk) and
    `a_lap_decode_refuses_every_window_no_pass_stores` (`:2289`: 15 damaged phases, no marks, one
    mark held twice, a mark past the window's bound, 4 damaged evidence shapes).

### 3. The surviving-mutant gaps the carry-forward names

| v1 survivor | Now | Leg that kills it |
|---|---|---|
| `pinned` → `Default` (`v1 :1694`) | `pinned` `:1837` | `t_a_restore_between_the_reads_and_the_certification_leaves_no_marker` (`:3366`): a production `reconcile_after_restore` lands between the certifying pass's reads and its commit (store-wrapper hook `before_lap_write`, fired on the batch that puts the marker); the certification must lose and write **nothing**. `k2_a_pass_whose_lap_moved_under_it_writes_nothing` (`:2940`): 800 marks; another full `reconcile_step` runs (and certifies) between a pass's reads and its lap persist; that persist must lose, so no lap/position sits behind the marker. |
| `{parts}`-only / session-only obligation with no `mpu:` record (`v1 :1368`, `\|\|`→`&&`) | `pending` | `k1_an_obligation_owing_an_unlisted_sessions_records_keeps_the_marker_unwritten` (`:2723`): `{"session":true}` and `{"parts":[[1,1]]}`, each Blocked, named, no marker; certified once removed. |
| `seg:` index guard (`v1 :1282`) | `segments` `:1407` | `k1_a_gap_in_a_segmented_roots_segments_keeps_the_marker_unwritten` (`:2686`): segment 0 of a real segmented root removed → Blocked, segment 1 named, no marker. |
| resume mid-`sidx:` (`v1 :735`, Sidx decode arm) | `Lap::decode` | `p1_a_reading_that_ends_inside_an_owned_entry_range_resumes_there` (`:3226`): page cap 1, 300 owned entries, the first pass stops inside the range; the next resumes there (no restart) and certifies. |
| resume mid pending seg walk (`v1 :621`, count arm) | `Dec::seg` `:610` | `p1_a_reading_that_ends_inside_a_pending_generations_segments_resumes_there` (`:3264`): fillers sized from a probe pass so the budget ends inside a segmented generation's `seg:` range; resumes there. |
| `names` → `true` (`v1 :1753`) | `names` `:1895` | `r_a_namer_moving_before_the_drop_reads_it_again_unsettles_the_drop` (`:2342`): store hook `at_get` runs a production supersede at the drop's re-read of `inode:175`; the drop must not be sent and the mark is named unsettled. |

### 4. No page re-fetch after a segmented root

v1 re-read the class page from `after` after every segmented root's walk (`v1 :1245`, `:1415`). Now
`committed` (`:1299-1380`) and `pending` (`:1455-…`) keep the rest of the page in memory
(`rest: Option<(IntoIter, bool)>`, `:1309`). The walk breaks out of the `for … in page.by_ref()`
on a segmented record, and the page is consumed after the walk ends. Only a pass whose budget ends
**inside** the walk re-reads that page on the next pass, from `after`, which is the stored cursor.
Cost: ~10 lines per class. Tests: `j1_a_committed_segmented_reference_drops_the_stale_mark`
(`:1580`) adds a flat root after the segmented one with a second stale mark, and asserts both
dropped and the certifying pass read the `inode:` class's one page once (`pages_of` `:1566`).
`j2_…` (`:1615`) adds a `{chunks}` obligation after the segmented generation; same assertion for
`retire:bytes:`.

### 5. The reaper one-shot's exit behaviour: kept, pinned, documented

Behaviour unchanged: `--reap-abandoned-uploads` runs the record-only retirement leg, which runs the
cleanup, so the one-shot reports `BLOCKED` and exits non-zero while the cleanup is blocked.

- Test: `the_one_shot_runs_the_orphan_identity_cleanup_and_fails_while_it_is_blocked`
  (`crates/server/tests/multipart_reaper.rs:1044`), through the real binary.
  - Setup: one grace record and a garbage `inode:777`.
  - Two one-shots: each `BLOCKED`, non-zero, stderr names `orphan-identity-unreadable-record` and
    `inode:777`, no marker.
  - After the record is removed: satisfied, exit 0, marker written.
  - The usage test now also requires the phrase "orphan-identity cleanup".
- Docs: `06-runtime-view.md:84` ("— the operator's metadata-only `--reap-abandoned-uploads`
  one-shot included, which therefore reports partial while a lap is under way and, until the
  marker is written, exits non-zero whenever the cleanup is blocked …"); `cli.rs:508` usage line.

## Beyond the carry-forward

- **`LAP_VALUE_MAX` was not a bound (a real defect, fixed).** v1's formula (`v1 :211`) counted two
  backend-length keys for the class reading. A committed or pending reading stores three: its
  cursor, its segment walk's record, and the walk's cursor (`Phase::Committed{after, seg: SegWalk{record, after}}`,
  each decoded up to `LEDGER_KEY_MAX_LEN`). The largest record the codec writes inside its decode
  bounds is 97,341 bytes; v1 claimed ≤ 87,359.

  It still fit under `MAX_VALUE_BYTES = 100,000` (and `persist`'s ceiling guard `:1816-1820`
  restarts anything larger), so nothing broke at runtime. But the module doc (`:166-168`) claims
  the bound, and `WINDOW_MARKS` is sized by it.

  Fixed formula: `orphan_identity.rs:213-218` (= 97,364, const-asserted ≤ `MAX_VALUE_BYTES`
  `:227`). Pinned by `the_lap_bound_holds_the_largest_record_the_codec_writes` (`:2468`), which
  builds that largest record and asserts it ≤ the bound and within 32 bytes of it. That also kills
  the 16 v1 survivors in the constant arithmetic.
- **`canonical_u64` removed** (`v1 :266-277`). `Marker::decode` (`:258-268`) parses leniently and
  the existing re-encode identity check refuses every non-canonical spelling (`03`, `+3`,
  overflow, whitespace: unit test `:2115`). Removing the redundant helper removes its two
  equivalent survivors.
- **The other v1 survivors**, each now killed by an assertion:
  - `Namer::of` `&&`: unit test `a_namer_is_kept_only_while_both_its_keys_are_short` `:2447`.
  - `Dec::bytes` `>`: round-trip at `NAMER_KEY_MAX`, refuse at +1.
  - Position order `<`, and `&&` with the bound: "one mark held twice" and "past the window's
    bound" decode cases.
  - `Named::finish`, both directions:
    - W2 asserts one `orphan-identity-unnamed` per pass with `named = 16`;
    - J7 asserts none when nothing overflowed.
  - `emit_certified`:
    - G3 asserts one `orphan-identity-certified` with `landed = true` and the instant;
    - the restore race asserts `landed = false`.
  - `emit_unusable_position`: W1 asserts one per restart, with the key length.
  - `emit_fence_unreadable`: new leg
    `k1_an_unreadable_fence_record_holds_every_marked_fragment_until_repaired` (`:2766`).
    - A certified marker, then garbage at `mpufence`, clock past every grace.
    - GC keeps everything and names `fence-generation-unreadable`.
    - The cleanup answers `Blocked`, names the fault once, and touches neither the marker nor the
      lap.
    - Once the record is removed, GC reclaims.
  - The `resume` guards (`v1 :949`, `:967`, `:969`):
    - new leg `w1_a_position_the_walk_could_have_ended_a_window_on_resumes_the_lap` (`:3080`) — a
      canonical mark key whose mark is gone, and a malformed key of exactly
      `LEDGER_KEY_MAX_LEN = 10,000` bytes still in the ledger, each resumed with no restart;
    - W1 gains the case "a key the store holds outside the ledger" (`LAP_KEY` itself), which must
      restart.

### Mutants I expect to survive (equivalent or unreachable), for the C5 reader

- `persist` ceiling guard `lap_bytes.len() > MAX_VALUE_BYTES` (`:1816`), `>`→`>=`/`==`: unreachable
  for any lap within the decode bounds, which `LAP_VALUE_MAX` now provably caps at 97,364 <
  100,000. It fires only for a key longer than `LEDGER_KEY_MAX_LEN` on a backend that accepts one.
  Kept as the backstop the module doc promises.
- I did not re-run cargo-mutants over the whole diff here (v1's run took 2 h on the gate host).
  Every survivor listed in `iteration-v1/gate-logs/C5-mutants.log` was either removed with its
  code (`canonical_u64`, the v1 page re-read) or given a leg that the demonstrated-reds harness
  below shows red.

## Design questions the sign-off left to the builder

1. **Store-size lap cost — kept.** A window re-reads every class, so a lap reads about
   `⌈marks / 32⌉ × (⌈inodes / 256⌉ + ⌈obligations / 256⌉ + staged pages + seg pages)` pages, at
   ≤ 256 reads a pass. Example: 100k marks over 1M inodes is ≈ 3,125 windows × ≈ 3,900 pages ≈
   12M reads ≈ 48k passes.
   - It is one-time: once certified a pass costs 2 reads, and it recurs only after a restore
     opens a new fence generation.
   - The window cannot simply grow. Its evidence is carried across passes in the one lap record,
     and 32 positions × 1,789 B is already 57 KB of the 100 KB ceiling (`LAP_VALUE_MAX`, above).
   - Growing it means evidence across several records, or a judged-per-class scheme. That is a
     design change for the human or a follow-up, not this slice.
2. **Reaper one-shot exit status — kept, pinned** (item 5).
3. **Marker validity across a custodian rollback — kept, not addressed in code.** The marker is
   tied to the restore-fence generation only.
   - A rollback of the custodian to a pre-#1083 binary ignores the marker; that GC runs ungated,
     the base behaviour.
   - A roll-forward finds the marker still valid. Any stale marks created in between, by writers
     that do not name their event, would be judged as on the base.
   - Fixing it needs a writer-epoch in the marker (a 0016-level change, out of scope by the
     brief's "no edit to proposal 0016").
   - Operationally: delete `custodian:orphan-identity:marker` after such a rollback and the
     cleanup walks again. Flagged here for the human; not added to the docs, because the right
     place is the 0016 / ops runbook.

## The test — `crates/custodian/tests/orphan_identity_cleanup.rs` (new, 41 tests)

As in v1:
- Every pass is `reconcile_step` with the deployed contexts, over `RedbMetadataStore::in_memory()`
  (with `with_scan_cap(n)` where a leg says so) behind a wrapper.
- Production writers are `write_new_object`, `commit_overwrite`, `md::unlink`, `create_session`
  and `complete_upload`; restores are `reconcile_after_restore`.
- The cleanup's records are reached by key bytes only, so the file compiles on the base.

New wrapper hooks (`:328-345`):
- `at_get` runs a production writer at a keyed read under a prefix after the window read (the
  `names` race).
- `before_lap_write` runs one just before the certification's or the persist's batch commits (the
  `pinned` races).

New `World` helpers run a production post-restore pass (`restore_outside`) or a whole other
`reconcile_step` (`pass_outside`) from inside a hook.

New legs this iteration:
- J6 same upload ×2;
- R namer moved;
- K1 seg gap, unlisted session and unreadable fence;
- K2 damaged lap and lap moved;
- W1 resumable positions;
- P1 mid-`sidx:` and mid pending seg;
- T restore between reads and certification.

Strengthened legs: J1 segmented, J2, G3, J7, W1, W2, T-between. Unit tests in the module (they
need its types): K4, P2, the marker and lap codecs, the payload scope, `Namer`, and the lap bound
(9 total).

The DST deferral is stated in the module doc (`orphan_identity_cleanup.rs:46-49`) and at the drop
(`orphan_identity.rs:1670`, `// deferred: #660`).

### Red → green

- **Base red (C4-verify shape), run this iteration.** Every tracked file reverted to `739c67f`,
  `orphan_identity.rs` moved out, the new test kept. The file compiles against the base and
  **40 of 41 fail**; G1, G2 flat and G2 segmented fail with `(0, FragmentId { chunk: 1000000,
  index: 0 }) was reclaimed` (the live gap). The one green on base is
  `w1_a_position_the_walk_could_have_ended_a_window_on_resumes_the_lap`. It asserts an absence
  (no restart from a usable position), and the base has no lap to restart. It guards the fix
  against over-eager restarts rather than reproducing the defect; mutants K14/K15 below show it
  binds.
- **Green**:
  - `orphan_identity_cleanup` 41/41;
  - module unit tests 9/9;
  - `multipart_reaper` 14/14.
- **Demonstrated reds.** Each mutation was applied to the fixed tree, the named leg run, and the
  file restored; harness at `$PDCA_SCRATCH/pdca-builder-1083-mut2/run*.py`. All red:

| # | Mutation | Leg | Red on |
|---|---|---|---|
| 1 | gate `None => Gate::Open` | G1 | `… was reclaimed` |
| 2 | staged namer removed from the block | J3 | marker written |
| 3 | whole-chunk namer removed from the block | J4 | marker written |
| 4 | `reclaiming` blocks only on staged/whole | J5 | marker written |
| 5 | own-obligation block without "another obligation" | J6 | marker written |
| 6 | drop without the namers' pins | R | `complete: the drop lost` |
| 7 | `unreadable` does not taint | K1 | `inode` case satisfied |
| 8 | any `orphan:`-prefixed position accepted | W1 | `orphan:~`: no restart |
| 9 | position = last judged mark, not window end | W2 | `pass 2: the position did not move` |
| 10 | `spend` always succeeds | P3 | `pass 0: 380 reads` |
| 11 | marker read without its generation | T | `… was reclaimed` |
| 12 | gate's grace zeroed | J5a | `finished … before … + grace` |
| 13 | committed read before staged | R2 | `mpu:: the writer ran` |
| 14 | block only when staged and not committed | J3b | marker written |
| A | own-session record exempt whatever the payload | J6 same upload | marker written |
| B | `consistent` → `true` | K2 damaged | judgment cursor at the end: certified |
| C | `pinned` → `Default` | T-between / K2 moved | `the loser wrote nothing` / `no lap behind the marker` |
| D | listed check `\|\|`→`&&` | K1 unlisted | `{"session":true}` not blocked |
| E | `seg:` index guard → true | K1 gap | not blocked |
| F | `Sidx` decode arm deleted | P1 mid-`sidx:` | restart `unreadable-lap-record` |
| G | pending walk count arm deleted | P1 mid seg | restart |
| H | `names` → `true` | R namer moved | `no drop sent` |
| I | page re-read after a segmented walk | J1 seg, J2 | `read the committed class's one page once` |
| Jb | second own-session scope ignored | unit `an_own_session_record_…` | assert |
| 13b | committed before staged (start + transitions) | R2 | `mpu:` |
| K1 | marker decode without re-encode check | unit marker | `{"generation":03,…}` decoded |
| K2 | lap bound counts two class keys (v1) | unit lap bound | `97341 > 87359` |
| K3 | lap bound `+ 1`→`* 1` | unit lap bound | `97341 > 97332` |
| K3b | lap bound over-stated | unit lap bound | `97940 over-states 97341` |
| K4/K4b | `Dec::bytes` `>`→`>=` / `==` | unit round-trip | assert |
| K5/K6 | position order `<=` / `\|\|` bound | unit decode | `one mark held twice` |
| K7 | `Namer::of` `&&`→`\|\|` | unit namer | `a record past the bound` |
| K8 | `finish` emits with nothing unnamed | J7 | `every event named, none summed` |
| K9 | `finish` never emits | W2 | `the rest summed once` |
| K10b | certified never named | G3 | `[]` |
| K11 | certified named landed regardless | T-between | `named as lost` |
| K12b | unusable position never named | W1 | `named once` |
| K13b | fence fault never named | K1 fence | `[]` |
| K14 | canonical-position guard false | W1 resumable | restart on a gone mark |
| K15 | position length `<=`→`<` | W1 resumable | restart at 10,000 bytes |
| K16/K17 | position `&&`→`\|\|` (prefix / presence) | W1 | `orphan:~`: no restart |
| K18 | gate open on unreadable fence | K1 fence | `… was reclaimed` |

(J, K10, K12 and K13 as first spelled removed a call and left dead code, a compile error under the
workspace's `-D warnings`. They were re-spelled with an unreachable guard, same semantics.)

### Refute my own test

- **(a) Genuine red?** Yes.
  - Base: every changed file reverted to `739c67f` and the module removed, with the new test
    kept. The file compiles and 40/41 fail, G1/G2 with "was reclaimed" (the base reclaims the
    stale-marked prior after a Complete supersede, `gc.rs:702` / `:768-774` base). The one base
    green is the W1 resume guard, explained above.
  - Each of the 45 mutations above (C run against two legs) turns its leg red for the named reason.
- **(b) Production path?** Yes.
  - Every pass is `wyrd_custodian::reconcile_step` with the deployed contexts. GC reads the gate
    inside `gc::reconcile`; the cleanup runs inside `retirement::run`.
  - Writers, restores and the racing passes (`pass_outside` is another `reconcile_step`) are the
    production functions; the store is real redb.
  - Damaged laps go through the real `resume` (the file plants bytes at the lap key); it never
    calls the decoder directly.
  - The one stand-in, as in v1, is "drain held off": `retire:` pages hidden from the drain's walk
    only, never from the cleanup's.
  - The reaper leg runs the real `wyrd` binary (`CARGO_BIN_EXE_wyrd`).
- **(c) Fixture includes the fault?** Yes.
  - J6 same-upload is the sign-off's reproduction: the own session's part the payload does not
    owe, then a real Complete and GC past every grace.
  - The races put the real writer between the cleanup's read and its commit.
  - K1 plants each unreadable record, the segment gap, the unlisted session's obligation and a
    garbage fence. K2 plants each damaged lap. W1 plants each position.
  - P1 sizes its fillers from a probe pass, so the budget really ends inside the range.

## Existing tests touched (unchanged from v1 except the reaper file)

Each plants `{"generation":0,"certified_at_millis":0}` at the marker key (or lets the cleanup
certify), so GC judges marks as on the base from one grace window after 0; every clock there is
far past that. No gate weakened.

- `crates/custodian/src/reaper/tests.rs`; `crates/custodian/tests/` `gc.rs`,
  `gc_delete_backstop.rs`, `gc_ledger_walk.rs`, `gc_mark_sweep.rs`, `gc_reclaim_intent.rs`,
  `gc_telemetry.rs`, `multipart_retirement_drain.rs`, `multipart_retirement_marks.rs`,
  `multipart_session_terminal.rs`, `restore_reconcile.rs`, `segmented_map_reconstruction.rs`,
  `segmented_map_repoint.rs`, `staged_protection.rs`, `staged_repair.rs`.
- `crates/dst/tests/support/mod.rs` (`seeded`), `crates/dst/tests/custodian.rs`.
- `crates/server/tests/custodian_gc.rs`, `multipart_operator_abort.rs`.
- `crates/server/tests/multipart_reaper.rs`: v1's `certified` seeding, plus this iteration's new
  one-shot test, usage-phrase assertion and module-doc bullet.

## Self-review against the target's rubric (`AGENTS.md`, *Review rubric & protocol*)

- **One clock:** unchanged. The marker instant comes from the reconstruction context's clock, and
  GC compares it with `now_millis` from the same loop clock.
- **Narrow seams:** no new public API. The test hooks live in the test's own store wrapper.
- **Decode validation:** the lap is now validated structurally at decode (item 2). The marker
  decode keeps its identity check; the stored position is validated before use.
- **No DST-reachable globals:** none added.
- **`forbid(unsafe_code)`:** in the new test file. No `unsafe` anywhere.
- **Docs currency:** the runtime-view paragraph gained the one-shot sentence and "a stored lap
  that is not one a pass could have written". The module docs were updated for the payload-scoped
  exemption (`Evidence` `:397-417`, `note_staged` `:1240-1244`), the page reuse
  (`committed` `:1306-1308`) and `consistent` (`:801-814`). `LAP_VALUE_MAX`'s doc now says what
  it counts. CLI usage was updated.
- **Recurring defect classes checked:**
  - absent records (fence, marker, lap, position): each named or defined;
  - exact-byte preconditions on every write: drop, certify, persist;
  - every read counted against the stated bound (P3 unchanged: the new obligation decode reads
    nothing);
  - no unbounded memory: evidence is per position and constant, kept keys are capped.
- **Deferrals settled:** seeded Tier-0 DST is the brief's out-of-scope item (#660), marked in code
  at `orphan_identity.rs:1670` and in the test module doc. `review-rejected.md` in the bundle
  records the decision for v1's three T4 TEST-GAP/DST findings (anchors `orphan_identity_cleanup.rs:1998`
  and `orphan_identity.rs:1540` in v1), one line per current race site, after the 1013 precedent.
  It records nothing else: all four v1 BUG findings are fixed above.

## Gates run locally

- **Full gate:** `./engine/xtask.sh ci` (the project's `cargo xtask ci` on the worktree) on the
  final tree, after every edit and `cargo fmt --all`.
  - Result: **"xtask ci: all checks passed", exit 0**, no failed test anywhere.
  - Coverage: typos, docs lint and `render_site --check`, the guards, fmt check, clippy for the
    workspace and for `wyrd-dst` under madsim, build, every workspace test (including
    `the_one_shot_runs_the_orphan_identity_cleanup_and_fails_while_it_is_blocked` and the new
    module unit tests), machete, the cargo-deny checks, conformance vectors, statics/deploy
    guards, and `cargo test -p wyrd-dst`.
  - Log: `$PDCA_SCRATCH/pdca-builder-1083-mut2/xtask-ci-2.log`. A first full run before the last
    round of survivor-closing edits also passed (`xtask-ci.log`).
- **After the base-red revert and restore** (tar restore + `touch`, diff hash compared): the
  restored tree's `git diff 739c67f` is byte-identical to before. Re-run:
  `orphan_identity_cleanup` 41/41 and module unit tests 9/9.
- **Patch:** `patch.diff` = `git diff 739c67f` plus the two new files. It applies with
  `git apply --cached --check` to a throwaway index of `739c67f`, and applied there it leaves
  nothing to diff against the worktree (it reproduces the tree exactly).
  `engine/scripts/run-verify.sh --classify patch.diff` → `ADDED_TEST
  crates/custodian/tests/orphan_identity_cleanup.rs` (+ `CRATE` custodian, dst, server).
- **The target's pre-commit hooks** (`.pre-commit-config.yaml`): `gitleaks` on both new files and
  on the whole patch, clean. No machine-local files: the patch touches only `crates/**` and one
  docs file.
- I did not run the full `run-verify.sh` (C4-verify). It checks out into the shared
  `../wyrd-verify` worktree, outside my write roots; the base-red leg above reproduces its shape
  in place.
- No external dependency beyond the brief's list was needed.

## Scratch left for the harness

Under `$PDCA_SCRATCH` (`/var/tmp/pdca/wyrd-pdca-0b1bd2ee/issue_1083/`), left for the harness sweep
(no rm-style cleanup by me):
- this iteration's `pdca-builder-1083-mut2/` (harness `run.py`, `run3.py`, `run4.py`, `m3.py`,
  `m4.py`, logs, both `cargo xtask ci` logs);
- `pdca-builder-1083-apply2/` (the throwaway index for the apply check);
- `pdca-builder-1083-basered/` (the pre-revert backup tar, the moved module and `base-red.log`);
- iteration 1's `pdca-builder-1083-*` dirs (incl. the 3.1 GB `-dst-target`).

Nothing was written outside the worktree, the bundle and `$PDCA_SCRATCH`.
