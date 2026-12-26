#!/usr/bin/env bash
#
# List the release assets a re-run may upload without replacing anything.
#
#   gh release view "$TAG" --json assets --jq '.assets[].name' |
#     scripts/missing_assets.sh <dist>

set -euo pipefail

[ $# -eq 1 ] || { echo "usage: $0 <dist>" >&2; exit 2; }
dist=${1%/}
[ -d "$dist" ] || { echo "error: dist directory not found: $dist" >&2; exit 1; }

published=$(cat)

is_published() {
    printf '%s\n' "$published" | grep -qxF -- "$1"
}

missing=
found=0
for tarball in "$dist"/*.tar.gz; do
    [ -e "$tarball" ] || continue
    found=1
    name=${tarball##*/}
    [ -f "$tarball.sha256" ] || { echo "error: no checksum file for $tarball" >&2; exit 1; }
    have=0
    is_published "$name" && have=$((have + 1))
    is_published "$name.sha256" && have=$((have + 1))
    case $have in
        0) missing="$missing$tarball"$'\n'"$tarball.sha256"$'\n' ;;
        1)
            echo "error: the release has only one of $name and $name.sha256." \
                "Delete the release and re-run to publish a consistent set." >&2
            exit 1
            ;;
    esac
done
[ "$found" = 1 ] || { echo "error: no tarballs in $dist" >&2; exit 1; }

printf '%s' "$missing"
