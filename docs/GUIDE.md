# Using ZDM

## Add a download

Copy a link and press `Ctrl` `V` in ZDM, or press **Add a link**. ZDM asks the site and shows the name, the size and whether the file can be
paused. Then choose:

- **Category and folder.** ZDM suggests both from the kind of file.
- **Connections.** 8 is right for most sites. Fewer if a site refuses, more for a slow, far one.
- **Checksum.** If the site shows a SHA-256, paste it here. ZDM checks the finished file against it.

If the site doesn't answer you can add the link anyway; ZDM tries again several times.

### When you download a file again

ZDM knows a file by its link, or by its name and size.

- One that is still on its way isn't taken twice, and a paused one goes on where it was.
- For one you already have, ZDM asks. **Skip** keeps yours, **Replace** puts the new one in its place once it is complete, **Keep both** gives the
  new one another name. If the site has a newer one, ZDM says so.
- If you have deleted the file, it is simply downloaded again.

**Always do this, don't ask again** keeps your answer. **Settings**, **Downloads**, **When you already have a file** changes it.

## Add many links

Copy several links and press `Ctrl` `V`, or press **Add many**. For files that are numbered, write `[01-20]` where the number stands:
`https://site.example/part-[01-20].zip` is twenty files. `[a-f]` goes through letters. ZDM asks the site about each one, and you choose which
to take. Up to 500 at a time.

## Queues, for example for the night

A queue is a group in the list whose downloads only run in its hours. **Night** is there from the start: 02:00 to 07:00.

- Put a download in with a right-click, **Move to Night**, or choose it under **Start** when you add a link.
- When the hours are over, ZDM pauses what isn't finished and goes on the next time.
- **Start now** lets the whole queue run before its time. The play button of one download starts only that one, and takes it out of the queue.
- The pencil changes the name, the hours, the days and how many run at once. The computer must be on; the window can be closed.

## Files on a server

ZDM opens servers you can reach over SSH, such as a NAS, a web server or a Linux computer. Nextcloud and many storage boxes speak **WebDAV**: choose
that when you add one, and write the whole address they show in their settings, such as `https://nas.example.org/dav`. Files, downloads and uploads
work the same there; a terminal, status and Docker need SSH.

For **S3** write the address with the bucket, such as `https://s3.example.org/photos`, and the two keys. Without a bucket ZDM shows all of them, if
your keys may see them. S3 can't rename folders, and buckets are made and deleted where you rent them.

For **FTPS**, FTP with encryption, write an address such as `ftps://ftp.example.org`. ZDM doesn't speak FTP without encryption, because everybody
on the way could read your password. Most web hosts have both; ask yours for "FTP over TLS" or SFTP.
Over FTPS ZDM deletes only files and empty folders: many of these servers don't say clearly what is a link to somewhere else.

**A ZDM Server** of yours or of a friend: paste the invitation you got into the address, and press **Connect**. Your computer gets a key of its own
for this server, so there is no password. An invitation works once and for a week. It says which server it is for, and ZDM checks that.

If the server is yours, choose it under **Download to** when you add a link, or open one of its folders and press **Add a link** there. In the browser,
right-click a link and choose **Download with ZDM to…**. The server gets the file by itself, now or tonight, and your computer can
be off. Its page shows how far it is.

**From FileZilla:** press **From FileZilla** on the page with the servers. ZDM finds its list by itself, or you choose a file it has exported.
Before anything is added you see what comes along and what doesn't. Passwords move to the password store of your computer; those that FileZilla
has locked with a master password are asked for when you connect. ZDM uses FTP only with encryption, also for sites where FileZilla goes without.

Many a NAS has made its certificate itself. Then ZDM shows the fingerprint and asks once whether it is yours. For a server on the internet the
answer should be no: there it means that somebody may stand between you and it.

1. Press **Servers**, then **Add a server**. Write its address and your user name.
2. Choose how you sign in: a password, a key file, or the SSH agent of your computer.
3. The first time, ZDM shows the fingerprint of the server. Compare it with the one from whoever runs the server, then press **It matches,
   connect**. Until then nothing is sent.
4. Double-click opens a folder. Choose files or whole folders and press **Download**, or use the right mouse button.

These downloads work like all others: in parts, with pause, queues and the speed limit. When the connection breaks, ZDM signs in again by
itself. After a restart, ZDM connects by itself to servers that downloads wait for, if it knows how to sign in. Not to addresses without https: there
you press **Connect**, also after the connection broke, after five quiet minutes, or in another network.

**The key has changed?** Then ZDM stops and sends nothing. The server was set up again, or somebody stands between you and it. Ask first.

**Your password** goes into the password store of your computer, never into a file. With "Remember it" off, or on a computer without such a
store, ZDM asks again after each start.

Links inside of a chosen folder are left out, because they can lead in circles.

**Uploading:** drag files or folders from your file manager onto the list, or press **Upload**. ZDM asks before it replaces anything. A file
gets its real name on the server only when it has arrived whole, so nobody there sees half of one. Over SSH it keeps the time it was changed. On Linux with Wayland dragging doesn't work
yet; the button does.

**Sync:** makes a folder on your computer and one on the server alike, in the direction you choose. Press **Look** first: ZDM shows every file it
would send, delete or keep, and why. You can switch each one off. Nothing is touched until you press **Sync**.

- A file that is newer in the place it would go to is kept, unless you switch it on.
- Files that are only on the server are deleted only if you ask for it, and ZDM shows their names again before. Empty folders stay.
- On your computer sync deletes nothing, and over FTPS it deletes nothing on the server either.
- Links, folders ZDM can't read, and files that changed after the look are left alone. Only over FTPS a link to a folder can look like a folder:
  what you send into it lands where the link leads.
