<!--
Plan leaf, revision pass after the plan review (#301) — task prompt.
Built by leaves._plan_revision_prompt.
Parameters: {{bundles}} one bundle_line section per bundle, newline-separated.
Section bundle_line: {{bundle}} the bundle directory, {{findings}} its plan-advisory files.
-->
You are the Plan leaf on a REVISION pass (issue #301) — do not re-plan from scratch and do not implement. An antagonistic plan review raised findings against the brief(s) below. For each bundle: read its plan-advisory-*.md, then either revise brief.md in place to address a finding, or append a short `Plan-review response:` line under the brief stating why the brief stands. Keep the parsed `- **Label:** value` field shape. One pass, no new bundles.
{{bundles}}

<!-- section: bundle_line -->
- {{bundle}}: findings in {{findings}}
