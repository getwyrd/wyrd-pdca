No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found in this diff.

Reviewed the patch against the read-only target source and frozen gate evidence, including atomic installation, segment encoding and drain compatibility, Complete refusal handling, batch limits, and regression assertions. The frozen logs report CI passing, all 15 regression tests passing (9 failing without the fix), and 100% coverage of instrumentable changed lines. Tests were not re-run for this advisory review.

<!-- pdca:leaf-complete -->
