#!/usr/bin/env bash
# Find a successful build of the merged PR with both release artifacts available. Without one the release
# still happens, built again from the merged tree, and the run says so in a warning.
set -euo pipefail

want=${1:?version and tree}
repo=${GH_REPO:?repository}
rebuild() {
    echo "::warning::Building this release again instead of publishing the pull request's binaries ($want): $1."
    exit 0
}
# The protected branch uses merge commits. A direct push has no PR parent.
if ! head=$(git rev-parse --verify --quiet HEAD^2); then
    rebuild "this commit isn't a pull request merge"
fi
runs=$(gh api --paginate "repos/$repo/actions/workflows/build.yml/runs?event=pull_request&status=success&head_sha=$head&per_page=100" \
          --jq ".workflow_runs[] | select(.head_repository.full_name == \"$repo\") | .id")
for id in $runs; do
    names=$(gh api --paginate "repos/$repo/actions/runs/$id/artifacts?per_page=100" \
               --jq '.artifacts[] | select(.expired == false) | .name')
    if grep -Fqx "streamerz-windows-$want" <<< "$names" && grep -Fqx "streamerz-linux-$want" <<< "$names"; then
        echo "Reusing the binaries of run $id."
        printf 'run=%s\n' "$id" >> "${GITHUB_OUTPUT:?output file}"
        exit 0
    fi
done
rebuild "no successful run of $head still has both (expired or deleted, or the merged tree or version differs)"