- WebDAV, S3 and FTPS servers only know when a file arrived there. If one is newer there and has the same size, ZDM takes it for the same file.

**New folder, rename, delete:** the button above the list, and the right mouse button. What is deleted on a server is gone at once.

**The terminal:** press **Terminal** above the files. It is a real one, for programs such as `vim` and `top` too.

- Choose words with the mouse. Copy with Ctrl+Shift+C and paste with Ctrl+Shift+V, on a Mac with Cmd+C and Cmd+V.
- The wheel or Shift+Page Up shows what is past.
- It goes on while you look at the files or the downloads. **Disconnect**, or closing ZDM, ends it and what runs in it.

**Status and Docker:** how busy a Linux server is, how full its disks are, and which containers run. The status
is read every three seconds, and only while you look at it. Containers have a log, and can be started and stopped.

**Space used:** what takes room in a folder, the largest first. Double-click looks into a folder. Nothing is deleted here.

## When something needs you

| It says | What to do |
|---|---|
| **Link expired** | Many sites give links that end after a while. Get a new one, and press the link button: ZDM goes on where it stopped |
| **The file changed** | The site has another version now. Resume starts it from the beginning, so two versions are never mixed |
| **Not enough space** | Free some, then press resume |
| **Checksum doesn't match** | The file isn't the one the site described. Resume fetches it again; if it stays wrong, don't open it |
| **No answer** | ZDM tried several times. Check the connection, then press resume |

## The browser extension

It hands downloads and links from the browser to ZDM. It isn't in the stores yet, so for now you add it by hand. Get it from the
[releases](https://github.com/AmerAlreyahi/zdm/releases), and start ZDM once before, so that the browser can find it.

**Chrome and Edge:** unpack `ZDM-Extension-…-chrome.zip` into a folder that stays where it is. Open `chrome://extensions` or
`edge://extensions`, switch on **Developer mode**, press **Load unpacked** and choose the folder.

**Firefox:** open `about:debugging#/runtime/this-firefox`, press **Load Temporary Add-on** and choose `ZDM-Extension-…-firefox.zip`. Firefox forgets it
when it closes: it only keeps what its own store has signed.

Then press the icon of ZDM in the browser and allow it to see downloads. **Settings**, **Browser** in ZDM shows which browsers have reached it.

- A download that ZDM can't take goes on in the browser. Nothing is lost.
- When ZDM takes one, a short notice beside the clock says so, unless ZDM is in front. Click it to see the download in the list.
- Press its icon for two switches: one for every download, one for the site in front.
- **!** on the icon means that ZDM is closed or not installed. Press it to start or get ZDM.
- Right-click a link for **Download with ZDM**, **Download with ZDM to…** and **Download all links**.

## On the command line

`zdm` asks the ZDM that is running, and starts it if there is none.

```
zdm add https://site.example/file.zip --wait      ends when the file is here, and prints where
zdm add <link> --to <folder> --queue Night
zdm list                                          --json for programs
zdm pause 3        zdm resume                     one by its number, or all
```

It ends with 0 when it worked, 1 when a download failed or was refused, 2 when the command isn't right, 3 when ZDM can't be reached.
The `.deb` puts it in your path. On Windows it lies in `%LOCALAPPDATA%\Programs\Zero Download Manager`, on a Mac in
`Zero Download Manager.app/Contents/MacOS`. The AppImage doesn't offer it.

## With the keyboard

`Tab` and `Shift` `Tab` go through all buttons and fields, `Enter` or `Space` presses, the arrows move a slider. On a Mac it is `Cmd` for `Ctrl`.

| Key | In the list of downloads | In the files of a server |
|---|---|---|
| `↑` `↓` | the row above or below | the same |
| `Shift` with them, `Ctrl` `A` | several, or all | the same |
| `Enter` | its page | opens the folder |
| `Backspace` | | the folder above |
| `F2` | | a new name |
| `Delete` | asks whether to remove it | asks whether to delete it |
| Menu key, or `Shift` `F10` | the menu, then `↑` `↓` and `Enter` | the same |

`Ctrl` `V` adds the link you copied, `Ctrl` `N` opens **Add a link**, `Ctrl` `F` goes to the search, and `Esc` closes what lies on top.

## Settings

Under **Downloads**: how many connections and downloads at once, a speed limit for everything together (in MB a second, empty for none), the
folder, whether each kind of file gets a folder of its own, what happens with a file you already have, and whether ZDM says when a download
starts. A change counts from the next download on; the limit counts at once.

**Rules for a site**: the files of a site can always go to the same folder, use fewer connections, or wait in a queue. A rule for `nasa.gov` also
counts for `images.nasa.gov`, unless that has one of its own. What you choose while adding a link counts more than a rule.

## New versions

ZDM looks once a day and shows a small box above the speed. **Restart now** fetches the new version, checks our signature, and starts it;
downloads go on by themselves. Installed by the package system of Linux? Then ZDM only tells you. You can switch the daily look off in
Settings.

## Good to know

- While a file is on its way it is called `name.zdmpart`. It gets its real name only when it is whole.
- A file with the same name is never overwritten: the new one becomes `name (2)`.
- **Can resume: No** means the site only sends whole files. A pause then starts over.
- Closing the window leaves ZDM beside the clock, and downloads go on. **Quit ZDM** in the menu of that icon ends it; downloads go on at the
  next start. On a desktop without such icons, closing the window ends ZDM.
- Removing a finished download from the list keeps the file, unless you say otherwise. Removing an unfinished one deletes its data.
