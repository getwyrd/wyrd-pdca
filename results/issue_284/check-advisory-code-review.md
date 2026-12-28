No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified.

Reviewed the renderer changes, including template substitution (`docs/publishing/tools/render_site.py:174`) and attribute decoding (`docs/publishing/tools/render_site.py:614`), the regression fixtures (`xtask/tests/docs_render_raw_html.rs:335`), and the CI filter (`.github/workflows/ci.yml:76`). Citations refer to the read-only target source.

The frozen gate evidence records eight regression tests passing, with six failing when the production fix is reverted. Additional read-only checks passed for ordinary Markdown and URLs, template substitution and slot compatibility, and all four required CI filter cases. The full Cargo suite was not rerun.

<!-- pdca:leaf-complete -->
