# What ZDM knows about you

Nothing leaves your computer except what a download needs. There is no account, no tracking, no ads and no crash report sent by itself.

| What | Where it goes |
|---|---|
| A link you add | To that site, like in a browser. The site sees your address and that you use ZDM |
| Your list of downloads and settings | A file in your own user folder, readable only by you. Links in it can hold tokens, so don't share it |
| Servers you add: address, user name and their public key | A file in your own user folder, readable only by you |
| The password of a server | To that server, after you have confirmed its key. Kept in the password store of your computer if you want that, never in a file |
| The question whether there is a newer version (from 0.1.0 on) | To GitHub, which sees your address. No data about you is added |
| A site's sign-in, when the browser extension hands a download over | Straight to ZDM on the same computer, for that one file. Only if you allowed it |

**The extension** reads the links of a page only when you open its list. It catches downloads only after you allow it, and never forms,
or private windows unless you say so.

**To delete everything:** remove your servers in ZDM, which also takes their passwords out of the password store. Then remove ZDM, then its folder: `%LOCALAPPDATA%\zdm` on Windows, `~/Library/Application Support/zdm` on macOS,
`~/.config/zdm` on Linux.
