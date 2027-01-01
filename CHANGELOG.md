# What changed

Newest first. Versions follow [semver](https://semver.org).

## Next

- The browser extension only hands downloads to ZDM, and has a new look: one window with two switches, for everything and for the site in front.
- No window comes up any more when ZDM takes a download.
- When ZDM is closed or not installed, the extension says so and offers one button to start or get it. Its icon has a mark until ZDM is reached.
- A download from the browser starts ZDM beside the clock, without opening its window.
- The sidebar has icons and shows your queues. Each queue has a page of its own, and every part folds.
- Settings are drawn anew. **Servers** is a tab of its own and can be switched off: ZDM is then only a download manager. Your servers stay saved,
  and ZDM asks first when files are still on their way.
- The side buttons of the mouse go back and forward, through the pages and through the folders of a server.
- **Less movement** in Settings keeps everything still.
- The pages of the extension in the stores of Chrome, Edge and Firefox open from Settings.
- Nothing runs over the edge of its card, button or window any more, in any language, however long a name or an error is.
- Nine themes in place of 18: six dark, three light, with the colours they had. Who used another one gets the one that comes nearest.
- **Soft gradient** in Settings, **Appearance**: a quiet run of the theme's colour around the page. It is off until you want it.
- On Windows the taskbar shows the icon of ZDM, and the window has round corners on Windows 11.

## 0.2.0, 29 December 2026

- ZDM speaks 12 languages: English, Arabic, German, Spanish, French, Indonesian, Brazilian Portuguese, Turkish, Russian, Hindi, Japanese and
  Chinese. It takes the one of the computer, or the one chosen in Settings, Appearance. In Arabic the whole window goes from right to left.

## 0.1.0, 29 December 2026

- Downloads links in up to 16 parts that help each other. Goes on after a pause, a lost connection or a restart.
- Marks finished files as coming from the internet, so that Windows and macOS ask before one is opened.
- Checks the SHA-256, the free space and whether the file changed on the site. Never overwrites a file.
- One speed limit for everything, and a number of downloads at once.
- Finished files show their real icon on Windows and macOS. Linux shows the type.
- Servers: sign in over SSH, walk through the folders, and download files or whole folders in parts, with pause and resume. ZDM shows the
  key of a new server before it signs in, and stops when a known one has changed.
- The status of a Linux server, with its disks and busiest tasks, and its Docker containers: their log, start and stop.
- WebDAV, for Nextcloud and storage boxes: folders, downloads in parts, uploads, renaming and deleting. A certificate that a NAS
  has made itself can be checked and trusted.
- S3, as Amazon, Backblaze, Hetzner and MinIO have it: buckets, downloads in parts, uploads in parts, renaming files and deleting.
- FTP with encryption (FTPS), as most web hosts have it. Never without.
- What takes room on a server, folder by folder.
- After a restart ZDM connects by itself to servers that downloads wait for.
- A terminal on the server, with colours, copy and paste, and 10,000 lines to scroll back to.
- The sites of FileZilla can be brought in, with their passwords.
- Sync of a folder here with one on a server, in both directions. ZDM first shows what it would send, delete and keep.
- Uploads by dragging files and folders in: whole or not at all, and never over another file unasked. New folders, renaming and deleting.
- Rules for a site: always this folder, these connections or this queue.
- The command line: `zdm add`, `list`, `pause`, `resume`, with `--wait` and `--json` for scripts.
- A finished file that was moved or deleted says so.
- Settings: folder, categories, connections, how many at once and a speed limit; the look; updates.
- Many links at once, also as a series such as `part-[01-20].zip`.
- Queues: downloads that only run at some hours and days, with a night queue from the start.
- The window: Downloads page with search and filters, summary on the side or at the bottom, a page for each download, 18 themes.
- Everything in the window can be reached with the keyboard.
- An icon beside the clock: downloads go on when the window is closed. A second start shows the open window.
- Installers: a setup for Windows, a disk image for both kinds of Mac, an AppImage and a .deb for Linux.
- Signed updates: ZDM only installs what was signed with our key.
- ZDM Server, for Linux: folders for several people, invitations, downloads while your computer is off, SFTP for FileZilla. It tells Jellyfin
  about new files, and hands magnet links to Transmission.
- A link can go to a ZDM Server instead of this computer, from ZDM and from the browser.
- The browser extension for Chrome, Edge and Firefox hands downloads over, with the sign-in for that one site. ZDM keeps it in memory only,
  and never sends it to another site.
