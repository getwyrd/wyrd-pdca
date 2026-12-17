<!--
Publish leaf (Check's closing step) — task prompt. Built by leaves._publish_prompt.

Parameters in main:
  {{issue_id}}     the bundle id (issue_<id> without the prefix)
  {{bundle}}       the bundle directory
  {{bundle_name}}  the bundle directory's name (issue_<id>)
  {{target}}       the brief's repo + branch target
  {{pr_template}}  path to templates/pr-description.md.tpl
  {{trailer_line}} the trailer_line section when an issue trailer is configured, else empty
  {{link_clause}}  the link_clause section when a tracker link can be built, else empty
  {{grounding}}    the grounding_copy section ({{copy}}: the disposable clone) or grounding_none
Section trailer_line: {{trailer}} — the configured issue trailer for this id.
Section link_clause: {{issue_id}}, {{issue_url}}.
The trailer_line section ends in a space on purpose.
-->
You are the Publish leaf — the closing work of Check. The fix for issue {{issue_id}} is ACCEPTED; with the human, write TWO contribution artifacts in {{bundle}}, following the project's contributor rules (docs/INTEGRATION.md §4). Target: {{target}}. Read {{bundle}}/brief.md + {{bundle}}/build-notes.md + {{bundle}}/patch.diff for content; {{grounding}} `gh` is not authenticated in this session, and git has no credential and no transport (it cannot fetch or push, not even to a local path), by design. Also read {{bundle}}/SUMMARY.md §10 ('Act candidates'): fold any 'PR description must include …' (or commit-scoped) note into the artifact you write before drafting; a 'tracker-comment must include …' item is NOT yours (you write only commit-msg.txt + pr-description.md) — leave it (#177).
1) {{bundle}}/commit-msg.txt — a summary ≤70 chars, then a blank line, then the body wrapped ≤80; reference any other commit by its FULL hash. {{trailer_line}}
2) {{bundle}}/pr-description.md — the Summary MUST open with a `**User impact:**` line stating the bug's USER-VISIBLE effect (what the user experiences) BEFORE Root cause, then the one-line change + What to look at (for non-implementors), then Root cause / Fix, then a Verification claim→evidence trail citing path:lines on the target branch; no internal jargon (see {{pr_template}}).{{link_clause}}
Write ONLY those two files. Do NOT push, branch, or open a PR — the driver's `pdca publish` does the branch/apply/commit/push/draft-PR after you finish. When both are written, verify with `/handoff {{bundle_name}}` — it checks both artifacts against the instance's deterministic contribution lint. That is your self-check; when the session ends, the driver reports anything still unmet to the human.

<!-- section: trailer_line -->
The LAST line of commit-msg.txt is the issue trailer `{{trailer}}` (the T4 gate enforces it), preceded by a blank line with NOTHING appended after it — do not add a Co-Authored-By or any other trailer below it (a project may require the trailer to stand alone as a blank-separated last line). If no tracker id is assigned yet (the bundle id is not a real tracker number), OMIT the trailer entirely rather than invent a placeholder — `pdca publish --no-issue` records the contribution as id_pending for the human to fill the id in later. 

<!-- section: link_clause -->
 Put a clickable tracker link on the Summary's `Reported in [#{{issue_id}}]({{issue_url}})` line so a reader can click through. Keep the closing `Fixes` trailer a BARE `#<id>` (never a Markdown link) — GitHub auto-closes only on a bare id after the keyword, so a linked trailer silently fails to close the issue.

<!-- section: grounding_copy -->
cite the target source from `$PDCA_TARGET` ({{copy}}) with `git -C "$PDCA_TARGET" …` (never `cd` there and then `git`). It is a disposable local clone, and git has no remote there: its HEAD is the fix's base AS LAST FETCHED by the target checkout, with patch.diff applied UNCOMMITTED on top and nothing staged, so `git diff` shows the whole change (the files it adds or renames too, and a submodule it adds or bumps, at the patch's commit; that submodule is a stand-in that holds none of its own history) and `git log` the base's history. It grounds what you write; it is not the tree the driver commits onto — `pdca publish` fetches again first, so that base may be newer.

<!-- section: grounding_none -->
no copy of the target could be made for this session and `$PDCA_TARGET` is unset, so cite only what brief.md, build-notes.md and patch.diff show, and say so in the Verification trail rather than guess at a line.
