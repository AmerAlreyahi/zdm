# Architecture

How ZDM is built, and what is still to come. What comes when: [docs/roadmap.json](docs/roadmap.json). Decisions: [AGENTS.md](AGENTS.md).

## The parts, in plain words

| Part | Who has it | What it does | In 1.0 |
|---|---|---|---|
| **ZDM** | Everyone, every day | The download manager. Works alone, without a server or an account. Also opens servers (SFTP, FTP, WebDAV, S3) | Yes |
| **ZDM extension** | Everyone who wants it | Hands downloads and links from the browser to ZDM. Nothing else | Yes |
| **ZDM Server** | People with a home server or a company | One central place: files, who may see what, sync, and downloads while the PC is off | Yes |

One program does it all: with its window closed ZDM stays beside the clock, and the browser starts the same program to
pass a message on. Nothing else has to be installed, signed or updated.

**No separate client.** To share files from a machine, install ZDM Server on it. So ZDM has no "Computers"
page either: a ZDM Server is one of your servers, beside SFTP, FTP, WebDAV and S3.

**When the extension is missing.** ZDM can't look into a browser. It knows only whether the extension has ever spoken to it.
So: find the installed browsers, and if one has never called, show a small question above the speed in the sidebar, with the link.
"Not now" waits 30 days, "Don't ask again" is kept for each browser. The link is one constant (`EXT_LINK`); until the stores
it is this repository.

## 1. Folders: one repository, separate parts

```
zdm/
  core/        engine and protocols, knows nothing about windows
  protocol/    the messages the parts send each other, one place
  update/      finds, checks and installs a newer version
  packaging/   installers for the three systems
  ui-kit/      colours, fonts, buttons, tables
  desktop/     ZDM window and tray          -> zdm-desktop
  server/      ZDM Server: the Docker image for ZerOS. The same engine and service, people and folders,
               and its web page (plain JavaScript, no build, the styles of the design)
  cli/         command line and MCP         -> zdm
  extension/   browser extension, TypeScript, own package and tests
  design/      approved screens and tokens
  docs/
```

Rules: `core` never depends on a window. `desktop` runs the engine; `cli` and the browser reach it through the private door, in the words of `protocol`.
`server` and `extension` build and release on their own. One repository because a protocol change touches several
parts at once; separate repositories would let versions drift apart.

`zdm-desktop` isn't called `ZDM.exe`: Windows can't tell it from the command `zdm.exe` in the same folder.

## 2. How a browser download travels

1. The extension sees a download starting (Chrome, Edge: `downloads.onDeterminingFilename`; Firefox has no such event,
   so there it cancels after `downloads.onCreated`. To be proven in 0.2.0).
2. It sends address, name, referrer and that site's sign-in to `zdm-desktop`, which the browser starts for each message (native
   messaging, `desktop/src/bridge.rs`).
3. That copy checks the message and asks the running ZDM through a private door (`door/`): a socket or pipe only this
   person can use, and the running ZDM must first prove itself with a secret. If ZDM is closed, it is started. No network port is opened.
4. The browser's own download is cancelled only after ZDM says it has the file. Otherwise the browser goes on.

## 3. What the engine must do

Send a site's sign-in, referrer and headers with a link. Let connections help each other at the end, so a slow part doesn't hold up the
file. Queues with days and hours, speed by time of day and for one download. Categories and rules for a site. Many links at once.
A look at the free space first. Protected (DRM) video stays impossible, and store rules forbid some sites.

## 4. Window technology

**Look.** Own colours (charcoal and iris; mist by
day), one raised sheet, sans titles, serif only for figures, rows rounded when chosen. 18 themes, all checked for readable
text (`design/source/themes.py`).

**Iced 0.14.** Rust, one native program, and enough for tables, bars and short fades. Look again only if the terminal or lists of 100,000
rows fail their tests.

Motion: 120 to 240 ms fades and small moves, progress once a second, nothing while idle. Board `KitMotion`.
Settings: a page with tabs.

Costs to know about:
- Servers (`servers/`): `russh` for SSH and SFTP, our own WebDAV over `reqwest`, `keyring` for passwords. The engine only knows `core/src/remote.rs`. Tested against a server made in the test and against OpenSSH.
- The terminal has its own widget (`terminal/`): `alacritty_terminal` understands the bytes, we draw. Proven on 26 December 2026: a whole
  screen takes 3 ms with a graphics card and 10 ms without. Arabic stands letter by letter and left to right, as in most terminals.
- Lists with 100,000 files must draw only visible rows.
- Screen readers don't work with Iced 0.14 yet.
- Dragging files *out* of the window isn't available; dropping in is.

**Pictures of files.** Finished files show the system's own icon, so a program shows its real one (Windows: the shell's
icon and thumbnail calls; macOS: Quick Look and `NSWorkspace`; Linux: thumbnails and icon theme). Unfinished ones show their
type, because the icon inside a program can't be read before it is here. To be proven in 0.1.0 on each system.

**Progress.** One solid bar for the whole file. Its parts appear only under "Connections" and "Pieces".

## 5. ZDM Server

It runs the engine on the server, so downloads go on while the PC is off. One program, two packages:

| Where | Package | Why |
|---|---|---|
| ZerOS | Docker app from ZerOStore | ZerOS brings the sign-in, updates and backups |
| Any Linux server | A `.deb`, running as a system service under its own user. No Docker needed | Nothing to add between the program and the files |

On a virtualisation host, install it in a virtual machine, never on the host: the host can reach every machine's disk. Give it only the
folders to share. Sync also copies mistakes and deletions, so it isn't a backup.

| Topic | Plan |
|---|---|
| Page | Port behind the ZerOS sign-in. ZerOS puts its sign-in before each app's web port, but only if the recipe gives that port no address of its own |
| Folders | `/DATA/Downloads`, `/DATA/Media` and others the owner picks. Own data in `${APP_DATA_DIR}`. ZerOS makes shared folders for root, so there it runs as root without any capability; with Docker alone as user 1000. Jellyfin can read the files either way |
| ZDM connections | Port 7422, SSH keys. ZerOS doesn't protect non-web ports, so ZDM must do this itself |
| FileZilla | Port 7423, SFTP with name and password. Off until someone needs it. No plain FTP |
| From outside | Tailscale. No port opened on the router |
| Jellyfin | Its API can be asked to scan the library (`POST /Library/Refresh` with a key). To be tried on a real one |
| Transmission | ZDM Server hands it magnet links and shows its progress, over its RPC. No torrent engine of our own before 1.0 |

**People, not accounts.** The server's owner makes each person on the server: name, folders, read or write, end date.
An invitation (works once) sets up the ZDM app by key; name and password serve FileZilla. Each person sees only their
folders. No online account exists.

Rights are checked on the server for every request. Wrong passwords are slowed down and blocked.

## 6. Updates

See [docs/release.md](docs/release.md). In short: each release here holds the installers and a signed list, and ZDM trusts the signature, not GitHub.

## 7. To add something

| To add | Change | Test |
|---|---|---|
| A theme | `design/source/themes.py`, then the interface's theme list | Contrast in the gate |
| A screen | `design/source`, approved there first, then `desktop/` | A picture compared with the approved one |

More recipes come with the code.
