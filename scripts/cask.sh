#!/usr/bin/env bash
#
# Print the Homebrew cask for a macOS efny-terminal release.
#
#   scripts/cask.sh --version <version> --dist <dir> [--base-url <url>]
#
# <dir> holds the .app.tar.gz.sha256 files scripts/package-macos-app.sh wrote
# for aarch64-apple-darwin and x86_64-apple-darwin.

set -euo pipefail

NAME=efny-terminal
ROOT=$(cd "$(dirname "$0")/.." && pwd)

usage() {
    echo "usage: $0 --version <version> --dist <dir> [--base-url <url>]" >&2
    exit 2
}

fail() {
    echo "error: $*" >&2
    exit 1
}

version=
dist=
base_url=
while [ $# -gt 0 ]; do
    case $1 in
        --version | --dist | --base-url)
            [ $# -ge 2 ] || usage
            case $1 in
                --version) version=$2 ;;
                --dist) dist=$2 ;;
                --base-url) base_url=$2 ;;
            esac
            shift 2
            ;;
        *) usage ;;
    esac
done

[ -n "$version" ] || fail "--version is required"
[ -n "$dist" ] || fail "--dist is required"
[ -d "$dist" ] || fail "dist directory not found: $dist"
case $version in
    v*) fail "version must not start with 'v': $version" ;;
    *[!0-9A-Za-z.+-]*) fail "invalid version: '$version'" ;;
esac

base_url=${base_url:-https://github.com/escapefromny/terminal/releases/download/v#{version}}
base_url=${base_url%/}

cargo_field() {
    local value
    value=$(sed -n "s/^$1 = \"\(.*\)\"\$/\1/p" "$ROOT/Cargo.toml" | head -n 1)
    [ -n "$value" ] || fail "Cargo.toml has no $1"
    case $value in
        *\\*) fail "Cargo.toml $1 has a TOML escape, which this script does not decode" ;;
    esac
    printf '%s' "$value"
}

ruby_string() {
    printf '%s' "$1" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' -e 's/#/\\#/g'
}

desc=$(ruby_string "$(cargo_field description)")
homepage=$(ruby_string "$(cargo_field repository)")

sha256_for() {
    local file="$dist/$NAME-$version-$1.app.tar.gz.sha256" sum
    [ -f "$file" ] || fail "missing checksum file: $file"
    sum=$(awk 'NR == 1 { print $1 }' "$file")
    case $sum in
        *[!0-9a-f]*) fail "not a sha256 in $file: '$sum'" ;;
    esac
    [ ${#sum} -eq 64 ] || fail "not a sha256 in $file: '$sum'"
    printf '%s' "$sum"
}

arm_sha=$(sha256_for aarch64-apple-darwin)
intel_sha=$(sha256_for x86_64-apple-darwin)

cat <<EOF
cask "$NAME" do
  arch arm: "aarch64", intel: "x86_64"

  version "$version"
  sha256 arm:   "$arm_sha",
         intel: "$intel_sha"

  url "$base_url/$NAME-#{version}-#{arch}-apple-darwin.app.tar.gz"
  name "EFNY Terminal"
  desc "$desc"
  homepage "$homepage"

  app "EFNY Terminal.app"
  binary "#{appdir}/EFNY Terminal.app/Contents/MacOS/$NAME"

  caveats <<~EOS
    EFNY Terminal is ad-hoc signed. If macOS Gatekeeper blocks it on first launch, run:
      xattr -dr com.apple.quarantine "#{appdir}/EFNY Terminal.app"
  EOS
end
EOF
