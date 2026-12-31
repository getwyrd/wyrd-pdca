#!/usr/bin/env bash
# Tests for engine/scripts/run-verify.sh's patch classification (the `--classify`
# hook) and its lane-scoped isolation (the `--print-isolation` hook), so the
# red->green wiring and multi-lane safety don't rot. Pure: no worktree, no cargo, no git.
#
#   engine/tests/test_run_verify.sh   # exits 0 iff all cases pass
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RV="$HERE/../scripts/run-verify.sh"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
fail=0
check() { # <name> <expected-multiline> <actual-multiline>
  if [ "$2" = "$3" ]; then echo "ok   - $1"; else
    echo "FAIL - $1"; echo "  expected: [$2]"; echo "  actual:   [$3]"; fail=1
  fi
}

# 1. separate added test file + a modified production file in the same crate.
cat > "$TMP/separate.diff" <<'EOF'
diff --git a/crates/server/src/cli.rs b/crates/server/src/cli.rs
--- a/crates/server/src/cli.rs
+++ b/crates/server/src/cli.rs
@@ -1 +1 @@
-old
+new
diff --git a/crates/server/tests/foo.rs b/crates/server/tests/foo.rs
new file mode 100644
--- /dev/null
+++ b/crates/server/tests/foo.rs
@@ -0,0 +1 @@
+#[test] fn t() {}
EOF
check "separate test -> ADDED_TEST + one CRATE" \
  $'ADDED_TEST crates/server/tests/foo.rs\nCRATE crates/server' \
  "$("$RV" --classify "$TMP/separate.diff")"

# 2. co-located test (modified production file only; no separate */tests/*.rs).
cat > "$TMP/colocated.diff" <<'EOF'
diff --git a/xtask/src/main.rs b/xtask/src/main.rs
--- a/xtask/src/main.rs
+++ b/xtask/src/main.rs
@@ -1 +1,4 @@
 fn main() {}
