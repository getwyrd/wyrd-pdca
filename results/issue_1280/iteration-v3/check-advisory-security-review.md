Assets: metadata/namespace, commit authority, lease/fence state, fragment lifetime and audit output; boundaries: gateway (L1) ↔ namespace/metadata (L2/L4), maintenance/GC ↔ metadata.

No security findings. No adverse security effect or threat-model update required by this diff was identified.

- Refused values remain occupied or unreadable: `crates/core/src/inode_alloc.rs:327`, `crates/core/src/write.rs:927`, `crates/server/src/container_delete.rs:210`. Retirement still preserves every fragment's grace mark, asserted by the exact-set regression at `crates/core/tests/oversized_value_readers.rs:1244` (§14.5 Premature GC; §14.5 A write racing a bucket's deletion; §§14.6–14.7).
- Named reads retain binding confirmation and restart on changed records; a refused root cannot produce a successful answer (`crates/core/src/metadata/resolve.rs:970`, `crates/core/src/metadata/resolve.rs:996`). The new refusal/rebinding cases complement the existing isolation tests (§14.5 A name's id issued again; §14.7).
- The new error's formatting omits stored values (`crates/traits/src/lib.rs:372`), with a sentinel regression at `crates/traits/src/lib.rs:2318` (§14.4 Information disclosure). No dependency, build-script, CI-action, TLS or credential-handling changes appear in the diff.

Reading review only; no builds or tests run. Frozen C4 evidence reports the oversized-value, name-binding, bucket-delete and restore-gate tests passing. The separate T4 correctness findings retain uncertainty rather than weaken a defence; this advisory does not override them or gate acceptance.
<!-- pdca:leaf-complete -->
