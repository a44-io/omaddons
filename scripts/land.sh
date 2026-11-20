#!/usr/bin/env bash
# Land a change on main from a working tree that other agents are editing at the same time.
#
#   scripts/land.sh -m "message" [--all] [--no-push] -- <path>...
#
# `argc gate` checks the whole working tree, so in a shared tree it also checks every other
# agent's unfinished edits: it fails for reasons that are not yours, and when it passes it
# has tested a tree nobody commits. This gates the commit instead:
#
#   1. takes the gate lock, so gates run one at a time and later callers queue;
#   2. checks out HEAD into target/land/candidate and copies in ONLY the given paths;
#   3. runs scripts/gate.sh there (its own target/, kept warm between landings);
#   4. commits exactly those paths, plus the tracker, and pushes.
#
# A failure is therefore always about the paths you named. Nothing in the working tree is
# stashed, reset or formatted, so other agents' edits are never touched.
#
# The gate can outlast a foreground tool call when others are queued ahead: run this in the
# background and read the result when it exits.
#
# Exit: 0 landed · 1 gate failed · 2 usage or nothing to land · 3 the tree moved under the
# gate (re-run) · 4 committed but the push failed
set -euo pipefail

usage() { sed -n '2,5p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }

message="" all=() push=1 paths=()
while (($#)); do
    case $1 in
        -m | --message) [[ $# -ge 2 ]] || usage; message=$2; shift 2 ;;
        --all) all=(--all); shift ;;
        --no-push) push=0; shift ;;
        --) shift; paths=("$@"); break ;;
        -h | --help) usage ;;
        *) echo "land: unknown argument: $1" >&2; usage ;;
    esac