+fn fix() {}
+#[cfg(test)]
+mod tests { #[test] fn t() { super::fix(); } }
EOF
check "co-located -> no ADDED_TEST, CRATE only" \
  "CRATE xtask" \
  "$("$RV" --classify "$TMP/colocated.diff")"

# 3. docs/CI-only change: no crate, nothing to verify per-fix.
cat > "$TMP/docs.diff" <<'EOF'
diff --git a/README.md b/README.md
--- a/README.md
+++ b/README.md
@@ -1 +1 @@
-a
+b
EOF
check "docs-only -> empty classification" "" "$("$RV" --classify "$TMP/docs.diff")"

# 3b. A crate the patch INTRODUCES: --pkg-name resolves its package name from the added
# Cargo.toml (a net-new crate has no pre-patch Cargo.toml to read). Regression for #88 —
# before the fix this path tripped `set -e` and killed the gate silently (exit 1).
cat > "$TMP/newcrate.diff" <<'EOF'
diff --git a/crates/metadata-tikv/Cargo.toml b/crates/metadata-tikv/Cargo.toml
new file mode 100644
--- /dev/null
+++ b/crates/metadata-tikv/Cargo.toml
@@ -0,0 +1,2 @@
+[package]
+name = "wyrd-metadata-tikv"
diff --git a/crates/metadata-tikv/tests/conformance.rs b/crates/metadata-tikv/tests/conformance.rs
new file mode 100644
--- /dev/null
+++ b/crates/metadata-tikv/tests/conformance.rs
@@ -0,0 +1 @@
+#[test] fn t() {}
EOF
check "net-new crate -> --pkg-name resolves it from the patch (#88)" \
  "wyrd-metadata-tikv" \
  "$("$RV" --pkg-name crates/metadata-tikv "$TMP/newcrate.diff")"
check "net-new crate -> --classify still emits ADDED_TEST + CRATE" \
  $'ADDED_TEST crates/metadata-tikv/tests/conformance.rs\nCRATE crates/metadata-tikv' \
  "$("$RV" --classify "$TMP/newcrate.diff")"

# 4. an added NON-test file (e.g. a Dockerfile) is not a discriminator.
cat > "$TMP/addnontest.diff" <<'EOF'
diff --git a/crates/chunkstore-grpc/tests/dserver/Dockerfile b/crates/chunkstore-grpc/tests/dserver/Dockerfile
new file mode 100644
--- /dev/null
+++ b/crates/chunkstore-grpc/tests/dserver/Dockerfile
@@ -0,0 +1 @@
+FROM rust
diff --git a/crates/chunkstore-grpc/tests/tier2.rs b/crates/chunkstore-grpc/tests/tier2.rs
new file mode 100644
--- /dev/null
+++ b/crates/chunkstore-grpc/tests/tier2.rs
@@ -0,0 +1 @@
+#[test] fn t() {}
EOF
check "added .rs test is the discriminator, Dockerfile is not" \
  $'ADDED_TEST crates/chunkstore-grpc/tests/tier2.rs\nCRATE crates/chunkstore-grpc' \
  "$("$RV" --classify "$TMP/addnontest.diff")"

# 4b. the two predicates published as hooks for run-diff-cov.sh (#197). --classify answers
#     "is this a test file" only for files the patch ADDS; a gate scoring the whole diff has to
#     ask it of MODIFIED files too, and it needs a file's crate dir to reach a package name.
#     Pinned here rather than copied into the sibling script, because two spellings of the same
#     layout rule drifting apart is what #387 removed from the base parse.
check "--is-test: an integration test under a crate" \
  "yes" "$("$RV" --is-test crates/server/tests/foo.rs)"
check "--is-test: a root-level tests/ file" \
  "yes" "$("$RV" --is-test tests/smoke.rs)"
check "--is-test: production source is not a test" \
  "no" "$("$RV" --is-test crates/server/src/cli.rs)"
# A non-.rs file under tests/ is not a discriminator — the Dockerfile of case 4, asked directly.
check "--is-test: a non-.rs file under tests/ is not a test" \
  "no" "$("$RV" --is-test crates/chunkstore-grpc/tests/dserver/Dockerfile)"
# A path whose FIRST segment is a crate named `tests` must not match the `tests/*.rs` arm by
# accident; only a genuine root-level tests/ dir does.
check "--is-test: src file of a crate, deep path" \
  "no" "$("$RV" --is-test crates/core/src/multipart/record.rs)"

check "--crate-dir: crates/<name>/... -> crates/<name>" \
  "crates/server" "$("$RV" --crate-dir crates/server/src/cli.rs)"
check "--crate-dir: xtask/... -> xtask" \
  "xtask" "$("$RV" --crate-dir xtask/src/main.rs)"
check "--crate-dir: a root-level docs file belongs to no crate" \
  "" "$("$RV" --crate-dir README.md)"

# 5. lane isolation — a serial run (no $PDCA_LANE) keeps the historical names.
check "serial -> ../wyrd-verify on branch pdca-verify" \
  $'VERIFY wyrd-verify\nBRANCH pdca-verify' \
  "$(PDCA_LANE='' "$RV" --print-isolation)"

# 6. a concurrent lane scopes BOTH the worktree dir and the branch by the slot, so two
#    lanes never collide on the checkout or check out one branch in two worktrees.
check "lane 2 -> wyrd-verify-l2 on branch pdca-verify-l2" \
  $'VERIFY wyrd-verify-l2\nBRANCH pdca-verify-l2' \
  "$(PDCA_LANE=2 "$RV" --print-isolation)"

# 7. an explicit $WYRD_VERIFY wins for the dir, but the branch still scopes per lane
#    (the branch is the resource two lanes would actually fight over).
check "WYRD_VERIFY override + lane -> custom dir, lane-scoped branch" \
  $'VERIFY custom-verify\nBRANCH pdca-verify-l1' \
  "$(PDCA_LANE=1 WYRD_VERIFY=/tmp/custom-verify "$RV" --print-isolation)"

# 8. base resolution (harness v0.57.0 / eduralph/pdca-harness#387). The brief parse this
#    block used to exercise is GONE: `_brief_base()` was a shell twin of publish._clean_ref,
#    and keeping two implementations of a subtle parse in step is the drift #387 removes.
#    The driver now resolves the brief's base with the SAME parser publish commits against
#    and exports it as $PDCA_BRIEF_BASE, already fully qualified. So what is pinned here is
#    the PRECEDENCE and the pass-through — the parse itself is covered upstream, in Python,
#    once (tests/test_verify_base.py + the brief._clean_ref suite).
#    Precedence: $PDCA_BASE > $PDCA_VERIFY_BASE > $WYRD_VERIFY_BASE > $PDCA_BRIEF_BASE.
mkbrief() { mkdir -p "$1"; printf '%s\n' "$2" > "$1/brief.md"; }

mkbrief "$TMP/b_m4" '- **Repo + branch target:** getwyrd/wyrd @ `feat/m4-production-metadata-backend`'

# The value is used AS IT COMES. Composing `origin/$VAR` over it would double the remote —
# the `origin/origin/main` shape the deleted twin produced for a verified-at-Plan note.
check "PDCA_BRIEF_BASE is passed through verbatim (#387)" \
  "origin/feat/m4-production-metadata-backend" \
  "$(PDCA_BUNDLE="$TMP/b_m4" PDCA_BRIEF_BASE=origin/feat/m4-production-metadata-backend \
     "$RV" --print-base)"

check "a non-origin remote in PDCA_BRIEF_BASE survives intact (#387)" \
  "upstream/main" \
  "$(PDCA_BUNDLE="$TMP/b_m4" PDCA_BRIEF_BASE=upstream/main "$RV" --print-base)"

# No driver env at all — a hand-run. The brief is NOT parsed any more, so the tail is the
# project default, not the branch this brief names.
mkbrief "$TMP/b_none" $'- **Kind:** bug\n- **Slug:** something'
check "no driver export and no override -> origin/main default" \
  "origin/main" \
  "$(PDCA_BUNDLE="$TMP/b_none" "$RV" --print-base)"

check "WYRD_VERIFY_BASE override wins over the driver's brief base" \
  "origin/release-1.2" \
  "$(PDCA_BUNDLE="$TMP/b_m4" PDCA_BRIEF_BASE=origin/feat/m4-production-metadata-backend \
     WYRD_VERIFY_BASE=origin/release-1.2 "$RV" --print-base)"

# The driver exports EXACTLY ONE of the three, but pin the order anyway: PDCA_BASE (#54, an
# `Onto branch` PR head) / PDCA_VERIFY_BASE (#273, the wave's folded integration branch) /
# PDCA_BRIEF_BASE (#387). The first two outrank the local override — the test base must never
# diverge from the base publish commits to.
check "PDCA_VERIFY_BASE (wave fold, #273) wins over override + brief base" \
  "origin/pdca-integration/main" \
  "$(PDCA_BUNDLE="$TMP/b_m4" PDCA_VERIFY_BASE=origin/pdca-integration/main \
     PDCA_BRIEF_BASE=origin/feat/m4-production-metadata-backend \
     WYRD_VERIFY_BASE=origin/release-1.2 "$RV" --print-base)"

check "PDCA_BASE (Onto branch, #54) outranks everything" \
  "origin/feat/existing-pr-head" \
  "$(PDCA_BUNDLE="$TMP/b_m4" PDCA_BASE=origin/feat/existing-pr-head \
     PDCA_VERIFY_BASE=origin/pdca-integration/main \
     PDCA_BRIEF_BASE=origin/feat/m4-production-metadata-backend "$RV" --print-base)"

# 9. cfg-gated test targets (#104). A test whose crate root is `#![cfg(NAME)]` compiles to
#    an EMPTY binary without `--cfg NAME` — "running 0 tests", exit 0 — which an exit-status
#    check reads as a pass. The gate must read the cfg off the sources it compiles and pass
#    the flag, or every crates/dst (madsim) bundle is measured against a vacuum.
printf '%s\n' '#![cfg(madsim)]' '#[madsim::test] async fn t() {}' > "$TMP/dst_test.rs"
check "crate-root #![cfg(madsim)] -> madsim" \
  "madsim" \
  "$("$RV" --cfgs "$TMP/dst_test.rs")"

printf '%s\n' '#[test] fn plain() {}' > "$TMP/plain_test.rs"
check "ungated test -> no cfg (the flag must NOT be invented)" \
  "" \
  "$("$RV" --cfgs "$TMP/plain_test.rs")"

# An indented / attribute-adjacent form still counts; a `#[cfg(...)]` on an ITEM (not the
# crate root `#![...]`) does NOT — it gates one item, not the whole binary.
printf '%s\n' '  #![cfg(feature_x)]' > "$TMP/indented.rs"
check "indented crate-root cfg -> still detected" \
  "feature_x" \
  "$("$RV" --cfgs "$TMP/indented.rs")"

printf '%s\n' '#[cfg(madsim)] fn only_this_item() {}' > "$TMP/item_cfg.rs"
check "item-level #[cfg] is NOT a crate gate -> no cfg" \
  "" \
  "$("$RV" --cfgs "$TMP/item_cfg.rs")"

check "multiple sources -> deduped union, sorted" \
  $'feature_x\nmadsim' \
  "$("$RV" --cfgs "$TMP/dst_test.rs" "$TMP/indented.rs" "$TMP/plain_test.rs")"

# 10. tests actually EXECUTED (#114). `cargo test` exits 0 on a target that compiled to
#     nothing, so the gate must count what ran instead of trusting the exit status —
#     otherwise a 0-test run is a false GREEN, and in the RED leg a false accusation.
printf '%s\n' 'running 0 tests' \
  'test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s' \
  > "$TMP/out_zero.txt"
check "empty target (cargo still exits 0) -> 0 tests ran" \
  "0" \
  "$("$RV" --tests-ran "$TMP/out_zero.txt")"

printf '%s\n' 'test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s' \
  > "$TMP/out_three.txt"
check "3 passing tests -> 3 ran" \
  "3" \
  "$("$RV" --tests-ran "$TMP/out_three.txt")"

printf '%s\n' 'test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s' \
  > "$TMP/out_failed.txt"
check "failures count as RUN (a red is a measurement) -> 3 ran" \
  "3" \
  "$("$RV" --tests-ran "$TMP/out_failed.txt")"

# An #[ignore]d test asserted nothing, so it did NOT run — this is one of the ways a target
# reports zero after #104 removes the cfg cause.
printf '%s\n' 'test result: ok. 0 passed; 0 failed; 5 ignored; 0 measured; 0 filtered out; finished in 0.00s' \
  > "$TMP/out_ignored.txt"
check "all tests #[ignore]d -> 0 ran (ignored is not executed)" \
  "0" \
  "$("$RV" --tests-ran "$TMP/out_ignored.txt")"

# Multiple targets in one invocation: sum across every summary line.
printf '%s\n' 'test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s' \
  'test result: ok. 4 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s' \
  > "$TMP/out_multi.txt"
check "multiple targets -> summed across summaries" \
  "7" \
  "$("$RV" --tests-ran "$TMP/out_multi.txt")"

# The PASS line reports what ran AND what was red (#298): a test that passes with the fix
# reverted ran, but it was not red.
check "PASS line: 1 of 3 passes without the fix -> 3 ran, 2 red" \
  "run-verify.sh: PASS — red without the fix, green with it (3 test(s) ran, 2 red without the fix)." \
  "$("$RV" --pass-line "$TMP/out_failed.txt")"
check "PASS line: several targets -> both numbers summed" \
  "run-verify.sh: PASS — red without the fix, green with it (7 test(s) ran, 1 red without the fix)." \
  "$("$RV" --pass-line "$TMP/out_multi.txt")"

# 11. the RED leg's verdict is a function of BOTH cargo's status and what ran (Act
#     2026-08-02). The load-bearing cell is `rc != 0, 0 tests`: a compile error exits
#     non-zero exactly as a failing assertion does, and before this the leg asked only "did
#     cargo fail?" — so a discriminator that did not BUILD against the reverted base was
#     recorded as proof that it catches the bug. An evidence gate must not fail toward
#     accept; the four cells are pinned here so it cannot drift back.
check "RED: cargo failed AND a test ran -> PASS (the genuine red)" \
  "PASS" "$("$RV" --red-verdict 101 3)"
check "RED: cargo failed but NOTHING ran -> UNVERIFIABLE, not PASS (compile error)" \
  "UNVERIFIABLE" "$("$RV" --red-verdict 101 0)"
check "RED: cargo succeeded with tests run -> FAIL (test passes without the fix)" \
  "FAIL" "$("$RV" --red-verdict 0 2)"
check "RED: cargo succeeded with nothing run -> UNVERIFIABLE (#114, empty target)" \
  "UNVERIFIABLE" "$("$RV" --red-verdict 0 0)"
# Any non-zero status is the same evidence — 101 (assertion/panic), 1, or a signal-derived
# 134: what decides the verdict is whether a test executed, never which code cargo returned.
check "RED: a different non-zero status with a test run -> still PASS" \
  "PASS" "$("$RV" --red-verdict 1 1)"
check "RED: a different non-zero status with nothing run -> still UNVERIFIABLE" \
  "UNVERIFIABLE" "$("$RV" --red-verdict 134 0)"

# 12. whole runs, against a scratch target repo and a stub `cargo` — nothing is built. The stub
#     tells the legs apart by the tree it runs in: the fix line present = GREEN, absent = RED.
mkdir -p "$TMP/bin" "$TMP/repo/crates/c/src"
cat > "$TMP/bin/cargo" <<'EOF'
#!/usr/bin/env bash
echo "$*" >> "$STUB_LOG"
if grep -q fixed crates/c/src/lib.rs; then
  n="${GREEN_N:-1}" failed=0 rc=0
else
  n="${RED_N:-1}" rc="${STUB_RED_RC:-101}" failed="${RED_N:-1}"
fi
echo "test result: ok. $((n - failed)) passed; $failed failed; 0 ignored;"
exit "$rc"
EOF
chmod +x "$TMP/bin/cargo"
printf '[workspace]\n' > "$TMP/repo/Cargo.toml"
printf '[package]\nname = "c"\n' > "$TMP/repo/crates/c/Cargo.toml"
printf 'old\n' > "$TMP/repo/crates/c/src/lib.rs"
git -C "$TMP/repo" init -q -b main
git -C "$TMP/repo" add -A
git -C "$TMP/repo" -c user.name=t -c user.email=t@t commit -q -m base

mkpatch() { # <bundle> <added-file>... -> a patch with the fix line plus those new files
  local name="$1" f; shift
  mkdir -p "$TMP/$name"
  {
    printf 'diff --git a/crates/c/src/lib.rs b/crates/c/src/lib.rs\n'
    printf -- '--- a/crates/c/src/lib.rs\n+++ b/crates/c/src/lib.rs\n@@ -1 +1 @@\n-old\n+fixed\n'
    for f; do
      printf 'diff --git a/%s b/%s\nnew file mode 100644\n' "$f" "$f"
      printf -- '--- /dev/null\n+++ b/%s\n@@ -0,0 +1 @@\n+// t\n' "$f"
    done
  } > "$TMP/$name/patch.diff"
}
runv() { # <bundle> [KEY=VALUE]... -> runs the gate; sets $RC, $ERR and $LOG (the cargo calls)
  local b="$1"; shift
  : > "$TMP/cargo.log"; RC=0
  ERR="$(env PATH="$TMP/bin:$PATH" STUB_LOG="$TMP/cargo.log" PDCA_BUNDLE="$TMP/$b" PDCA_BASE=main \
             PDCA_LANE='' WYRD_REPO="$TMP/repo" WYRD_VERIFY="$TMP/verify" "$@" "$RV" 2>&1)" || RC=$?
  LOG="$(cat "$TMP/cargo.log")"
}
declares() { # <name> <cause> — exit 77, exactly one marker line, naming its cause, short
             # enough that the harness's 120-char evidence line keeps the whole sentence.
  local d
  d="$(printf '%s\n' "$ERR" | grep '^PDCA-UNVERIFIABLE:' || true)"
  check "$1: exit 77" "77" "$RC"
  check "$1: exactly one PDCA-UNVERIFIABLE line" "1" "$(printf '%s\n' "$d" | grep -c . || true)"
  d="${d#PDCA-UNVERIFIABLE: }"
  case "$d" in
    *"$2"*) echo "ok   - $1: names its cause" ;;
    *) echo "FAIL - $1: [$d] lacks [$2]"; fail=1 ;;
  esac
  check "$1: the reason fits the evidence line" "yes" \
    "$([ "${#d}" -le 120 ] && echo yes || echo "no (${#d})")"
}

