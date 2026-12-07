#!/usr/bin/env bash
# shellcheck disable=SC2154  # $argc_* vars are assigned by the eval line at EOF
set -euo pipefail

# @describe Dev tasks for omaddons. Run `argc` for the list.
#
# `argc gate` must pass before any commit that changes code (vision D16).
# @meta version 0.1.0
# @meta require-tools cargo,git

# @cmd Run the full local gate: TOML spacing, fmt, clippy, tests, the widget pipeline, ubs on changed files, cargo deny on dependency changes
# @flag --all  Run cargo deny even when Cargo.toml, Cargo.lock and deny.toml are unchanged, and the widget's QML step when omarchy/ is
# @meta require-tools ubs,jq,cargo-deny,bun
gate() {
    scripts/gate.sh ${argc_all:+--all}
}

# @cmd Land paths on main from a tree other agents are editing: gate HEAD plus only those paths in a clean checkout (one gate at a time, later callers queue), then commit exactly those paths with the tracker, and push
# @option -m --message!  The commit message
# @flag --all  Run the gate with --all
# @flag --no-push  Commit without pushing
# @arg paths+  Files or directories to land
land() {
    scripts/land.sh -m "$argc_message" ${argc_all:+--all} ${argc_no_push:+--no-push} -- "${argc_paths[@]}"
}

# @cmd Scan paths with ubs under the project's policy (.ubs.json, --exclude-tests, the baseline in .ubs/): only findings in code a change wrote or edited; exit as ubs's. --rebaseline rewrites the baseline from a complete whole-project scan
# @arg args~  Paths from the repository root and ubs options (--name=value), or --rebaseline alone
# @meta require-tools ubs,jq
ubs() {
    scripts/ubs.sh ${argc_args[@]+"${argc_args[@]}"}
}

# @cmd Run the widget pipeline as the gate does, QML step included: envelopes from the binary, bun test, the argv check, qmltestrunner
# @meta require-tools bun
widget-test() {
    scripts/widget-test.sh --qml
}

# @cmd Render every widget state offscreen into PNGs (the bar button and the panel), with Omarchy's own shell kit and theme when installed
# @option --out=target/widget-snapshots  Where the PNGs go (replaced on every run)
# @flag --stub-kit  Draw with the test stubs instead of Omarchy's shell kit
# @option --theme  Draw with another installed Omarchy theme (its folder name, e.g. rose-pine) instead of the current one
# @meta require-tools bun
widget-snapshots() {
    scripts/widget-test.sh --snapshots "$argc_out" ${argc_stub_kit:+--stub-kit} ${argc_theme:+--theme "$argc_theme"}
}

# @cmd Publish a pushed tag on GitHub: built from a clean clone, packed for mise, with checksums and notes from br changelog; a release candidate's tag is published as a pre-release, which mise's latest skips
# @arg tag!  The tag: a release, e.g. v0.3.0 (its commit carries the version bump and the contract release step), or a release candidate, e.g. v0.3.0-rc.1 (the version bump only)
# @option --notes  A file with a summary to put above the changelog
# @flag --draft  Publish as a draft, which mise ignores
# @flag --dry-run  Build, check and pack the tag and write its notes, keep them, and print the gh command instead of publishing
# @meta require-tools cargo,git,gh,br
release() {
    scripts/release.sh "$argc_tag" ${argc_draft:+--draft} ${argc_dry_run:+--dry-run} ${argc_notes:+--notes "$argc_notes"}
}

# @cmd Export the bar widget into a checkout of its plugin repository (a44-io/omaddons-omarchy) from a release tag (vX.Y.Z or a release candidate's vX.Y.Z-rc.N), gated by Omarchy's plugin validator and the marketplace's own security baseline; commits there, never pushes
# @arg checkout  The plugin repository's checkout (a real run needs it; with --dry-run, says what a commit there would change)
# @flag --dry-run  Export HEAD as committed into a temporary directory (kept, printed on stdout) and run every gate; no checkout is touched
# @flag --self-test  Plant each violation the gates refuse in a scratch copy, run a real export into a scratch checkout, and compare two exports
# @meta require-tools bun,git
widget-publish() {
    scripts/widget-publish.sh ${argc_dry_run:+--dry-run} ${argc_self_test:+--self-test} ${argc_checkout:+"$argc_checkout"}
}

# @cmd Benchmark the checkpoint's timing targets with hyperfine on a synthetic home (never part of the gate)
# @meta require-tools hyperfine,jq
bench() {
    scripts/bench.sh
}

