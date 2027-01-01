---
name: fastzap-update
description: Updates this personal ZapFast fork from upstream and reinstalls it. Use when asked to update, sync, or rebuild the fork, or when a new upstream ZapFast release is out.
---

Bring the `mcp` branch up to the newest upstream release, then install the result. `FORK.md` holds the branch model and the hook convention; read it first.

1. **Start clean.** `git switch mcp`; `git status --short` must print nothing. Uncommitted work: stop and ask what to do with it.
2. **Merge.** Run `fork/sync.sh` (newest stable tag), or `fork/sync.sh <ref>` when the user named one. "Already up to date" skips to step 5.
3. **Resolve conflicts** when the script stops. For each conflicted file:
   - Take upstream's side of every hunk, then put back each line the script listed as tagged `fork:`, adapted to the code upstream now has around it (a renamed type, a moved match, a new argument).
   - A hook whose anchor upstream deleted or rewrote: find where that behaviour lives now with `rg`, and hook there. Logic stays in the fork's own files (`src/mcp/`, `src/app/mcp.rs`, `src/archive/mcp.rs`, `src/backend/worker/mcp.rs`, `src/ui/mcp.rs`).
   - Never resolve by editing upstream code beyond the hook.
   Finish with the commands the script printed. Done when `git diff --name-only --diff-filter=U` is empty and the merge is committed.
4. **Fix what the merge broke without conflicting.** Upstream changes an enum, a signature or a test list the fork uses, and git merges it silently. Run, in Herdr when `$HC_TERMINAL_ID` is set:
   ```sh
   cargo check --all-targets --all-features
   cargo test --all-features mcp
   cargo clippy --all-targets --all-features -- -D warnings
   ```
   Fix every error in the fork's files, or with a new `fork:` hook when an upstream match needs an arm. Commit the fixes on `mcp` as their own commit. Done when all three pass.
5. **Install.** Run `fork/install.sh`. It builds a release, signs it with the Developer ID, and replaces `/Applications/ZapFast.app`, restarting ZapFast if it was running. Done when it prints `Installed`.
6. **Push.** `git push fork mcp`. Never push to `origin`, never force.
7. **Report** the upstream version merged, each conflict and how it was resolved, every hook that moved, and the checks' results. Say that the MCP tab and a tool call were not tried unless you tried them.
