#!/usr/bin/env bash
# Publishes a tagged release on GitHub (omad-sylh): builds the tag from a clean clone,
# packs the x86_64 binary under a name mise's github backend picks for Linux x86_64,
# writes checksums.txt, and creates the release with notes from `br changelog`.
#
# A release candidate's tag, vX.Y.Z-rc.N (N from 1), is published as a GitHub
# pre-release (omad-8c50i.1). mise's `latest` and GitHub's Latest skip pre-releases, so
# `mise use -g github:a44-io/omaddons` keeps installing the last release, and testing
# pins the candidate: `mise use -g github:a44-io/omaddons@X.Y.Z-rc.N`.
#
# Run it after the tag commit (the version bump, and for a release the contract release
# step) is pushed with its tag. Nothing is published until every check passes.
#
# Usage: scripts/release.sh <tag> [--draft] [--dry-run] [--notes <file>]
#   --draft          publish as a draft (mise ignores drafts: use it to look first)
#   --dry-run        every step but publishing: build, check and pack the tag, write its
#                    notes, keep them (their directory is the one stdout line) and print
#                    the gh command; the tag need not be pushed yet
#   --notes <file>   a summary to put above the changelog
set -euo pipefail

repo=a44-io/omaddons
tag=""
draft=()
dry_run=0
summary=""
while (($#)); do
    case $1 in
        --draft) draft=(--draft) ;;
        --dry-run) dry_run=1 ;;
        --notes)
            summary=${2:?release: --notes needs a file}
            shift
            ;;
        -*) echo "release: unknown option $1" >&2; exit 2 ;;
        *) tag=$1 ;;
    esac
    shift
done
[[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-rc\.[1-9][0-9]*)?$ ]] ||
    { echo "release: a tag like v1.2.3, or a release candidate's v1.2.3-rc.1, is required, got '$tag'" >&2; exit 2; }
[[ -z $summary || -f $summary ]] || { echo "release: no notes file $summary" >&2; exit 2; }
version=${tag#v}
# The release a candidate is of; empty for a release.
candidate_of=""
if [[ $version == *-rc.* ]]; then candidate_of=${version%%-rc.*}; fi
root=$(git rev-parse --show-toplevel)
fail() { echo "release: $*" >&2; exit 1; }

# stdin to stdout with < and > escaped as HTML entities outside `code spans`: the
# backtick-separated fields at odd positions are prose.
escape_outside_code() {
    awk 'BEGIN { FS = OFS = "`" } {
        for (i = 1; i <= NF; i += 2) { gsub(/</, "\\&lt;", $i); gsub(/>/, "\\&gt;", $i) }
        print
    }'
}

git -C "$root" rev-parse -q --verify "refs/tags/$tag^{commit}" >/dev/null || fail "no tag $tag in this checkout"
if ! git -C "$root" ls-remote --exit-code --tags origin "refs/tags/$tag" >/dev/null; then
    ((dry_run)) || fail "push the tag first: git push origin $tag"
    echo "release: dry run: $tag is not on origin yet; a real run needs git push origin $tag" >&2
fi
if gh release view "$tag" -R "$repo" >/dev/null 2>&1; then fail "$tag already has a release"; fi
# The changelog's base: the newest release tag before this one, never a candidate's, so
# each candidate's notes and its release's cover everything since the last release.
previous=$(git -C "$root" describe --tags --abbrev=0 --exclude 'v*-rc.*' "$tag^" 2>/dev/null) || previous=""
if [[ -n $candidate_of ]]; then
    kind="a release candidate of $candidate_of, published as a pre-release"
else
    kind="a release"
fi

work=$(mktemp -d)
# A dry run that got through keeps its notes and archive for reading.
keep=0
cleanup() { ((keep)) || rm -rf -- "$work"; }
trap cleanup EXIT
git clone -q --depth 1 --branch "$tag" "file://$root" "$work/src"
declared=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$work/src/Cargo.toml" | head -n1)
[[ $declared == "$version" ]] || fail "$tag's Cargo.toml says version $declared"

