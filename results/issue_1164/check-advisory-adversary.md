# Adversarial review — issue 1164 (`deny-unmaintained-scope-all`)

**Verdict: I could not refute the fix.** I re-ran the evidence on the production path myself, including on the cargo-deny version CI actually resolves (0.22.3), and attacked the helper, the comments and the gate rollup. Only one gate-process claim needs a human decision. Everything else held.

- **Red→green of the test, re-run (could not refute).** In a scratch copy of `$PDCA_TARGET`, `cargo test -p xtask --test fdb_harness the_shipped_artifact_wall_carries_no_off_by_default_backend_exception` passes on the patched tree. It goes RED with the pre-fix `deny.toml`/`deny-all-features.toml` (`git stash` of the two configs only), failing at `xtask/tests/fdb_harness.rs:1339`. I also broke `deny.toml:86` and `deny-all-features.toml:62` one file at a time, with the other file left correct. Five breakages per file: line removed, commented out, set to `"workspace"`, set to `"transitive"`, and moved under a new `[graph]` table after `[advisories]`. All ten runs are RED and name the broken file. Commenting out `unsound = "all"` at `deny.toml:78` or `deny-all-features.toml:54` is RED as well. The commented-out variants are exactly the ones the old raw `cfg.contains` would have passed. The test reads the real configs through `read()`; it does not check a mirror or a copy.
- **Production-path red→green on cargo-deny 0.22.3 (could not refute; the brief's "deferred off-Check" claim is now shown locally).** I built cargo-deny 0.22.3 (released 2026-12-03, the latest 0.22.x) from crates.io into scratch. Then I ran it `--offline` against advisory-db pinned at `40f5be6fb12e…` (2026-10-28), the brief's pin:
  - **Default wall, before the fix:** `advisory-not-detected` for RUSTSEC-2025-0141 and RUSTSEC-2026-0543.
  - **Default wall, patched:** only RUSTSEC-2026-0543.
  - **All-features wall, before the fix:** `advisory-not-detected` for RUSTSEC-2025-0134, RUSTSEC-2025-0141 and RUSTSEC-2026-0543.
  - **All-features wall, patched:** only RUSTSEC-2026-0543.
  - All four runs end in `advisories ok`.
  - **Patched default config with `ignore = []`:** `error[unmaintained]: Bincode is unmaintained … RUSTSEC-2025-0141`. So under 0.22, `all` really does surface the transitive crate.
  - **Falsifiability (a) on 0.20.2:** reproduces as briefed (`workspace`: 0141 + 0543; `all`: 0543 only).
  - The remaining 0543 warning is the brief's declared out-of-scope pin artefact.
- NEEDS-HUMAN [human] — **`check-gates.json` rolls up `"overall": "pass"` although the gating C4-ci row is `unverifiable` (7200 s timeout).** `gate-logs/C4-ci.log:3430-3439` shows the run hung in `cargo test --workspace`, in `crates/server/tests/request_capacity_planes.rs` (five tests running for more than 60 s). That was before the xtask tests and before any `cargo deny` step. So no Check gate ever ran the deny walls, and the brief's "Deny walls" success criterion had no gate evidence in this bundle. The rollup overstates what was verified. This is not a refutation of the fix:
  - the hanging test is in a file this diff does not touch (the diff is two TOMLs plus `xtask/tests/fdb_harness.rs`), so it looks like an environment fault;
  - C4-verify ran `cargo test -p xtask` green;
  - I reproduced both walls on 0.20.2 and 0.22.3 above.

  A human should decide whether to accept with C4-ci provisional or re-run it. The C4-ci steps that never ran are the rest of the workspace tests, deny for licenses/bans/sources, machete and conformance.
- **Comment accuracy after the iteration-1 carry-forward (could not refute).** The comments at `deny.toml:79-85` and `deny-all-features.toml:55-61`, and the test comment and messages at `xtask/tests/fdb_harness.rs:1314-1345`, now say that `workspace` means DIRECT dependencies of our crates. That matches cargo-deny 0.22.3's own filter (crate source `src/advisories.rs`, the `Scope::Workspace` arm): a hit counts only if one of the crate's direct dependents is a workspace member. Its CHANGELOG puts the default flip in 0.22.0 (PR#924), as the comment says. `cargo tree -i <crate> --all-features --target all` confirms each waived crate sits at depth 2 or more:
  - bincode ← madsim ← wyrd-dst / madsim-etcd-client / …
  - chrono ← madsim-tonic ← wyrd-proto / wyrd-chunkstore-grpc
  - rustls-pemfile ← tonic 0.10.2 ← tikv-client 0.4.0 ← wyrd-metadata-tikv

  So "TRANSITIVE, deeper than that" holds. No stale "only our own crates" wording remains anywhere else in the repo. The #1166 fail-open is the single line the carry-forward asked for, and it is a settled deferral, so I don't re-raise it.
- **False-accept attacks on `advisories_scope_is_all` (`xtask/tests/fdb_harness.rs:1233-1251`) (could not refute).**
  - Duplicate key: `unmaintained = "all"` followed by `unmaintained = "workspace"`. The helper returns true on the first line, but cargo-deny 0.20.2 refuses the config (`failed to parse config … duplicate key: unmaintained`), so the wall fails closed.
  - Valid TOML spellings the helper doesn't parse (`[ advisories ]`, `'all'`, quoted keys, top-level dotted `advisories.unmaintained`) make the test reject a correct config. That direction is fail-closed (a red test), not a silent pass.
  - Comment stripping can't eat the inspected value, because the four valid scope values contain no `#`.
  - I found no config text the helper accepts while cargo-deny would run with a scope other than `all`, apart from a multi-line string literal carrying the line, which is contrived.
- **Informational only, not a refutation and not routed back.** The self-check at `xtask/tests/fdb_harness.rs:1350-1390` tests value strictness only against `"workspace"`. I compiled a standalone copy of the helper and changed its comparison to `v.trim() != "\"workspace\""`. That regression passes every synthetic case and both real configs, but it accepts `unmaintained = "none"`, which turns the scope off entirely. C5-mutants cannot see this, because cargo-mutants does not mutate `tests/*.rs` (`gate-logs/C5-mutants.log`: "No mutants to filter"). Adding `"none"` to the reject list would close it. The brief's self-check spec (commented out / absent / `"workspace"` / other table) is met as written, and today's helper correctly rejects `"transitive"` on the real configs, as verified above.
- **Rubric and scope sweep (nothing to raise).** No `toml` dev-dependency was added. The checks stay in the existing test function and loop. No `ignore` entry and no workflow was touched. None of the rubric's recurring defect classes (protocol input, grammar strictness, serialization identity, transactions, await discipline, probes, test fidelity, workflow edits) applies to a cargo-deny config plus a static test. Docs currency is not triggered, because the change adds no port, API operation, RPC, CLI flag or persisted field.

<!-- pdca:leaf-complete -->
