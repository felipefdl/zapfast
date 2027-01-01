#!/usr/bin/env bash
# Build the fork's ZapFast.app for this Apple silicon Mac.
#
#   fork/build.sh
#
# Upstream's packaging/macos/bundle.sh makes and signs the bundle. Set
# CODESIGN_IDENTITY to sign with a certificate; without it the signature is
# ad-hoc. See FORK.md for what that changes.
set -euo pipefail

die() {
    echo "build: $*" >&2
    exit 1
}

cd "$(dirname "${BASH_SOURCE[0]}")/.."

[ "$(uname -s)/$(uname -m)" = Darwin/arm64 ] || die "this builds on an Apple silicon Mac only"

version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
[ -n "$version" ] || die "no version in Cargo.toml"
target_dir="$(cargo metadata --locked --no-deps --format-version 1 | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"
[ -n "$target_dir" ] || die "cargo did not report a target directory"

cargo build --locked --release --bin zapfast

app="$target_dir/fork/ZapFast.app"
mkdir -p "$target_dir/fork"
bash packaging/macos/bundle.sh "$target_dir/release/zapfast" "$app" "$version"

echo "Built $app"
