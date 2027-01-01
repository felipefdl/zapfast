#!/usr/bin/env bash
# Merge an upstream release into the checked-out fork branch. Never pushes.
#
#   fork/sync.sh [ref]
#
# Without a ref, merges the newest stable vX.Y.Z tag. `origin/main` works too.
# See FORK.md for the branch model and how to resolve conflicts.
set -euo pipefail

die() {
    echo "sync: $*" >&2
    exit 1
}

cd "$(dirname "${BASH_SOURCE[0]}")/.."

branch="$(git symbolic-ref --quiet --short HEAD)" || die "HEAD is detached; check out the fork branch"
[ "$branch" != main ] || die "main mirrors upstream; check out the fork branch (git switch mcp)"
[ -z "$(git status --porcelain)" ] || die "the tree is not clean; commit or stash first, or finish the merge in progress"

# A conflict resolved once is resolved, and staged, the same way next time.
git config rerere.enabled true
git config rerere.autoupdate true

git fetch origin --tags
# Mirror upstream's main. This only ever fast-forwards.
git fetch origin main:main || echo "sync: could not fast-forward local main; the merge does not need it" >&2

ref="${1:-$(git tag --list 'v*' --sort=-v:refname | awk '/^v[0-9]+\.[0-9]+\.[0-9]+$/ && !found++')}"
[ -n "$ref" ] || die "no stable vX.Y.Z tag found"
git rev-parse --verify --quiet "$ref^{commit}" >/dev/null || die "unknown ref: $ref"

if git merge-base --is-ancestor "$ref" HEAD; then
    echo "$branch already contains $ref."
    echo "Next: fork/install.sh"
    exit 0
fi

echo "Merging $ref into $branch"
if ! git merge --no-ff --no-commit "$ref"; then
    git rev-parse --verify --quiet MERGE_HEAD >/dev/null || die "the merge did not start; see git's message above"

    conflicts="$(git diff --name-only --diff-filter=U | grep -vx 'Cargo.lock' || true)"
    if [ -n "$conflicts" ]; then
        {
            echo
            echo "Conflicts to resolve:"
            while IFS= read -r file; do
                echo "  $file"
                if [ -f "$file" ]; then
                    grep -nF 'fork:' "$file" | sed 's/^/      /' || true
                fi
            done <<<"$conflicts"
            cat <<'EOF'

Take upstream's side and re-apply the fork: lines listed above, then:
  git add <files>
  git checkout MERGE_HEAD -- Cargo.lock
  cargo update --workspace
  git add Cargo.lock
  git commit --no-edit
  fork/install.sh
To give up instead: git merge --abort
EOF
        } >&2
        exit 1
    fi

    # Only Cargo.lock is left. Also replaces a resolution rerere replayed.
    git checkout MERGE_HEAD -- Cargo.lock
fi

# Adds the fork's own dependencies to the lock file and keeps every version
# already in it. Runs after a clean merge too: one that merged as text can
# still be out of date with Cargo.toml.
cargo update --workspace || die "cargo could not update Cargo.lock; fix that, then: git add Cargo.lock && git commit --no-edit"
git add Cargo.lock
git commit --no-edit

echo
echo "Fork changes on top of $ref:"
git --no-pager diff --stat "$ref" HEAD
echo
echo "Next: fork/install.sh"