# @cmd Measure the bar widget's costs (CLI reads, panel open, big lists, leaks) on a synthetic home, read-only (never part of the gate)
# @option --out=target/widget-bench  Where the results and report.md go (each part replaces only its own folder)
# @flag --real  Also time the CLI reads on this machine's home (its cache copied into --out, so nothing is written outside it)
# @flag --quick  Few runs and one size: a smoke test of the script, not a baseline
# @option --only[cli|open|lists]  One part only
# @option --window-events  Only listen to Hyprland's window events for this many minutes (names only)
# @meta require-tools bun,hyperfine,jq
widget-bench() {
    scripts/widget-bench.sh --out "$argc_out" ${argc_real:+--real} ${argc_quick:+--quick} \
        ${argc_only:+--only "$argc_only"} ${argc_window_events:+--window-events "$argc_window_events"}
}

# @cmd Format the code in place
fmt() {
    cargo fmt
}

# @cmd Run clippy with warnings denied, as the gate does: every target (with schemas), then the library and binary without them
lint() {
    cargo clippy --locked --all-targets -- -D warnings
    cargo clippy --locked -- -D warnings
}

# @cmd Run the test suite
# @arg filter  Only run tests whose name contains this
test_() {
    cargo test --locked ${argc_filter:+"$argc_filter"}
}