echo "release: building $tag ($kind; changes since ${previous:-the first commit}) from a clean clone" >&2
(cd "$work/src" && cargo build --release --locked)
binary=$work/src/target/release/omaddons
said=$("$binary" --version)
[[ $said == "omaddons $version" ]] || fail "the build says '$said', not 'omaddons $version'"

# The binary at the archive's root, beside the license and README: mise's github backend
# links <installs>/<tool>/<version>/omaddons onto PATH.
name=omaddons-$version-x86_64-unknown-linux-gnu
mkdir "$work/pack"
cp "$binary" "$work/src/LICENSE" "$work/src/README.md" "$work/pack/"
tar -C "$work/pack" --owner=0 --group=0 --numeric-owner -czf "$work/$name.tar.gz" omaddons LICENSE README.md
(cd "$work" && sha256sum "$name.tar.gz" >checksums.txt)

# The notes: the summary, how to install, and the beads closed since the previous tag.
# br prints JSON when BR_OUTPUT_FORMAT asks for it (agent sessions do), so it is unset.
{
    if [[ -n $candidate_of ]]; then
        echo "> [!NOTE]"
        echo "> A release candidate of omaddons $candidate_of, for testing. It is a pre-release, so \`mise use -g github:$repo\` and \`mise upgrade\` keep installing the latest release until $candidate_of is out."
        echo
    fi
    [[ -n $summary ]] && { cat "$summary"; echo; }
    echo "## Install"
    echo
    echo "Linux x86_64, glibc 2.39 or newer (Arch, Omarchy), with mise (Omarchy ships it):"
    echo
    echo '```bash'
    if [[ -n $candidate_of ]]; then
        echo "mise use -g github:$repo@$version"
    else
        # mise reuses a version it already has (omad-9l6g4), so `use` alone keeps an
        # earlier release.
        echo "mise use -g github:$repo      # if you don't have omaddons yet"
        echo "mise upgrade github:$repo     # if you have an earlier release"
    fi
    echo '```'
    echo
    echo "Or download \`$name.tar.gz\`, check it with \`sha256sum -c checksums.txt\` and put \`omaddons\` on your \`PATH\`."
    echo
    if [[ -n $previous ]]; then
        echo "## Changes since $previous"
        echo
        echo "From the project's issue tracker (\`br changelog --since-tag $previous\`)."
        echo
        # A title's <word> outside backticks would be read as an HTML tag and vanish;
        # inside a code span GitHub shows it as written, so only the rest is escaped.
        (cd "$root" && env -u BR_OUTPUT_FORMAT br changelog --since-tag "$previous" --no-color) |
            sed -e '1d' -e 's/^\([A-Z][A-Za-z ]*\):$/### \1/' | escape_outside_code
    fi
} >"$work/notes.md"

create=(gh release create "$tag" -R "$repo" --verify-tag ${draft[@]+"${draft[@]}"})
if [[ -n $candidate_of ]]; then create+=(--prerelease); fi
create+=(--title "omaddons $version" --notes-file "$work/notes.md" "$work/$name.tar.gz" "$work/checksums.txt")

if ((dry_run)); then
    # The notes and what would be uploaded, not the clone and its build.
    rm -rf -- "$work/src" "$work/pack"
    keep=1
    echo "release: dry run of $tag ($kind): every check passed, nothing was published" >&2
    echo "release:   notes: $work/notes.md" >&2
    echo "release:   files: $work/$name.tar.gz $work/checksums.txt" >&2
    echo "release:   would run: $(printf '%q ' "${create[@]}")" >&2
    echo "$work"
    exit 0
fi

"${create[@]}"
echo "release: $tag published ($kind): https://github.com/$repo/releases/tag/$tag" >&2
echo "release: export the bar widget at $tag into a checkout of a44-io/omaddons-omarchy: argc widget-publish <checkout> (from a clean tree at $tag)" >&2
if [[ -n $candidate_of ]]; then
    echo "release: test it as users install it: mise use -g github:$repo@$version" >&2
fi