mkpatch one crates/c/tests/t.rs
runv one
check "stub run: red without the fix, green with it -> pass" "0" "$RC"
runv one GREEN_N=0
declares "GREEN leg ran 0 tests (#278)" "with the fix applied the target ran 0 tests (cargo status 0)"
runv one RED_N=0 STUB_RED_RC=0
declares "RED leg ran 0 tests (#278)" "with production reverted the target ran 0 tests (cargo status 0)"
runv one RED_N=0 STUB_RED_RC=101
declares "RED leg did not build (#278)" "cargo exited 101 on the reverted base before running a test"

# 13. green-only is not a red->green pass (#297): exit 77 and a `green-only:` reason, so the
#     harness records `unverifiable` and `promote_after` does not count the run.
mkpatch colocated
runv colocated
declares "co-located test (#297)" "green-only: passed with the fix, no RED ran (the patch adds no separate test target)"
check "co-located test: only the GREEN leg ran" "1" "$(printf '%s\n' "$LOG" | grep -c .)"
printf 'diff --git a/crates/n/Cargo.toml b/crates/n/Cargo.toml\nnew file mode 100644\n--- /dev/null\n+++ b/crates/n/Cargo.toml\n@@ -0,0 +1,2 @@\n+[package]\n+name = "n"\n' > "$TMP/newc"
mkpatch newcrate-run crates/n/tests/t.rs
cat "$TMP/newc" >> "$TMP/newcrate-run/patch.diff"
runv newcrate-run
declares "test in a new crate (#297)" "green-only: passed with the fix, no RED ran (the test's crate is new in this patch)"

