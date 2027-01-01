<div align="center">

<img src="assets/logo.svg" width="88" alt="">

# Zero Download Manager

**Big files, fast and whole. Even when the connection breaks.**

A free, open source download manager for Windows, macOS and Linux, written in Rust.

[![Checks](https://github.com/AmerAlreyahi/zdm/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/AmerAlreyahi/zdm/actions/workflows/check.yml)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-6470E8)](LICENSE)
![Windows, macOS, Linux](https://img.shields.io/badge/Windows%20·%20macOS%20·%20Linux-15171c)

<img src="docs/images/downloads.png" alt="The Downloads page: a list with progress, speed and time left, and a summary of the chosen download beside it" width="100%">

<sub>The real window, with example downloads.</sub>

</div>

> [!NOTE]
> **ZDM is young.** The first version came in December 2026. It keeps itself up to date.

## Why ZDM

- **Fast.** A file arrives in up to 16 parts at once. A connection that finishes early helps the slowest one.
- **Hard to break.** Pause it, lose the connection, or restart the computer: it goes on where it stopped.
- **Honest about your files.** It never overwrites one unasked, never mixes two versions of a file, and can check the SHA-256 at the end.
- **Light.** One program. Nothing is drawn and no processor time is used while nothing runs.
- **Yours.** No account, no ads, no tracking. [What ZDM knows about you](docs/PRIVACY.md) fits on one page.

## A closer look

| Every part of a download | Pieces, connections and numbers |
|---|---|
| <img src="docs/images/one-download.png" alt="The page of one download: eight parts, 68 percent in a ring, and the whole file as small squares"> | <img src="docs/images/pieces.png" alt="The summary at the bottom of the window, showing which pieces of the file are here"> |
| **Several at once, in a light theme** | **Paste a link, and ZDM finds the file** |
| <img src="docs/images/light.png" alt="Three chosen downloads with a right-click menu, in the light theme Mist"> | <img src="docs/images/add-a-link.png" alt="The Add a link dialog with the found file, the folder and the number of connections"> |
| **The files on your server** | **Sync: see what would change first** |
| <img src="docs/images/server.png" alt="The files of a server, with tabs for sync, terminal, status, Docker and space used"> | <img src="docs/images/sync.png" alt="The Sync page: files that would be sent, deleted or kept, and why"> |

Nine themes come with it, six dark and three light, all checked for readable text.

## What works, and what comes

| | Part | State |
|---|---|---|
| ✅ | Downloads from links: parts, pause, resume, retry, speed limit, checksum, free space | Works |
| ✅ | The window: list, search, summary, page of one download, themes | Works |
| ✅ | Goes on beside the clock when the window is closed, and updates itself | Works |
| ✅ | Installers for the three systems | 0.1.0 |
| ✅ | Browser extension for Chrome, Edge and Firefox | Works; in review at the stores |
| ✅ | Many links at once, and queues with hours and days | Works |
| ✅ | Command line: `zdm add <link> --wait` | Works |
| ✅ | Rules for sites: always this folder, or this queue | Works |
| ✅ | Servers over SSH: download, upload by dragging in, rename and delete, a terminal, status and Docker | 0.1.0 |
| ✅ | Sync of a folder with one on a server. You see what would change first | 0.1.0 |
| ✅ | Brings in the sites you have in FileZilla | 0.1.0 |
| ✅ | WebDAV, for Nextcloud and storage boxes, S3, and FTP with encryption | 0.1.0 |
| ✅ | [ZDM Server](docs/SERVER.md): folders for several people, and downloads while your computer is off. For Linux and ZerOS | 0.1.0 |
| ✅ | 12 languages, and in Arabic the whole window goes from right to left | 0.2.0 |
| 🔜 | Signed installers, an outside security test | 1.0 |

The whole plan: [docs/roadmap.json](docs/roadmap.json). What changed: [CHANGELOG.md](CHANGELOG.md).

## Get it

| | |
|---|---|
| **Windows** 10 and 11 | [Setup](https://github.com/AmerAlreyahi/zdm/releases/download/v0.2.0/ZDM-Setup-0.2.0-x64.exe) |
| **macOS**, Apple chip | [Disk image](https://github.com/AmerAlreyahi/zdm/releases/download/v0.2.0/ZDM-0.2.0-macos-aarch64.dmg) |
| **macOS**, Intel | [Disk image](https://github.com/AmerAlreyahi/zdm/releases/download/v0.2.0/ZDM-0.2.0-macos-x86_64.dmg) |
| **Linux** | [AppImage](https://github.com/AmerAlreyahi/zdm/releases/download/v0.2.0/ZDM-0.2.0-x86_64.AppImage), or [.deb](https://github.com/AmerAlreyahi/zdm/releases/download/v0.2.0/zdm_0.2.0_amd64.deb) for Ubuntu and Debian |
| **ZDM Server** | [How to set it up](docs/SERVER.md) |

[All files of this version](https://github.com/AmerAlreyahi/zdm/releases/latest), with their checksums in `SHA256SUMS`.

**Windows and macOS warn you at the first start,** because ZDM isn't signed with a paid certificate yet. On Windows choose *More info*, then
*Run anyway*. On a Mac open *System Settings*, *Privacy & Security*, and choose *Open Anyway*.

**The browser extension** is in review at the stores of Chrome, Edge and Firefox. Until it is there, [add it by hand](docs/GUIDE.md).

## Build it yourself

You need [Rust](https://rustup.rs) and a C compiler. On Ubuntu or Debian also:

```bash
sudo apt install libxkbcommon-dev libxkbcommon-x11-0 libwayland-dev libx11-dev libfontconfig1-dev
```

Then:

```bash
git clone https://github.com/AmerAlreyahi/zdm && cd zdm && cargo run --release -p zdm-desktop
```

| Keys | |
|---|---|
| `Ctrl` `N` | Add a link |
| `Ctrl` `V` | Add the link you copied |
| `Ctrl` `F` | Search |
| `Ctrl` `A`, `Shift` or `Ctrl` with a click | Choose several |
| `Enter`, `Delete` | Open or remove what is chosen |

More help: [docs/GUIDE.md](docs/GUIDE.md).

## How it is built

```
protocol/   what the parts say to each other
core/       the engine: downloads links, knows nothing about windows
ui-kit/     colours, type and every control
desktop/    the window, made with Iced
update/     finds, checks and installs a newer version
door/       the private way to the ZDM that is running
cli/        zdm on the command line
extension/  for the browser, in TypeScript
```

Read [ARCHITECTURE.md](ARCHITECTURE.md) for the why, [design/](design/README.md) for the screens, and [docs/security/SECURITY.md](docs/security/SECURITY.md) for how
ZDM is kept safe.

## Take part

Ideas, faults and translations are welcome: [CONTRIBUTING.md](CONTRIBUTING.md). Found a security hole? Please [tell us privately](SECURITY.md).

## Licence

[MIT](LICENSE). The fonts in `design/fonts` are under the SIL Open Font License, and `vendor/` holds two libraries with small fixes; their
licences are beside them. The licences of everything that is built in come with each package, as `NOTICES.txt`. Names and logos of sites and files in the pictures belong to their owners.