done
[[ -n $message ]] || { echo "land: a commit message is required (-m)" >&2; usage; }
((${#paths[@]})) || { echo "land: name the paths to land after --" >&2; usage; }

# Paths are given relative to where the caller stands; everything below works from the root.
prefix=$(git rev-parse --show-prefix)
top=$(git rev-parse --show-toplevel)
if [[ -n $prefix ]]; then
    for i in "${!paths[@]}"; do [[ ${paths[i]} == /* ]] || paths[i]=$prefix${paths[i]}; done
fi
cd "$top"
common=$(realpath "$(git rev-parse --git-common-dir)")
branch=$(git symbolic-ref --short -q HEAD) || { echo "land: HEAD is detached; land from a branch" >&2; exit 2; }
who=${BD_ACTOR:-${GC_AGENT:-${USER:-someone}}}
tracker=.beads/issues.jsonl

# What the paths change relative to HEAD: staged, unstaged, deleted and untracked.
files=()
while IFS= read -r -d '' f; do
    [[ $f == .beads/* ]] || files+=("$f")
done < <({ git diff --name-only -z HEAD -- "${paths[@]}"; git ls-files -z --others --exclude-standard -- "${paths[@]}"; } | sort -zu)
((${#files[@]})) || { echo "land: nothing under those paths differs from HEAD" >&2; exit 2; }

# CLAUDE.md's rule: a commit that touches only the tracker, README or CLAUDE.md may skip
# the gate. The same test decides whether somebody else's commit invalidates a running gate.
needs_gate() {
    local f
    for f in "$@"; do
        case $f in .beads/* | README.md | CLAUDE.md) ;; *) return 0 ;; esac
    done
    return 1
}

sum() { if [[ -e $1 || -L $1 ]]; then sha256sum <"$1" | cut -d' ' -f1; else echo deleted; fi; }
elapsed() { echo "$((SECONDS - $1))s"; }

cand=$top/target/land/candidate
logs=$top/target/land/logs
mkdir -p "$logs"
base=$(git rev-parse HEAD)
declare -A gated=()
waited=0s took=skipped

if needs_gate "${files[@]}"; then
    # One gate at a time. The lock dies with this process, so a killed landing never
    # leaves the queue stuck; the holder file only tells the next caller who is ahead.
    exec 9>"$common/land.gate.lock"
    start=$SECONDS
    if ! flock -n 9; then
        echo "land: queued behind $(cat "$common/land.gate.holder" 2>/dev/null || echo another landing)" >&2
        flock 9
    fi
    waited=$(elapsed "$start")
    echo "$who, since $(date +%H:%M:%S), landing ${#files[@]} file(s)" >"$common/land.gate.holder"

    # The queue may have landed commits while this waited: gate against what main is now.
    base=$(git rev-parse HEAD)
    if [[ -e $cand/.git ]]; then
        git -C "$cand" checkout -q -f --detach "$base"
        git -C "$cand" clean -q -fd # untracked leftovers of a failed landing; ignored target/ stays warm
    else
        git worktree prune
        git worktree add -q --detach "$cand" "$base"
    fi
    for f in "${files[@]}"; do
        gated[$f]=$(sum "$f")
        if [[ -e $f || -L $f ]]; then
            mkdir -p "$cand/$(dirname "$f")"
            cp -P --preserve=mode "$f" "$cand/$f"
        else
            rm -f "$cand/$f"
        fi
    done

    log=$logs/$(date +%Y%m%d-%H%M%S)-$who.log
    echo "land: gating HEAD ${base:0:7} + ${#files[@]} file(s) in target/land/candidate (log: ${log#"$top"/})" >&2
    start=$SECONDS
    # The gate runs in its own process group without the lock's descriptor: if this script
    # is killed, the gate is killed with it rather than running on in a checkout the next
    # landing is about to reuse.
    #
    # `env --default-signal`: a script's background job starts with SIGINT and SIGQUIT
    # ignored, and an ignored signal stays ignored in every child. Without the reset, a
    # test that expects a process to die of SIGINT sees it exit 0 instead.
    # shellcheck disable=SC2016  # the inner bash expands $1 and $@, not this shell
    setsid env --default-signal=INT,QUIT bash -c 'cd "$1" && shift && exec scripts/gate.sh "$@"' _ "$cand" "${all[@]}" >"$log" 2>&1 9>&- &
    gate=$!
    trap 'kill -- -"$gate" 2>/dev/null; exit 130' INT TERM HUP
    status=0
    wait "$gate" || status=$?
    trap - INT TERM HUP
    took=$(elapsed "$start")
    if ((status)); then
        {
            echo "land: gate FAILED after $took (exit $status). Nothing was committed."
            echo "land: it tested HEAD plus only your paths, so the failure is in what you named:"
            printf '  %s\n' "${files[@]}"
            echo "--- last lines of ${log#"$top"/}"
            tail -n 60 "$log"
        } >&2
        exit 1
    fi

    # What passed must be what gets committed.
    moved=()
    for f in "${files[@]}"; do [[ $(sum "$f") == "${gated[$f]}" ]] || moved+=("$f"); done
    if ((${#moved[@]})); then
        echo "land: edited while the gate ran, so the pass does not cover them. Re-run:" >&2
        printf '  %s\n' "${moved[@]}" >&2
        exit 3
    fi
fi

# Commits are serialized too, including the ones that skipped the gate.
exec 8>"$common/land.commit.lock"
flock 8

# Main may have moved under a running gate: a landing that skipped the gate, or a plain
# `git commit`. Tracker and README commits leave the pass valid; code does not.
now=$(git rev-parse HEAD)
if [[ $now != "$base" ]]; then
    mapfile -t theirs < <(git diff --name-only "$base" "$now")
    if ((${#gated[@]})) && needs_gate "${theirs[@]}"; then
        echo "land: main moved ${base:0:7}..${now:0:7} with code changes while the gate ran (a commit that bypassed land). Re-run." >&2
        exit 3
    fi
    for f in "${theirs[@]}"; do
        [[ -n ${gated[$f]+x} ]] && { echo "land: $f was committed by someone else while the gate ran. Re-run." >&2; exit 3; }
    done
fi

# Commit by path: the index is shared, and a bare `git commit` would take whatever another
# agent has staged. New files have to be known to git before a path commit accepts them.
new=()
while IFS= read -r -d '' f; do new+=("$f"); done < <(git ls-files -z --others --exclude-standard -- "${files[@]}")
commit=("${files[@]}")
[[ -n $(git status --porcelain -- "$tracker") ]] && commit+=("$tracker")
tries=0
while :; do
    err=$({ ((${#new[@]})) && git add -- "${new[@]}"; git commit -q -m "$message" -- "${commit[@]}"; } 2>&1) && break
    # Another agent's `git add` or `git status` holds index.lock for a moment.
    if [[ $err == *index.lock* ]] && ((++tries < 10)); then sleep 1; continue; fi
    printf 'land: the commit failed:\n%s\n' "$err" >&2
    exit 1
done
sha=$(git rev-parse --short HEAD)

if ((push)); then
    if ! err=$(git push -q origin "$branch" 2>&1); then
        printf 'land: committed %s, but the push failed:\n%s\n' "$sha" "$err" >&2
        echo "land: another box pushed first. Run: git pull --rebase, then git push" >&2
        exit 4
    fi
fi

echo "landed $sha on $branch: ${#commit[@]} file(s), gate $took, queued $waited$( ((push)) && echo ", pushed")"
