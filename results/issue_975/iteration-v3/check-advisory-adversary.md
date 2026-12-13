# Adversarial review — issue 975 (iteration 3)

The test holds up: it is red under the brief's negation and green with the fix, and it runs the production GC. The doc does not hold up yet. One sentence still makes the claim the brief bans. One new sentence makes a claim the code does not support. The `gc.rs` citations still point at the wrong lines on this target.

## Findings

- NEEDS-HUMAN [impl] — `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1473-1475` still says, unqualified: "So every mark this protocol writes has a deleter whether or not its position is ever written". This closes the very paragraph whose sweep the patch qualifies. It contradicts residual (1), which the patch states 20 lines earlier at `0016:1449-1453` (the owned-staging walk's marks over never-written positions are "kept, not swept") and again at `0016:1664-1667`. It also fails the brief's acceptance check ("none says an event-carrying fragment-less mark is deleted on the deadline"). It slipped past because none of the brief's grep words appear in it. The code cites this exact sentence as the source for "nothing else would ever delete one" (`crates/custodian/src/gc.rs:977`, as `0016:1406-1408` on the base). Fix: give it the same #975 qualifier the other sweep sentences got. The owned-staging walk's marks have no deleter until #1225.

- NEEDS-HUMAN [impl] — `0016:1453-1457` (new text) says a teardown's marks over committed `part:` records are swept once the obligation drains, and that "no late landing is possible there, since a `part:` record commits only after every write of its chunk was answered `Ok`". That is false for writes made *after* the record committed. Here is a concrete case:
  1. A session is `Open@E` and its committed part's chunk C is missing fragment C:1 on server 1.
  2. The staged re-place rebuilds C:1 **in place** on server 1. Its pre-mark batch deletes any mark there and writes none (`crates/custodian/src/reconstruction/staged.rs:17-19`). It then sends `put_fragment` with deadline `t + W_write`, and the publication straddles that deadline.
  3. The client Aborts. The adoption loses, and the fragment "is marked by the fence's own drain" (`staged.rs:65-67`) with the session token `s:<id>:<E>`. The drain then deletes the `part:` record.
  4. The obligation drains. GC's `draining-retirement` arm stops keeping the mark (`gc.rs:1037-1043`), and the sweep deletes it once it is past the late-write deadline.
  5. The straddling publication lands with no mark and no record, and GC keeps it forever.

  `gc.rs:979-988` names exactly this: a write "that may still be unsettled there is … such an in-place repair's". The patch's own `0016:1435-1438` concedes the general case, so `:1455-1457` contradicts it within 20 lines. The headline exceptions also put the in-place leak "outside multipart's writers" and under #1100 (`0016:877-878`, `0016:1135-1137`). But #1100 as the code defines it covers only an unreference stamped *before* the in-place batch (`gc.rs:276-285`, `staged.rs:49-54`). This case is a post-fence drain mark, stamped after the batch. Fix: drop the absolute at `:1455-1457`, or name the staged in-place re-place as the exception. Then check that the #1100 attribution is right, or file this case on #1225.

- NEEDS-HUMAN [human] — The new `gc.rs` citations in 0016 still don't match `$PDCA_TARGET`. This is the third round with this finding, and nothing moved. The patch adds the following, each with what the line on this target actually holds:
  - 15× `gc.rs:1084-1087` for the `event-may-await-write` arm. Here those lines are `commit_sweep`'s "An `Err` ends the pass" doc. The arm is at `gc.rs:1044-1047`.
  - 5× `gc.rs:1077-1083` for the drain arm. It is at `:1037-1043`.
  - 4× `gc.rs:1012-1028` for the late-landing trade. It is at `:983-988`.
  - `:1002-1039` for the rules. They are at `:962-999`.
  - `:1063-1090` for the arms. They are at `:1020-1050`.
  - 2× `:805-813` for the `within-grace` check. On this target that is the expired-pending `None` arm. The check is at `:767-772`.

  The citations below line 302 (`:60-62`, `:277-285`, `:287-302`) are correct. The brief, written against `6a34d54`, uses the same `1084-1087`, but this target is "pre-fix base 01d4403". So the builder and the harness are probably reading different `gc.rs` revisions. A human should confirm which base the PR merges onto. Then either re-locate the citations or re-run Check on the right base. A fourth Do round on its own will likely repeat this.

- NEEDS-HUMAN [human] — The patch adds about 108 net lines in the middle of 0016. That moves roughly 646 `0016:N` line citations (N ≥ 874) in `.rs`/`.md` files outside 0016, by between 5 and 108 lines. 185 of them cite the base range 1340-1599 alone. Before the patch they matched: I sampled `crates/core/src/multipart/commit.rs:5` (`0016:1420-1431`, the post-staging refusal rule) and `knobs.rs` (`0016:1466`, the `MAX_MAP_CHUNKS` row). The ones that cite the passages #975 corrects now point at unrelated text:
  - `gc.rs:60` (`0016:1359-1408`), `gc.rs:264` (`:1551-1576`) and `gc.rs:977` (`0016:1406-1408`, which now lands on the iteration-12 deadline paragraph);
  - `crates/core/src/multipart/stage.rs:37` (`0016:1555-1557`, which now lands on a failure-table header) and `stage.rs:50` (`0016:1549-1552`);
  - `crates/chunkstore-fs/src/lib.rs:400` (`0016:1557-1564`) and `:415` (`0016:1547-1550`).

  No gate checks these citations. The brief puts production files out of scope. So whether to re-point them here (comment-only edits), file a follow-up, or accept the drift is a scope call for a human.

- Gate evidence, not a defect: T4-batch-review reports 3 passes with "NO FINDINGS", each using 329–696 reasoning tokens on a 485-line diff that still has the first three findings above. Don't count that `pass` as evidence the doc is accurate. C4-verify's "green-only" result fits the brief's posture, but the reason it gives is wrong: the test is not "co-located with the fix", because there is no production fix to revert. I reproduced the red myself (below).

- Minor, no action needed: the new leg advances by `LATE_WRITE_DEADLINE_MILLIS` (imported at `multipart_session_terminal.rs:127`). The file's other legs use the local `LATE_WRITE` constant, "stated here" (`:148`, used by E3 at `:1769`). That is two names for one value in one file. It does not change the result.

## What I tried and could not break

- **Red→green, re-run at `$PDCA_TARGET` (copy in scratch).** On the patched tree, E2, E3 and the new leg pass. With the `event-may-await-write` arm removed (`gc.rs:1044-1047`), the new leg fails at `multipart_session_terminal.rs:1806`: "the walk's mark over FragmentId { chunk: 24007, index: 3 } on 3, with nothing under it, survives the setup's past-grace pass". That matches the corrected doc comment at `:1791-1794`, so the round-1 comment finding is fixed. The original E2 (`:1753`) and E3 still pass under the negation, so the new leg pins something E2 did not.
- **Production path.** GC runs through the production `reconcile_step` (`:969`), and the walk runs through the deployed drain. The late landing at `:1827` is a direct insert into the test fleet, not a straddling `put_fragment`. That is fine, because the property pinned is GC retention, not the store's timing.
- **The long passes.** Reading the code, `:1814-1825` are not dead weight. A regression that keeps event marks only until some longer deadline would get past the setup capture but fail the byte-identical check.
- **"An attempt compensates only after every fragment write answered `Ok`"** (`0016:1675-1682`). This holds for client attempts. The chunk-bound break (`stage.rs:2104-2106`) comes before `stage_chunk`, so no write goes out past the bound, and any write error stops staging without compensating.
- **Other citations** match the target: `traits/src/lib.rs:1128-1141`, `chunkstore-fs/src/lib.rs:367`/`:403`, `retirement/sessions.rs:89-90`, `metadata/orphan.rs:119-126`, `premark.rs:497-510`, `stage.rs:40-56`/`:122-135`, `retirement.rs:183-188`, `AGENTS.md:196`, and `gc.rs:60-62`/`:277-285`/`:287-302`.
- **The risk-register row** (`10-quality-risks-glossary.md:45`) is accurate as worded. It names the owned-staging walk's marks, not "every event-carrying mark".

<!-- pdca:leaf-complete -->
