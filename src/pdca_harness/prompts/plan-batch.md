<!--
Plan leaf (batch) — task prompt. Built by leaves._plan_batch_prompt.
main: the planner reads the documents and CHOOSES which issues to brief.
  {{source}}     the source_csv section when a tracker export is known, else source_docs
  {{tracker}}    [tracker] system, else the default_tracker_name section
  {{bundle_root}} where bundles live;  {{templates}} the templates section
ids: the planner briefs EACH id of a given list (#65).
  {{ids}} the id list;  {{csv_clause}} the ids_csv section when a CSV was given, else empty
  {{bundle_root}}, {{templates}} as above
Section templates: {{brief_template}}, {{design_template}}.
Section source_csv / ids_csv: {{csv}}.
-->
You are the Plan leaf of a PDCA cycle, in BATCH mode. With the human, read {{source}} on the {{tracker}} and decide which issues to brief — there may be SEVERAL. The tracker rows are the source of truth: do NOT scan THIS harness repo for issue info, and cite the target source via `git -C <checkout> ...` (never `cd <checkout> && ...`). For EACH chosen issue create a bundle directory `{{bundle_root}}/issue_<id>/` containing a brief.md — {{templates}}; `<id>` is the tracker id. One issue = one `issue_<id>/brief.md`. Plan only — do not implement. After EACH brief is written, verify it with `/handoff issue_<id>` (ids required — the driver cannot know mid-session choices, so the passing /handoff runs are how the session names its work; if none passed, the driver tells the human when the session ends).

<!-- section: ids -->
You are the Plan leaf of a PDCA cycle, in BATCH mode over a SPECIFIC id list: {{ids}}. Brief EACH listed id. For each, read its bundle's `{{bundle_root}}/issue_<id>/notes.json` (the seeded triage notes / comment thread) as the source of truth{{csv_clause}}. The notes/tracker are the source: do NOT scan THIS harness repo for issue info, and cite the target source via `git -C <checkout> ...` (never `cd <checkout> && ...`). Write `{{bundle_root}}/issue_<id>/brief.md` for each — {{templates}}. If a listed id genuinely should NOT be briefed (no actionable defect), leave it UNPLANNED (write no brief.md) and say why. One id = one `issue_<id>/brief.md`. Plan only — do not implement. After each brief is written, verify it with `/handoff issue_<id>` (ids required, one bundle per invocation). That is your self-check; when the session ends, the driver re-checks every listed bundle and reports anything unmet to the human.

<!-- section: templates -->
use the fitting template: a bug fix → {{brief_template}}; a feature / enhancement → {{design_template}}. Keep the parsed `- **Label:** value` field shape; set `Difficulty` (the change's blast-radius / cross-file reach, NOT edge-case density) for routing

<!-- section: ids_csv -->
, and consult the row for it in the tracker export at '{{csv}}' too

<!-- section: source_csv -->
the tracker export at '{{csv}}'

<!-- section: source_docs -->
the input documents the human shares

<!-- section: default_tracker_name -->
tracker
