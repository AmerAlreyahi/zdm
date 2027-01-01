# Into the stores

What each store asks, ready to paste. Mozilla and Microsoft take no fee, Google takes 5 US dollars once.

| Store | File from the release | Where |
|---|---|---|
| Firefox | `ZDM-Extension-…-firefox.zip` | https://addons.mozilla.org/developers/ |
| Chrome | `ZDM-Extension-…-chrome-store.zip` | https://chrome.google.com/webstore/devconsole |
| Edge | `ZDM-Extension-…-chrome-store.zip` | https://partner.microsoft.com/dashboard/microsoftedge |

`ZDM-Extension-…-chrome.zip` is for adding by hand. Its fixed key gives it the ID that ZDM knows.

## The order for Chrome and Edge

1. Upload the file and save it as a draft. **Don't publish yet.**
2. Copy the ID the store shows, 32 letters, into `CHROME` in `desktop/src/bridge.rs`. ZDM answers only the IDs that stand there.
3. Release that ZDM.
4. Publish the extension.

Firefox takes the ID from the file, so it can be published at any time.

## Texts

**Name:** Zero Download Manager

**Short:** Hands downloads and links from the browser to Zero Download Manager on this computer.

**Long:**

> Zero Download Manager (ZDM) is a free, open source download manager for Windows, macOS and Linux. This extension connects your browser to it.
>
> - Press download as always, and ZDM takes over the large files: in parts, with pause and resume, also after a restart.
> - Right-click a link to download it with ZDM, or choose which of your own servers gets it.
> - Right-click a page to see all its links, filter them, and send the ones you want.
> - Switch it off for single sites.
>
> If ZDM isn't running or can't take a file, your browser downloads it as usual. Nothing is lost.
>
> You need the ZDM program on this computer. Everything stays on it: no account, no tracking, no ads.

**Category:** Productivity (Chrome, Edge), Download Management (Firefox). **Licence:** MIT.

**Home page:** https://github.com/AmerAlreyahi/zdm · **Privacy:** https://github.com/AmerAlreyahi/zdm/blob/main/docs/PRIVACY.md

**Single purpose (Chrome):** Hand downloads and links from the browser to the Zero Download Manager program on the same computer.

## Why each permission

| Permission | Why |
|---|---|
| `downloads` | To see that a download starts, and to cancel it in the browser once ZDM has it |
| `nativeMessaging` | To talk to the ZDM program on this computer. It is the only place anything is sent to |
| `storage` | The options of this extension |
| `contextMenus` | "Download with ZDM", "Download with ZDM to…" and "Download all links" |
| `activeTab`, `scripting` | To read the links of the page in front, only when the person opens that list |
| `webRequest` | To notice that a form was sent, so that its download is left to the browser. Nothing is blocked or changed |
| `cookies`, optional | A site may give a file only to people who signed in. The cookies of that one address go to ZDM for that one file, and are never stored |
| All sites, optional | Downloads can come from any site. Asked only when the person switches catching on |

**Remote code:** no. **Data, Chrome and Edge:** authentication information, web history and user activity, each only to ZDM on the same computer.
None is sold, used for anything else, or used for credit.

## For the reviewers

- Without the ZDM program the window of the extension says "Get the ZDM app" and downloads stay in the browser. ZDM is at
  https://github.com/AmerAlreyahi/zdm/releases.
- The scripts are bundled from TypeScript with esbuild, not minified. Mozilla asks for the source: give it the source of the release from GitHub.
  To build it with Node 24: `cd extension && npm ci && npm run build`, then `dist/firefox` is what was uploaded, but for the licence.
