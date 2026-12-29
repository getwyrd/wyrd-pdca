# Build notes: issue 562 / custodian-reconnects-peer-down-at-boot (iteration 4)

Line numbers are on the patched tree. The base is `origin/main` at `40298bb`.

**The production code is the same as last round.** The one item sent back asks for a history check, not
a code change. I did that check on the real history and corrected two test comments. The reviewer
cannot confirm the check from its bundle, so **the item will probably come back however often this is
rebuilt**. It needs you to clear it.

## The item sent back: prior art

**Result: no earlier attempt, merged, open or rejected.** The brief's claim holds. The reviewer sees one
synthetic commit; the worktree has the full history (1,438 commits, not shallow).

| Looked at | Found |
|---|---|
| Commit messages on every ref that contain 562 | None about this issue |
| Merged commits that add or remove `connect_fleet` (`git log -S`) | 8. They built, moved or reused it; none dials again |
| Commits on unmerged refs that do the same | 2, both early copies of merged work (#450, #461) |
| Every ref's server source, for a re-dial | Only the old comment "`connect_fleet` never re-dials" |
| Pull requests that mention 562 or `connect_fleet` | 8, all merged, none about this |
| Pull requests closed without merging | 30: 27 dependency bumps, #336 and #400 (documents), #647 |
| #647, segmented chunk maps | Does not touch `crates/server/src/custodian.rs` or the role |
| Open pull requests | 2 dependency bumps |
| Issue #562 | Open; its timeline links no pull request |

To check it yourself, run `git log --all -S'connect_fleet' --oneline -- crates` in the target checkout,
and search the repo's pull requests on GitHub for `is:pr is:closed is:unmerged`.

(Last round's notes said 28 of 31 were bumps. GitHub's search counts #1093, which was merged.)

## The defect and the change

`connect_fleet` logged a D server that was down at startup and returned only the ones it reached (base
`crates/server/src/custodian.rs:271-284`). Nothing after that knew the missing one existed, so GC's
whole-fleet gate stayed shut for good, and its fragments counted as confirmed gone.

- `connect_fleet` (`custodian.rs:328`) returns two lists: the servers that connected, and those that did
  not (`AbsentDServer`, `:246`). Every endpoint is in exactly one of them.
- Each pass first dials the absent ones again, all at once, and moves each that connects into the fleet
  (`redial_absent`, `:277`, called at `:883`). Those still absent are added to `unreachable` (`:888`).
- `cmd_custodian` hands the second list to the loop (`cli/custodian_role.rs:373`, `:505`).
- Each dial has its own timeout (`:258`), because the gRPC client's covers the TCP connect only.
- `docs/design/architecture/06-runtime-view.md:47` and `:130` describe the new behaviour.

GC's whole-fleet gate (`:1033`), the failure when no server is reachable at startup, and the restore
one-shot's refusal are unchanged.

**New this round:** two comments in `crates/server/tests/custodian_gc.rs` (`:527`, `:1556`) still
described the old behaviour. The last review noted the first; I found the second by searching the repo.

## Decision for you: health probes get slower in one case

The brief asks me to say so if the change makes the serial health probes worse. In one case it does. A
server that was down at startup and comes back **hung** (it accepts connections but never answers)
counts as connected, so every pass then waits out its health probe, one such server after another.

The last review measured it with three such servers and a two-second timeout: passes came 7 s apart,
against 1 s on the base. I did not repeat that. GC stays paused in both, so nothing unsafe happens, and
a server that hangs mid-run already costs the same today.

I left it because the brief puts the probe order out of scope and the carry-forward holds this decision
for you. There are two ways to close it, and I found no issue that asks for either:

- Probe inside the dial, so that a server counts as connected only once it answers. About five lines in
  `AbsentDServer::dial`. It covers this case only, and also changes what counts as reachable at startup.
- Run all the health probes side by side. This also covers servers that hang mid-run.

## Evidence

Run this round on the final tree:

- `./engine/xtask.sh ci`: all checks passed. That includes both simulation tests and the unit test.
- `run-verify.sh`: PASS. 6 tests ran, and 4 of them fail without the fix. I ran the project's script on a
  clone in my scratch directory.
- Clippy with `tikv,etcd`, and with `fdb`: clean. The last review noted that no gate compiles the
  FoundationDB arm. Both arms are compiled, not run.
- `cargo fmt --check`, and a gitleaks scan of the patch (the tool the commit hook runs): clean.

| Leg of the new test file | Base | With the fix |
|---|---|---|
| (a) garbage reclaimed after the late server answers | red: never dialed again | green |
| (a) two servers return one after the other | red: the first is never taken back in | green |
| (b) chunk reported unreachable, not lost | red: "DATA IS LOST" | green |
| (c) drops again after it reconnected | red: never taken back in | green |
| (d) dials do not add up | green, as the brief expects | green |
| restore one-shot refuses a partial fleet | green | green |

### Refuting the tests

- **(a) Genuine red? Yes.** With only the production files reverted, 4 of the 6 legs fail, for the reasons
  above. The simulation and the unit test use the new signatures and cannot build on the base, so for
  those the fix was broken on purpose. I repeated the first row's binary test this round; the rest is
  from earlier rounds, on the same production code.

  | Broken on purpose | Simulation | Unit test | Binary test |
  |---|---|---|---|
  | `break` after the first server connects | red | red | red |
  | absent servers not counted as unreachable | red | green | red |
  | GC gate compares with the connected servers only | red | green | red |
  | dials one after the other | red | red | red |
  | never dialed again | red | green | red |
  | the fence lets a deposed role through | red | green | green |
  | the dial has no timeout of its own | green | red | not run |

- **(b) Production path? Yes.** The binary test runs the built `wyrd custodian` on redb over real gRPC,
  against the production `DServer` role. The simulation runs the real `connect_fleet` and run loop; only
  the D servers and the network are modelled.
- **(c) Fixture includes the fault? Yes.** The down servers are configured endpoints that refuse or never
  answer. Leg (d) checks that the startup dials ran out their timeouts.

## Alternatives ruled out

- **A lazy gRPC channel** that reconnects by itself: about 10 lines, and it fixes (a) to (c). But the dial
  then happens inside the health probe, and those run one after the other, so three down servers cost
  three timeouts, which (d) forbids.
- **A store wrapper that dials when first used:** about 60 lines of forwarding, with the same problem.
- **A background task per absent server:** it would not hold a pass up at all, but it adds shared state
  and task lifetimes. Dialing at the start of the pass meets the brief's bound.

The price of the chosen shape is a new argument, so 13 existing test calls in five files gain a line.

## Also worth knowing

- **Possible conflicts.** The patch edits existing test files the brief does not name:
  `crates/dst/tests/custodian.rs`, `crates/custodian/tests/multipart_session_terminal.rs`, and
  `custodian_day_one.rs`, `custodian_gc.rs`, `closed_write_path.rs`, `s3_bucket_delete.rs` and
  `multipart_reaper_tombstone.rs` in `crates/server/tests`. It also edits comments in
  `crates/custodian/src/reconstruction.rs`. "Shares no file with another bundle" may not have counted
  these.
- **The first dials at startup** still run one after the other. The first pass then dials the absent
  servers again at once, so with a server that never answers, the first repair pass starts up to one
  connect timeout later than before (10 s by default).
- **More log lines:** one per down server per pass, beside the existing "gc pass deferred" line.
- **Older behaviour, not changed:** a queued chunk stored without redundancy (`EcScheme::None`) is always
  reported as lost, even when its server is only unreachable
  (`crates/custodian/src/reconstruction.rs:1000`). Being down does not queue such a chunk, so this patch
  does not make it more likely.
