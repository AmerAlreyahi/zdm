# What changed

Newest first. Versions follow [semver](https://semver.org).

## Not released yet

- **Add a server** begins with **ZDM Server**: paste the invitation, and that is all. Whoever writes the address of the server's page there is told
  where the invitation comes from.
- On the page of ZDM Server the owner walks to the folder to share and clicks it, instead of writing its path. Only folders that can be shared,
  or that lead to one, are shown.
- On that page the line around the field you write in follows its round corners.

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
