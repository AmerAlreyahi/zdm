# Releases and updates

**Every version updates itself, 0.1.0 included.** A version without this could never be reached again.

## How it works

1. A tag `v0.1.0` makes CI build Windows, macOS and Linux.
2. CI makes a **draft** release here with the finished files and `latest.json`.
3. `latest.json` names each file with its SHA-256 and is signed with a key only the owner and CI have. ZDM has the public half
   built in. Someone who breaks into the GitHub account still can't make ZDM install anything.
4. The owner tries the draft and presses Publish. Nothing goes out before that.
5. ZDM looks once a day, tells the person, and installs when nothing is running or when asked. It never goes back to an older version.

| What | Updated by |
|---|---|
| ZDM on Windows, macOS, AppImage | Itself |
| ZDM as `.deb` or `.rpm` | It tells the person; the package system installs |
| ZDM Server on ZerOS | ZerOS, from ZerOStore |
| ZDM Server on Linux | Its own package source, to be set up in 0.4.0 |
| The extension | The browsers' stores |

ZDM and the extension can differ in age: both say which protocol they speak, and ZDM accepts the version before.

## Once, before 0.1.0

- [ ] Make the signing key on the owner's computer, keep a copy in a password manager, store it as a CI secret. **If it is lost,
      installed copies can never update. If it leaks, others can sign.**
- [ ] The privacy text and the licence for users.
- [ ] Signing for Windows and macOS decided. Without it both systems warn people at the first start.

## Every time

1. The gate and CI are green. Security scan and clean-up done.
2. **Update test:** install the version before, let it find the new one from a test place, and check that queue and settings are still there.
3. The owner says yes to this version. Tag. CI makes the draft.
4. The owner publishes. Download every file again and compare with `SHA256SUMS`.

A bad version is never withdrawn silently: make a higher one, and delete the bad one so new people don't get it.
