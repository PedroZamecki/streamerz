#!/usr/bin/env bash
# Compute the version from the same history for a PR merge tree and the main merge.
# "publish <tag>" instead checks, right before publishing, that this run may still publish.
set -euo pipefail

event=${1:?event}
if [[ $event == publish ]]; then
    tag=${2:?tag}
    repo=${GH_REPO:?repository}
    head=$(git rev-parse HEAD)
    # A rerun of an older run doesn't see newer tags in its history: it must not replace newer repositories,
    # not even those of a newer run that deployed and failed before tagging.
    tip=$(gh api "repos/$repo/git/ref/heads/main" --jq .object.sha)
    if [[ $tip != "$head" ]]; then
        echo "::error::Not publishing $tag: main moved on from $head to $tip. The newest run of main releases these commits."
        exit 1
    fi
    if tagged=$(git rev-parse --verify --quiet "refs/tags/$tag^{commit}") && [[ $tagged != "$head" ]]; then
        echo "::error::Not publishing $tag: the tag already belongs to $tagged."
        exit 1
    fi
    exit 0
fi
tags=$(git tag --list 'v[0-9]*')
matches=()
while IFS= read -r tag; do
    if [[ $tag =~ ^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]]; then
        matches+=(--match "$tag")
    fi
done <<< "$tags"
last=
if (( ${#matches[@]} )); then
    last=$(git describe --tags --first-parent --abbrev=0 "${matches[@]}" HEAD 2>/dev/null) || last=
fi
log=$(git log --no-merges --format=%s "${last:+$last..}HEAD")
IFS=. read -r major minor patch <<< "${last#v}"
major=${major:-0}
minor=${minor:-0}
patch=${patch:-0}

if grep -qE '^[a-z]+(\([^)]*\))?!:' <<< "$log"; then
    major=$((major + 1)); minor=0; patch=0
elif grep -qE '^feat(\([^)]*\))?:' <<< "$log"; then
    minor=$((minor + 1)); patch=0
elif grep -qE '^(fix|perf)(\([^)]*\))?:' <<< "$log" || [[ $event != push ]]; then
    patch=$((patch + 1))
else
    echo "No release commits since ${last:-the start of the repository}."
    exit 0
fi

next="$major.$minor.$patch"
# A version chosen by hand wins over the commit types, until that version has been released.
if [[ -f packaging/next-version ]]; then
    pinned=$(<packaging/next-version)
    if [[ $pinned != "${last#v}" && $(printf '%s\n' "${last#v}" "$pinned" | sort -V | tail -n1) == "$pinned" ]]; then
        next=$pinned
    fi
fi

printf 'tag=v%s\nlast=%s\n' "$next" "$last" >> "${GITHUB_OUTPUT:?output file}"
