# How ZDM is kept safe

These are conditions for release, not wishes. Reporting a problem: [SECURITY.md](../../SECURITY.md).

## Shared folders (ZDM Server)

1. Rights are checked on the server, for every request and every piece of a file, for each person and folder. Whoever is removed is out at once. A new person gets nothing until the owner gives it.
2. Nothing leads out of a shared folder: Linux itself follows every way from an open handle and refuses links and ways out in the same step
   (`openat2`, Linux 5.6 or newer; on an older one nothing is shared). A test changes folders for links as fast as it can while files are
   read and written, and must find no way out. Without the protection the same test finds one at once.
3. Whole drives, user folders and system folders can't be shared: a file put where programs start by themselves would run.
4. Deleted files go to a bin for 30 days. The owner can forbid deleting and set an end date for a person.
5. Only ordinary permissions can be set from outside, never run-as-owner.
6. The log says who read, wrote and deleted what. Nobody can erase it from outside.
7. Without ZerOS, the server's page asks for a second step at sign-in, and slows down wrong passwords.
8. Passwords are kept only as Argon2id, invitations only as their trace, and one works once and for a week. After five wrong tries an address
   waits for an hour. Nobody is told whether a name exists.
9. The server answers only SFTP: no shell, no commands, no ways to other computers. Whoever doesn't say who they are is out after 30 seconds.
10. The page always needs its key, which stands in a file only the server's own user can read. It is only on the server itself, unless somebody says
    that https and another sign-in stand before it, as in ZerOS; the key is needed there too, since nobody can prove that a question came that way. What people are called is shown as text, never as part of the page, and nothing from elsewhere
    runs in it. Passwords and invitations are shown once and never again.
11. An invitation carries the fingerprint of its server, and ZDM says nothing secret before that fits. The key of a computer is made there, lies in a
    file only that person can read, never leaves it, and is deleted with the server.
12. Only the owner lets the server download something, on its page or from ZDM, and only over http and https. From ZDM no link leads into the
    network of the server, or a stolen computer of the owner would open it. A file comes into a hidden place that nobody from outside can
    name, and moves to its folder in one step when it is whole, never over another one. A site can't send the server into its own network:
    addresses at home, and all in the same network as the server, work only where the owner has written them, and the server itself never. What is checked is the very address it connects to.
13. The key for Jellyfin and the password for Transmission lie in the server's own files and go only to the address the owner has written, never
    along to another one. The page never shows them again. Only the owner hands over magnet links, on the page: where a torrent connects to is
    up to Transmission.

## Everywhere

- Passwords and keys live in the system's own store, never in files, logs or this repository. Without a store they are asked for each time.
- A server shows its key before it is told anything. A person compares the fingerprint of a new one; a changed one stops the connection.
- What a server writes in the terminal stays in its picture: it can't read or change the clipboard, the window or anything else here. Pasted
  text loses its hidden control characters.
- WebDAV: the password goes only to the address the person gave. ZDM follows no redirect there, checks certificates like a browser, and warns
  before it uses an address without https. It never signs in to such a one by itself: in another network anybody could answer.
  Such a connection also ends when it breaks, after five quiet minutes, or when this computer gets another address, and only a person can
  begin it again. What remains: without https nothing can prove who answers. That is why ZDM warns.
- FTP only with TLS, for the commands and for the files, and only to the computer that was signed in to. A name with a line break in it, which
  would begin another command, is refused.
- Over FTP only files and empty folders are deleted. Some servers call a link to a folder a folder, and whoever empties that deletes files
  somewhere else. FTP has no question that tells for sure, so ZDM doesn't try.
- Where a server can't move over another file, the old one steps aside first and goes only when the new one is in its place. Whatever breaks, a
  whole file is left.
- Sync deletes and replaces only files a person has seen in the list, each only if it still has the same size and time, never a folder, and nothing on this
  computer. Where it isn't certain that a file is missing here (a link, a folder that can't be read), its namesake there stays. An empty folder
  here deletes nothing: its disk may just not be there. Files that come here can't leave the chosen folder, by a name or through a link, and
  get the mark of files from the internet. An FTP server may call a link to a folder a folder: files that are sent into it land where it
  leads. ZDM can't tell, so it only replaces files that were in the list. S3 can only be asked before the sending begins: what changes there meanwhile is replaced.
- S3: the secret key is never sent, only signatures made with it, and always over https.
- A certificate the system doesn't vouch for is shown to a person before the password is sent. Only this very certificate counts from then on.
- Names of folders and containers never become a part of a command on a server: the command reads them as a line. Containers must also
  follow Docker's own rule for names.
- A password goes only into the usual sign-in or one hidden question, and once. Nothing is signed or believed with SHA-1.
- An upload has a name of its own and is private until it is whole. A new file is as
  private as it is here, a replaced one keeps who may read it. Neither uploading nor deleting follows a link that was put in the place of a file.
  One gap is left by SFTP itself, which can't check and delete in one step: while a folder is emptied it is checked four times a second, and
  whoever may write around it could swap it in between.
- Names that lead out of a folder on the server are not shown. Files are saved here only by the engine, which cleans every name for all three
  systems, also of `\`, `C:` and the names Windows keeps for devices.
- A browser hands over a site's sign-in for one file. It is deleted when the file is here. No network port is opened for this.
- Updates are believed because of our signature, not because of where they come from.
- Nothing about people is collected.
- Every change: known holes in libraries, licences, secrets and the code itself are scanned. Paths, invitations and messages are fuzzed.
- Before 1.0: a review of all code, then a penetration test by someone who didn't write it.