# 14. test CODE is not the same as a test TARGET (#282): a shared tests/support/mod.rs is a
#     module, `--test mod` names nothing; tests/<dir>/main.rs is a target named <dir>.
mkpatch support crates/c/tests/support/mod.rs crates/c/tests/t.rs
check "added support module -> no ADDED_TEST for it" \
  $'ADDED_TEST crates/c/tests/t.rs\nCRATE crates/c' \
  "$("$RV" --classify "$TMP/support/patch.diff")"
check "added support module is still test code (--is-test)" \
  "yes" "$("$RV" --is-test crates/c/tests/support/mod.rs)"
runv support
check "support + test file -> passes" "0" "$RC"
check "support + test file -> only --test t is run" \
  $'test --quiet -p c --test t\ntest --quiet -p c --test t' "$LOG"
check "support module is kept by the RED leg" \
  "yes" "$([ -f "$TMP/verify/crates/c/tests/support/mod.rs" ] && echo yes || echo no)"
mkpatch dirmain crates/c/tests/suite/main.rs crates/c/tests/suite/case.rs
check "tests/<dir>/main.rs is a target, its sibling module is not" \
  $'ADDED_TEST crates/c/tests/suite/main.rs\nCRATE crates/c' \
  "$("$RV" --classify "$TMP/dirmain/patch.diff")"
runv dirmain
check "tests/<dir>/main.rs runs as --test <dir>" \
  $'test --quiet -p c --test suite\ntest --quiet -p c --test suite' "$LOG"
check "--test-name: a tests/ dir under src/ is not a target" \
  "" "$("$RV" --test-name crates/c/src/x/tests/a.rs)"

[ "$fail" -eq 0 ] && { echo "test_run_verify.sh: all passed"; exit 0; } || { echo "test_run_verify.sh: FAILURES"; exit 1; }
