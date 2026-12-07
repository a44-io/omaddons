#!/usr/bin/env bash
# Runs UBS, the bug scanner, under the project's policy (omad-vbutq), so a scan reports
# the findings in code a change wrote or edited, not the tree's reviewed ones:
#   - .ubs.json, which ubs reads itself: categories skipped (Rust 5 and 24, clone and
#     allocation hints that clippy's perf lints cover; Rust 9, "TODO"/"HACK" matched in any
#     word (`todo`, `WoWHack`) and counted without a record per match, which stops ubs
#     applying a baseline; Rust 12 to 14, the cargo steps the gate runs; JavaScript 13, the
#     `var` the widget's files keep to) and paths excluded;
#   - --exclude-tests: Rust under tests/, and #[test] and #[cfg(test)] items. A test-only
#     file in src/ needs its own #![cfg(test)], because ubs cannot follow the computed
#     include! in src/resolve/catalog.rs and so never proves a file test-only through its
#     `mod` declaration;
#   - --new-only against .ubs/baseline.json, the fingerprints of the findings already in
#     the tree. A fingerprint is the rule, the path and the flagged statement's text, not
#     its line: moved code stays hidden, and an edited statement is reported again.
#
# Usage: scripts/ubs.sh [ubs options] <path>...
#        scripts/ubs.sh --rebaseline
#
# Paths are relative to the repository root. ubs always scans a file named on its command
# line, even one .ubs.json excludes, so named paths matching an exclude pattern are left
# out here first. ubs options go in their --name=value form. Exit: ubs's own (0 no
# critical finding, 1 critical findings, 2 the scan did not finish, 3 nothing scanned,
# also when every named path was left out).
#
# Only ubs's JSON findings and JSONL records honor the baseline: its text and toon output
# also print each scanner's preview from before the filter, a thousand lines for the
# widget's Model.js. So unless a --format is given, ubs writes JSON and this prints each
# new critical or warning finding as `path:line:col – message (rule)` and a 💡 fix line,
# then one summary line.
#
# --rebaseline rewrites .ubs/baseline.json from a complete whole-project scan: every
# finding's fingerprint, sorted, one per line. It refuses a partial scan and any critical
# finding. It accepts whatever the tree holds, so read the findings it would hide first.
set -euo pipefail

root=$(git rev-parse --show-toplevel)
baseline=$root/.ubs/baseline.json
fail() { echo "ubs: $*" >&2; exit 2; }

if [[ ${1-} == --rebaseline ]]; then
    (($# == 1)) || fail "--rebaseline takes no other argument"
    work=$(mktemp -d)
    trap 'rm -rf -- "$work"' EXIT
    # Exit 1 (findings) is expected here; the status and the critical count decide.
    (cd "$root" && ubs --exclude-tests --format=json .) >"$work/scan.json" || true
    status=$(jq -r '.status // "missing"' "$work/scan.json" 2>/dev/null) || status=unreadable
    [[ $status == ok ]] || fail "the whole-project scan is $status, not ok: no baseline written"
    critical=$(jq '.totals.critical' "$work/scan.json")
    ((critical == 0)) || fail "$critical critical finding(s): fix them, never baseline them"
    # ubs applies a baseline only when every count has a listed finding: a rule that
    # counts more than it lists (skip its category in .ubs.json) would fail every scan.
    counted=$(jq '.totals.critical + .totals.warning + .totals.info' "$work/scan.json")
    listed=$(jq '[.findings[]?] | length' "$work/scan.json")
    ((counted == listed)) || fail "the scan counted $counted findings but listed $listed, so ubs could not apply a baseline from it: no baseline written"
    mkdir -p "$root/.ubs"
    jq '[.findings[].fingerprint] | sort' "$work/scan.json" >"$work/baseline.json"
    mv -- "$work/baseline.json" "$baseline"
    echo "ubs: .ubs/baseline.json holds $listed finding(s)" >&2
    exit 0
fi

[[ -f $baseline ]] || fail "no .ubs/baseline.json: run argc ubs --rebaseline"
mapfile -t excludes < <(jq -r '.exclude[]? | ltrimstr("/")' "$root/.ubs.json")

options=() paths=() left_out=()
for arg in "$@"; do
    if [[ $arg == -* ]]; then
        options+=("$arg")
        continue
    fi
    kept=1
    for pattern in ${excludes[@]+"${excludes[@]}"}; do
        # shellcheck disable=SC2053  # the pattern is a glob on purpose
        if [[ ${arg#./} == $pattern ]]; then kept=0; break; fi
    done
    if ((kept)); then paths+=("$arg"); else left_out+=("$arg"); fi
done
((${#left_out[@]} == 0)) || echo "ubs: left out (.ubs.json excludes them): ${left_out[*]}" >&2
((${#paths[@]})) || {
    ((${#left_out[@]})) || fail "name the paths to scan, or --rebaseline"
    echo "ubs: nothing left to scan (exit 3: nothing scanned, nothing to fix)" >&2
    exit 3
}

cd "$root"
scan=(--exclude-tests --baseline="$baseline" --new-only ${options[@]+"${options[@]}"} "${paths[@]}")
for option in ${options[@]+"${options[@]}"}; do
    [[ $option != --format* ]] || exec ubs "${scan[@]}"
done
report=$(mktemp)
trap 'rm -f -- "$report"' EXIT
code=0
ubs --format=json "${scan[@]}" >"$report" || code=$?
# An environment error or a refusal prints its own message, not a report.
if ! jq -e '.totals' "$report" >/dev/null 2>&1; then
    cat -- "$report"
    exit "$code"
fi
jq -r --arg root "$root/" '
    (.findings // [])[] | select(.severity == "critical" or .severity == "warning")
    | "\(.file | ltrimstr($root)):\(.line):\(.col) – [\(.severity)] \(.message) (\(.rule_id))"
      + (if (.remediation // "") != "" then "\n    💡 \(.remediation)" else "" end)' "$report"
jq -r '(.failed_modules // [])[] | "ubs: \(.language) \(.status): \(.message // .module_error // "")"' "$report"
jq -r '"ubs: \(.status), new since the baseline: \(.totals.critical) critical, \(.totals.warning) warning(s), \(.totals.info) info (exit '"$code"')"' "$report"
exit "$code"
