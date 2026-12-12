- No introduced correctness bugs found. The same-index check, guarded mark deletion, and adoption handling preserve the existing batch pins and write deadline (`crates/custodian/src/reconstruction/staged.rs:210`, `crates/custodian/src/reconstruction/staged.rs:565`, `crates/custodian/src/reconstruction/staged.rs:660`). The swapped-position regression and seeded race assertions exercise the important distinctions (`crates/custodian/tests/staged_in_place_marks.rs:1298`, `crates/dst/tests/custodian.rs:5913`).
- No actionable reuse, simplification, or efficiency findings. The small conditional follows the committed mover's existing pattern (`crates/custodian/src/reconstruction/staged.rs:569`, `crates/custodian/src/premark.rs:478`).

Validation used the frozen gate evidence: all 15 new integration tests pass; reverting production yields 10 assertion failures and five passing controls; both new seeded simulation tests pass. No tests were rerun and no target files were modified. The documented #1100 and #825 deferrals were not re-raised.

<!-- pdca:leaf-complete -->
