#!/usr/bin/env bash
# Signs a release: writes SHA256SUMS for every file in the folder and SHA256SUMS.sig, a base64 Ed25519
# signature over it made with the RELEASE_SIGNING_KEY secret (a PEM private key). The updater only takes
# files listed in a SHA256SUMS signed by a key pinned in assets/release-keys.json, so this refuses a key
# that isn't pinned there.
# Usage: RELEASE_SIGNING_KEY="$(cat release-1.pem)" dev/sign-release.sh <release folder> [pinned keys json]
set -euo pipefail

dir=${1:?usage: sign-release.sh <release folder> [pinned keys json]}
keys=$(realpath "${2:-$(dirname "$0")/../assets/release-keys.json}")
if [ -z "${RELEASE_SIGNING_KEY:-}" ]; then
    echo "RELEASE_SIGNING_KEY is not set: add it to the github-pages environment's secrets" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
chmod 700 "$work"
(umask 077 && printf '%s\n' "$RELEASE_SIGNING_KEY" > "$work/key.pem")

public=$(openssl pkey -in "$work/key.pem" -pubout -outform DER | tail -c 32 | base64 | tr '+/' '-_' | tr -d '=\n')
if ! grep -q "\"$public\"" "$keys"; then
    echo "The release signing key is not pinned in $keys, so no installed copy would accept this release" >&2
    exit 1
fi

cd "$dir"
rm -f SHA256SUMS SHA256SUMS.sig
find . -maxdepth 1 -type f -printf '%f\n' | LC_ALL=C sort | while IFS= read -r file; do
    sha256sum -- "$file"
done > "$work/SHA256SUMS"
if [ ! -s "$work/SHA256SUMS" ]; then
    echo "No release files in $dir" >&2
    exit 1
fi

openssl pkeyutl -sign -rawin -inkey "$work/key.pem" -in "$work/SHA256SUMS" -out "$work/signature"
openssl pkey -in "$work/key.pem" -pubout -out "$work/public.pem"
openssl pkeyutl -verify -rawin -pubin -inkey "$work/public.pem" -in "$work/SHA256SUMS" -sigfile "$work/signature" > /dev/null

cp "$work/SHA256SUMS" SHA256SUMS
base64 -w0 "$work/signature" > SHA256SUMS.sig
echo "Signed $(wc -l < SHA256SUMS) release files with key $public"
