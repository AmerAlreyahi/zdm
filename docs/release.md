# Releases and updates

**Every version updates itself, 0.1.0 included.** A version without this could never be reached again.

## How it works

1. A tag `v0.1.0` makes CI build Windows, macOS and Linux (`.github/workflows/release.yml`, scripts in `packaging/`).
2. CI makes a **draft** release here with the finished files and `latest.json`.
3. `latest.json` names each file with its SHA-256 and is signed with a key only the owner and CI have. ZDM has the public half
   built in, so changing the files or the page of a release is not enough to make ZDM install something else.
   **What this doesn't stop:** somebody who takes over the whole GitHub account could push a tag and have CI sign it. Only the environment
   `release` holds the key, for tags `v*`. To close this too, take the key out of GitHub and sign each `latest.json` on the owner's computer.
4. The owner tries the draft and presses Publish. Nothing goes out before that.
5. ZDM looks once a day, tells the person, and installs when nothing is running or when asked. It never goes back to an older version.

| What | Updated by |
|---|---|
| ZDM on Windows, macOS, AppImage | Itself |
| ZDM as `.deb` or `.rpm` | It tells the person; the package system installs |
| ZDM Server on ZerOS | ZerOS, from ZerOStore |
| ZDM Server on Linux | By hand with the new `.deb`, until it has a package source of its own |
| The extension | The browsers' stores |

ZDM and the extension can differ in age: both say which protocol they speak, and ZDM accepts the version before.

## Once, before 0.1.0

- [x] The signing key is made and stored as the CI secret `ZDM_SIGNING_KEY`. The owner keeps a copy in a password manager. **If it is lost,
      installed copies can never update. If it leaks, others can sign.**
- [ ] The privacy text and the licence for users.
- [ ] Signing for Windows and macOS decided. Without it both systems warn people at the first start.

## Every time

1. The gate and CI are green. Security scan and clean-up done.
2. **Update test:** build two versions with `ZDM_UPDATE_TEST=http://127.0.0.1:8765/`, serve the newer one there with a list signed by
   `cargo run -p zdm-update --example sign`, press "Restart now" in the older one **in the middle of a download**. The file must arrive whole.
3. The owner says yes to this version. Tag. CI makes the draft.
4. The owner publishes. That also puts the image of ZDM Server at `ghcr.io/ameralreyahi/zdm-server`; the first time, make it public in the
   settings of the package. Download every file again and compare with `SHA256SUMS`.

A bad version is never withdrawn silently: make a higher one, and delete the bad one so new people don't get it.
