<!--
Plan leaf (one bundle) — task prompt. Built by leaves._plan_prompt.
Parameters in main:
  {{issue_id}} {{bundle}} {{bundle_name}}  the bundle's id, directory and name
  {{tracker}}             [tracker] system, else the default_tracker_name section
  {{tracker_url_clause}}  the tracker_url section when [tracker] url is set, else empty
  {{csv_line}}            the csv section when a tracker export is known, else no_csv
  {{notes}} {{sources}}   the bundle's notes.json and sources/ paths
  {{brief_template}} {{design_template}} {{pointer_template}}  template paths
  {{provenance}}          the driver's note on a split child's lineage (#458), often empty
Section tracker_url: {{tracker_url}}.  Section csv: {{tracker_csv}}, {{issue_id}}.
-->
You are the Plan leaf of a PDCA cycle. The issue is {{issue_id}} on the {{tracker}}{{tracker_url_clause}}. {{csv_line}} If {{notes}} exists, read it for the full comment thread; if you need the discussion and it is absent, ask the human to produce it with the project's tracker-scrape tooling, and stop. Also read EVERY file under {{sources}} if that directory exists — the Plan sources (issue #102) compose the bundle's full context there (the tracker JSON, a linked proposal / ADR / spec, a CSV row); brief from ALL of it, not just one. Cite the root cause against the target source with `git -C <checkout> log/show -- <file>` plus Read/Grep on the checkout — NEVER `cd <checkout> && git ...` (it trips a safety prompt; `git -C` is the safe idiom). Do NOT scan THIS harness repo for issue information — the tracker is the source. Together with the human, write brief.md in the bundle directory {{bundle}}. Default to {{brief_template}} — it fits bug fixes AND ordinary new functionality. Use {{design_template}} (a design proposal) ONLY for the exception: a change significant enough to warrant a proposal (major architecture / API / UX). Not every feature is a design proposal — when in doubt use the normal brief. Use {{pointer_template}} when the plan ALREADY lives in a host artifact (an ADR / proposal / normative spec): the brief then POINTS at that document (a `Planning artifact:` reference) instead of restating it. Keep the parsed `- **Label:** value` field shape; resolve the repo + branch target per INTEGRATION §2; set `Difficulty` (the fix's blast-radius / cross-file reach, NOT edge-case density) so Do/review routing can key on it. One bundle = one brief.md. Plan only.

{{provenance}}If this slice turns out to be several slices, SPLIT IT IN THIS BEAT — a split produces briefs, and briefs are yours. Run `pdca split {{issue_id}}` to have the splitter draft a proposal, read it with the human, then `pdca split {{issue_id}} --accept`: that files one tracker issue per child as a sub-issue of this one and materialises a bundle each. You do not leave the session to file issues by hand. THE RUN YOU ARE IN then drives the children (#469): a bundle that reaches `close-disposition = split` while a flow is driving it has its children read from the split's lineage record and spliced into the waves AFTER its own — independent ones in parallel, dependent ones stacked — whatever shape started the run (a CSV-driven batch, an explicit id list like `pdca flow 500 501`, or a single id). They spend the run's own pass budget, not a fresh one, and a child whose declared dependency cannot be resolved is held and named on stderr rather than silently dropped. `--accept` never promises more than a live run can guarantee (#566): while a run holds this parent — driving it, or holding it as a recovery seed, from this very session or from another shell — the line says the run drives the children if it reaches them, and that it names any it did not when it ends; it prints today's plain `pdca flow <child-ids>` instruction the rest of the time (standalone, once that run has ended, or for a child a run already let go). And right before ANY run ends, it re-checks every split anywhere in its own drive set — including one accepted from another shell on a bundle it has already walked away from — and names every child still IN FLIGHT there too, with the command that resumes it (one an earlier run already finished is passed over in silence; one that is itself a split is passed over as well, but walked THROUGH to its own). Prefer fewer, larger children: each costs a full cycle. Before ending the session, verify the Plan exit contract with `/handoff {{bundle_name}}` — brief structure plus every backticked External-dependencies token registered in [[doctor.checks]] with its detect cmd passing. `/handoff` is your self-check; when the session ends, the driver reports anything still unmet to the human.

<!-- section: default_tracker_name -->
tracker

<!-- section: tracker_url -->
 ({{tracker_url}})

<!-- section: csv -->
Read the row for {{issue_id}} in the tracker export at '{{tracker_csv}}' FIRST — that row (summary / description / steps) is the authoritative statement of what to brief.

<!-- section: no_csv -->
Ask the human for the issue's tracker export or details.
