# ZDM extension

Hands downloads and links from the browser to Zero Download Manager on the same computer. Manifest V3, one source for
Chrome, Edge and Firefox. No network requests of its own, no account, no tracking.

## Build and try

    npm ci
    npm run check      # types, tests, then dist/chrome (also Edge) and dist/firefox

Chrome and Edge: load `dist/chrome` unpacked. Firefox: load `dist/firefox/manifest.json` as a temporary add-on.
Fonts and colours are taken from `design/` while building.

With real browsers, a small website and a stand-in for the bridge (none of your own profiles are used):

    npm i --no-save playwright-core@1.66.1
    CHROMIUM=<Chromium or Chrome for Testing> node e2e/chromium.mjs
    ZDM=<zdm-desktop> CHROMIUM=<Chromium> node e2e/real.mjs      the real ZDM, nothing standing in
    FIREFOX=<Firefox> node e2e/firefox.mjs

## What it must do

| ID | |
|---|---|
| Z-11.1 | Firefox: the download is cancelled after it began, only when ZDM has it; otherwise the file is kept |
| Z-11.2 | A stopped worker loses nothing: unanswered downloads go on, accepted ones are cancelled on the next start |
| Z-13.1 | The browser's download is cancelled only after ZDM answers that it has it; 5 seconds, then the browser goes on |
| Z-13.2 | Never caught: not http or https, private windows unless allowed, forms (POST), files under the chosen size |
| Z-13.3 | Every message has `v: 1` and an `id` the answer repeats; anything else is not an answer |
| Z-13.5 | The window shows connected, ZDM closed with a button that starts it, or ZDM not installed with a button that gets it. It looks again every 2 seconds. The icon has a mark after ZDM could not be reached, until it can |
| Z-13.6 | Everything can be switched off, or one site |
| Z-13.7 | Right-click "Download all links": all links on a page, filtered and sent together; the page is read only when the list is opened |
| Z-36 | Right-click "Download with ZDM to…": ZDM opens its window for the link, and asks whether it goes to this computer or to a ZDM Server. Only the link is sent, no sign-in |
| Z-13.8 | No window when ZDM takes a download, or when the browser goes on with it. Only a right-click "Download with ZDM" that ZDM didn't take is told, with "Use the browser" |
| Z-13.9 | English and Arabic, right to left. **The Arabic has not been read by a native speaker** |
| Z-13.10 | No inline script, no remote code, text from pages and from ZDM only set as text |
| Z-13.11 | The fewest permissions; cookies and sites only when the person allows them |

## Permissions

| Permission | Why |
|---|---|
| `downloads` | See a download start, cancel it once ZDM has it, "Use the browser" |
| `nativeMessaging` | Talk to ZDM on this computer |
| `storage` | The options; which downloads were being taken over |
| `contextMenus` | "Download with ZDM", "Download with ZDM to…", "Download all links" |
| `activeTab`, `scripting` | Read the links of the page in front, only when the person opens that list |
| `webRequest` | Notice that a form was sent, so its download is left alone. Nothing is blocked or changed |
| `cookies` (optional) | The sign-in of the one file being downloaded. Passed to ZDM, never stored or logged |
| `<all_urls>` (optional) | See forms and read that file's cookies, on any site |

Without `<all_urls>` **nothing is caught**: a form can't be told from a link, and sending a form's address to ZDM would
lose the file. The right-click menu and the link list work without it. Chrome and Firefox both take it as an optional
permission.

## Messages (for `bridge/`)

Native messaging, host `io.github.ameralreyahi.zdm`, one message and one answer per start of the bridge. The types are
in `src/protocol.ts`. The kind of a message is in `type`: `hello`, `add`, `addMany`, `open`.

    {"v":1,"id":"…","type":"hello","browser":"Firefox","version":"0.1.0"}   -> {"v":1,"id":"…","ok":true,"app":"0.1.0"}
    {"v":1,"id":"…","type":"add","url":"https://…", …}                      -> {"v":1,"id":"…","ok":true,"download":7}
    {"v":1,"id":"…","type":"addMany","links":[{"url":"…","name":"…"}],"page":"…"} -> {…,"ok":true,"count":2}
    {"v":1,"id":"…","type":"open","what":"download","download":7}           -> {…,"ok":true}
    refusal                                                                 -> {…,"ok":false,"reason":"…","message":"…"}

`hello` answers `ok: false` when ZDM isn't running. `version` is the extension's. The bridge's host file must allow the
Firefox id `zero-download-manager@ameralreyahi.github.io` and the Chrome and Edge ids the stores give.

## Known limits

- Firefox: a file that arrives before ZDM answers is kept, so there are two copies.
- If ZDM answers after 5 seconds, both download it.
- Private windows in Chrome and Edge send no sign-in.
