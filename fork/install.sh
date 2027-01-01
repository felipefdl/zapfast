#!/usr/bin/env bash
# Build the fork, sign it, and install it as /Applications/ZapFast.app.
#
#   fork/install.sh
#
# Signs with the Developer ID below unless CODESIGN_IDENTITY names another
# certificate. The same certificate every time keeps the keychain's
# permission for the archive key between builds. The linked account and
# archive stay where they are: the bundle id and state folders are upstream's.
set -euo pipefail

die() {
    echo "install: $*" >&2
    exit 1
}

cd "$(dirname "${BASH_SOURCE[0]}")/.."

export CODESIGN_IDENTITY="${CODESIGN_IDENTITY:-Developer ID Application: Felipe Lima (ZGY97R7UU2)}"
bundle_id="me.paolino.fastsapp"
installed="/Applications/ZapFast.app"

grep -qF "$CODESIGN_IDENTITY" <<<"$(security find-identity -v -p codesigning)" ||
    die "no signing certificate named '$CODESIGN_IDENTITY' in the keychain"

if command -v brew >/dev/null && brew list --cask zapfast >/dev/null 2>&1; then
    die "the Homebrew cask owns $installed and would replace this build: run 'brew uninstall --cask zapfast' first"
fi

fork/build.sh

target_dir="$(cargo metadata --locked --no-deps --format-version 1 | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"
built="$target_dir/fork/ZapFast.app"
codesign --verify --strict --deep "$built"

was_running=0
if pgrep -xq zapfast; then
    was_running=1
    osascript -e "tell application id \"$bundle_id\" to quit" >/dev/null 2>&1 || true
    for _ in $(seq 1 20); do
        pgrep -xq zapfast || break
        sleep 0.5
    done
    pgrep -xq zapfast && pkill -x zapfast
    while pgrep -xq zapfast; do sleep 0.2; done
fi

rm -rf "$installed"
ditto "$built" "$installed"
codesign --verify --strict --deep "$installed"

echo "Installed $installed, signed by:"
codesign -dvv "$installed" 2>&1 | sed -n 's/^Authority=/  /p' | head -n 1

if [ "$was_running" = 1 ]; then
    open "$installed"
fi
