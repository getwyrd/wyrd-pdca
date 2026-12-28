Assets and boundaries: published documentation JavaScript integrity; CDN, local cache and `MERMAID_JS` bytes → build output → readers' browsers (supply chain). No storage-runtime assets or boundaries change.

- Threat-model currency — `docs/publishing/tools/render_site.py:604` and `docs/publishing/tools/render_site.py:613` add a committed-digest check for all three Mermaid sources, but `docs/design/architecture/14-threat-model.md:116` (§14.5 Supply-chain compromise) and `docs/design/architecture/14-threat-model.md:160` (§14.7 Supply-chain) omit this mitigation and its tests. Record the documentation-publishing boundary, rejection/recovery behavior, and `xtask/tests/docs_render_mermaid_digest.rs:231` regression coverage in those living sections. This is a documentation update, not a weakened defence or an absent test.

No defence-weakening findings. The renderer publishes the same bytes it verified (`docs/publishing/tools/render_site.py:620`), rejects mismatched overrides/downloads, and checks replacement downloads before caching them. The diff adds no external dependencies or workflow permissions. Tests cover refusal across all three sources, valid inputs, and cache disappearance (§14.6–§14.7).

Read-only review of the target, `SECURITY.md`, applicable ADRs, patch and frozen gate evidence; no builds or tests run. `gate-logs/C4-verify.log` records 10 passing tests with the fix and six failures without it; `gate-logs/C4-ci.log` records a successful full documentation render.

<!-- pdca:leaf-complete -->