# @cmd Run the end-to-end suites (each suite whose module doc has `//! e2e suite:`) with verbose test logs, then print where the logs are
# @arg filter  Only the suites whose name contains this; `all` or nothing runs every suite
# @arg args~   Passed to the test binary after `--` (a test name, --exact, --test-threads=1, --nocapture); a test name is looked up in each selected suite
e2e() {
    local suites=() selected=() filters=() names=() flags=() file name filter target root start arg value=0 status=0
    while IFS= read -r file; do
        name=${file#tests/}
        name=${name%.rs}
        name=${name%/main}
        suites+=("$name")
    done < <({ grep -l '^//! e2e suite:' tests/*.rs tests/*/main.rs 2>/dev/null || true; } | sort)

    filter=${argc_filter:-all}
    for name in ${suites[@]+"${suites[@]}"}; do
        if [[ $filter == all || $name == *"$filter"* ]]; then
            selected+=("$name")
        fi
    done
    if ((${#selected[@]} == 0)); then
        echo "e2e: no end-to-end suite matches '$filter'. The suites: ${suites[*]:-none}. To pass test arguments to every suite: argc e2e all <args>" >&2
        exit 2
    fi

    # Every suite is a module of the one `integration` test binary, so a suite is selected
    # by its tests' name prefix: `<suite>::`, or `<suite>::<name>` for each test name among
    # the arguments (what `--test <suite> -- <name>` ran when each suite was a binary).
    # Flags pass through as they are, with the value of those that take one.
    for arg in ${argc_args[@]+"${argc_args[@]}"}; do
        if ((value)); then
            flags+=("$arg")
            value=0
        elif [[ $arg == --skip || $arg == --test-threads || $arg == --format || $arg == --color || $arg == --logfile ]]; then
            flags+=("$arg")
            value=1
        elif [[ $arg == -* ]]; then
            flags+=("$arg")
        else
            names+=("$arg")
        fi
    done
    for name in "${selected[@]}"; do
        if ((${#names[@]} == 0)); then
            filters+=("$name::")
        else
            for arg in "${names[@]}"; do
                filters+=("$name::$arg")
            done
        fi
    done
    # libtest filters are substrings, so `list::` also matches `backup_list::`: every
    # module of the binary that is not selected and whose name ends with a selected
    # suite's is skipped by its own prefix (omad-4h0d.21).
    local modules=() module skips=()
    while IFS= read -r module; do
        modules+=("$module")
    done < <(sed -nE 's/^[[:space:]]*(pub )?mod ([a-z0-9_]+);.*/\2/p' tests/main.rs)
    for name in "${selected[@]}"; do
        for module in ${modules[@]+"${modules[@]}"}; do
            if [[ $module != "$name" && $module == *"$name" && " ${selected[*]} " != *" $module "* ]]; then
                skips+=(--skip "$module::")
            fi
        done
    done

    target=$(cargo metadata --format-version 1 --no-deps | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')
    root="$target/tmp/test-logs"
    # Fractional, so a log an earlier run wrote within this second is not counted.
    start=$(date +%s.%N)
    printf '==> e2e: %d suite(s): %s (OMADDONS_TEST_LOG=verbose)\n' "${#selected[@]}" "${selected[*]}" >&2
    OMADDONS_TEST_LOG=verbose cargo test --locked --test integration -- "${filters[@]}" ${skips[@]+"${skips[@]}"} ${flags[@]+"${flags[@]}"} || status=$?

    _e2e_summary "$root" "$start" "${selected[@]}"
    exit "$status"
}

# Counts the test logs this run wrote (newer than $start) in each selected suite's
# directory, cases included, and names each one that panicked or has no end record (a
# killed test). Only a log's last line is read: its end record, which starts with
# `{"kind":"end",` and holds no text a test wrote. Deletes nothing: each test replaces
# its own log.
_e2e_summary() {
    local root=$1 start=$2 written=0 log name last
    shift 2
    local panicked=() incomplete=()
    for name in "$@"; do
        [[ -d $root/$name ]] || continue
        while IFS= read -r log; do
            written=$((written + 1))
            last=$(tail -n 1 "$log")
            if [[ $last != '{"kind":"end",'* ]]; then
                incomplete+=("${log%steps.jsonl}transcript.md")
            elif [[ $last == *'"outcome":"panicked"'* ]]; then
                panicked+=("${log%steps.jsonl}transcript.md")
            fi
        done < <(find "$root/$name" -name steps.jsonl -newermt "@$start" | sort)
    done
    printf '==> e2e: %d test log(s) written, %d panicked, %d without an end record\n' \
        "$written" "${#panicked[@]}" "${#incomplete[@]}" >&2
    for log in ${panicked[@]+"${panicked[@]}"}; do printf '    panicked: %s\n' "${log#"$PWD"/}" >&2; done
    for log in ${incomplete[@]+"${incomplete[@]}"}; do printf '    incomplete: %s\n' "${log#"$PWD"/}" >&2; done
    printf '==> test logs: %s\n' "${root#"$PWD"/}"
}

# @cmd Fuzz one parser (vision §5.12; never part of the gate). The M1 checkpoint runs every target for the default 600 s
# @arg target![`_choice_fuzz_target`]  The fuzz target (fuzz/fuzz_targets/<target>.rs)
# @option --time=600  Seconds to run
# @option --toolchain=nightly  The nightly toolchain to run cargo-fuzz with
fuzz() {
    _fuzz_check "$argc_toolchain"
    _fuzz_run "$argc_target" "$argc_time" "$argc_toolchain"
}

# @cmd Fuzz every parser in turn, each for --time seconds
# @option --time=600  Seconds per target
# @option --toolchain=nightly  The nightly toolchain to run cargo-fuzz with
fuzz-all() {
    _fuzz_check "$argc_toolchain"
    local target
    while IFS= read -r target; do
        _fuzz_run "$target" "$argc_time" "$argc_toolchain"
    done < <(_choice_fuzz_target)
}

_choice_fuzz_target() {
    local f
    for f in fuzz/fuzz_targets/*.rs; do
        f=${f##*/}
        printf '%s\n' "${f%.rs}"
    done
}

# cargo-fuzz needs nightly sanitizer flags, and the nightly must be at least the
# crate's rust-version.
_fuzz_check() {
    local toolchain=$1 need version
    if ! command -v cargo-fuzz >/dev/null; then
        echo "fuzz: cargo-fuzz is missing: cargo install cargo-fuzz" >&2
        exit 1
    fi
    if ! version=$(rustc "+$toolchain" --version 2>/dev/null); then
        echo "fuzz: no $toolchain toolchain: rustup toolchain install nightly" >&2
        exit 1
    fi
    need=$(sed -n 's/^rust-version = "\(.*\)"$/\1/p' Cargo.toml)
    version=$(awk '{print $2}' <<<"$version")
    version=${version%%-*}
    if [[ $(printf '%s\n%s\n' "$need" "$version" | sort -V | head -n1) != "$need" ]]; then
        echo "fuzz: $toolchain is rustc $version, older than omaddons' $need: rustup update nightly, or pass --toolchain nightly-<date>" >&2
        exit 1
    fi
}

# A crash leaves its input in fuzz/artifacts/<target>/: make it a regression unit test in
# the owning parser, fix, and run again.
_fuzz_run() {
    local target=$1 time=$2 toolchain=$3
    mkdir -p "fuzz/corpus/$target"
    cargo "+$toolchain" fuzz run "$target" "fuzz/corpus/$target" "fuzz/seeds/$target" \
        -- "-max_total_time=$time" -rss_limit_mb=2048
}

eval "$(argc --argc-eval "$0" "$@")" # ubs:ignore — argc's own entry point: it generates this code from the tags above
