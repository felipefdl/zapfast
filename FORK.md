# Personal fork of ZapFast

This is a single-user fork of [crmne/zapfast](https://github.com/crmne/zapfast), for personal use only. It is not meant for distribution or for contributing back.

It adds an MCP server with its own tab in the app, served as Streamable HTTP on localhost and protected by a fixed bearer token. This deliberately ignores upstream's "No automation" product boundary. WhatsApp's terms forbid automated use and it bans accounts for it; the owner accepts that risk. Every other rule in `AGENTS.md` still applies.

## Branches

- `main` mirrors `origin/main` (upstream). Never commit to it.
- `mcp` holds the fork's work. Upstream releases are merged into it, not rebased, so a conflict is resolved once and no force-push is needed.
- `origin` is upstream. `fork` is the personal remote, and the only one to push to.

## Hooks

Fork logic lives in new files. An edit to an upstream file is only a hook (a `mod` line, an enum variant, a match arm, one call) tagged with a comment containing `fork:`. Do not reformat, reorder or refactor upstream code.

```sh
rg 'fork:' src Cargo.toml   # every hook in upstream code
```

The line near the top of `AGENTS.md` that points here is the one edit without a tag.

## Sync with upstream

```sh
git switch mcp
fork/sync.sh                # newest stable release tag
fork/sync.sh origin/main    # or any other ref
```

The script needs a clean tree. It fetches upstream, fast-forwards local `main`, turns on `git rerere` for this repository, and merges. It never pushes.

Conflicts:

- `Cargo.lock`: take upstream's copy and let cargo add the fork's dependencies back. The script does this by itself when it is the only conflict.
- A hook: take upstream's side and re-apply the one line tagged `fork:`. The script lists the tagged lines in each conflicted file, and the commands to finish.

## Build and install

```sh
fork/install.sh   # release build, signed, copied to /Applications
fork/build.sh     # the signed or ad-hoc bundle only
```

`fork/build.sh` builds a release binary for Apple silicon and passes it to upstream's `packaging/macos/bundle.sh`, which makes and signs the app. The result is `fork/ZapFast.app` inside cargo's target directory. It is not notarized and contains no Intel build.

`fork/install.sh` runs that build signed with the owner's Developer ID certificate (or `CODESIGN_IDENTITY`), quits ZapFast, replaces `/Applications/ZapFast.app`, and starts it again if it was running. It refuses while the Homebrew cask is installed, since an upgrade of the cask would replace the fork.

In omp, `/skill:fastzap-update` does the whole update: sync, resolve the merge, check, install, push.

The fork never checks for, downloads or installs upstream releases: a hook in `src/updates.rs` refuses. Settings still shows upstream's update options; they do nothing here, and the status reads "Could not check: This fork is updated by hand".

## Data and signing

The bundle id (`me.paolino.fastsapp`), the state folders and the keychain entry names are upstream's, so the fork uses the existing linked account and archive. It replaces the upstream app rather than running beside it. Back up the state folder before the first run.

The archive is encrypted with a key in the macOS keychain. Upstream releases are signed with upstream's Developer ID; `fork/install.sh` signs with the owner's, and `fork/build.sh` alone signs ad-hoc. If macOS denies access to the key, ZapFast reports an error and leaves the archive and the key as they are.

Unverified:

- macOS is expected to ask for access to the archive key on the first run of a fork build. With ad-hoc signing it is expected to ask again after every build, because each build has a new signature. Signing with the same certificate should keep the permission between builds.
- Microphone, camera, notification and start-at-login permissions may need to be granted again for the same reason.
- Returning to an upstream release should work, but has not been tried with an archive a newer fork build has opened.
