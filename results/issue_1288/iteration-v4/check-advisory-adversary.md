# Adversarial review: issue 1288, iteration 3

**Verdict: I tried to refute the fix and could not.** No builder-fixable defect found. One question for the human, and two notes that need no rebuild.

## Finding

- NEEDS-HUMAN [human] — `crates/core/src/write.rs:487`, `crates/server/src/lib.rs:483-484`: a removal that is **slow** rather than failed can still produce the symptom of #1288. The write awaits the removal before it answers. **Failing case:** on TiKV, the publishing commit answers `Committed`, then the region that holds the `pending:` keys loses its leader. The removal may take up to the store's 50 s default deadline (`crates/metadata-tikv/src/lib.rs:181`). An S3 client with a shorter read timeout, for example 30 s, gives up on a PUT that has landed and may send it again over a later write. This comes from reading the code; I did not run it on TiKV, and no test here covers a slow removal. It is not a regression: the base waited just as long. The patch says so openly (`docs/design/architecture/06-runtime-view.md:38`, "sets no limit of its own"). Decide whether that is acceptable for closing #1288, or whether a follow-up should bound the wait or answer first. It may repeat one of the three deferred findings, which I cannot see.

## Notes, no action asked

- `crates/core/src/write.rs:494` logs only the error's top line (`error = %error`). Before the patch, the S3 front door logged this same failure with its full `cause_chain` (`crates/gateway-s3/src/error.rs:145`). **Case:** a TiKV transport error while the removal takes its locks (`crates/metadata-tikv/src/lib.rs:1463`) would now read "gRPC error: transport error", without the underlying reason. FoundationDB errors and `CommitUnknownResult` keep their code or detail in the top line. Other warnings in the server crate log the same way (`crates/server/src/container_delete.rs:335`), so I do not think it is worth another round.
- `check-gates.json`, row `C5-mutants`, is still pending. When it runs, a clean result will say nothing about `release_published` itself: the generated mutant that empties the function does not compile, because unused variables are errors in this workspace. I mutated it by hand instead; see below.

## What I attacked, and what held

- **Red to green, reproduced in a scratch copy.** With production reverted, 5 of 7 tests fail, each because the write answered the injected error for an object that is there. With the fix, all 7 pass. The two (e) tests are green on both sides, as the brief asks. 25 repeat runs gave no failure.
- **Production path.** The tests drive the real `Gateway`, the S3 front door through a stock SDK, and the two core functions. Only the metadata store's answers are scripted (`crates/server/tests/published_write_release_fault.rs`).
- **Could the test pass for the wrong reason?** Four hand-made mutants were all caught: `release_published` does nothing, no empty-object guard, the gateway drops the error without a warning, and a wrong entry count. A narrow `cargo mutants` run over the changed functions gave 8 mutants: 2 caught, 6 that do not compile, 0 missed.
- **A removal that answers `Conflict` and is dropped silently** (`release` ignores the outcome). Not reachable: the removal has no preconditions, and the store contract forbids `Conflict` for such a batch. TiKV returns an error instead (`crates/metadata-tikv/src/lib.rs:1463`).
- **Another error after the publishing commit.** None found in `commit_written`, `put_object`, `stream_publish`, the copy handler or the two core functions. All three production calls that followed a publishing commit with `release(...)?` are converted (`crates/server/src/lib.rs:483`, `crates/core/src/write.rs:698`, `:771`).
- **The text on what becomes of a leftover entry** (`crates/core/src/write.rs:464-481`, `docs/design/architecture/06-runtime-view.md:36-38`). I checked it against `crates/custodian/src/gc.rs` and `crates/custodian/src/restore.rs`, and it holds. The remaining cleanup and the race with a moved fragment are tracked in #1301 and #1314, so I treat them as settled.

<!-- pdca:leaf-complete -->
