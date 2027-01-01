# Zero Download Manager (ZDM): agent guide

A download manager in Rust and Iced, with ZDM Server and a browser extension. 0.1.0 is out since 29 December 2026.
Readme pictures: `cargo test -p zdm-desktop pictures -- --ignored` (`PICTURE=Main` in front draws one page), then scale them to 1440 in `docs/images/`.
Roadmap: `docs/roadmap.json`. **This repository is public.**

Start of every session: read `AGENTS.local.md` (gitignored), then `docs/internal/NEXT_SESSION.md` (gitignored).

## Never
- Commit anything private: people, companies, hosts, machine paths, where code came from, open security holes. Those go in the gitignored files.
- Release a version that can't update itself, or change the format of `latest.json` after 0.1.0.
- Open a file in a shared folder by name after checking it. See `docs/security/SECURITY.md`.

## Architecture
See `ARCHITECTURE.md`. Parts: `core`, `protocol`, `service`, `ui-kit`, `desktop`, `server`, `cli`, `extension`.

## Commands
    Gate:      the `gate` line in sdlc.json (design, format, lints, tests)
    Run:       cargo run -p zdm-desktop
    Pictures:  design/README.md

## Owner decisions (25 December 2026)
- **Approved:** the design, the brief and the roadmap.
- **Name:** Zero Download Manager. ZDM is the short form. In stores, installers and on the web always the full name: another download manager
  is called ZDM.
- **Product:** three parts: ZDM, ZDM Server, ZDM extension. ZDM works without the others. A ZDM Server is one of the servers in the list.
- **Open source**, all of it, under the MIT licence, and free until 1.0. Only parts whose licence allows MIT come in: no GPL code.
- **Browsers:** Chrome, Edge and Firefox. Never Safari.
- **Search:** "Find" stays beside the filters and also finds finished downloads.
- **Look:** nine themes, six dark (Iris, Sapphire, Emerald, Graphite, Copper, Rose) and three light (Mist, Sand, Mint), in exactly these
  colours: no pictures in them, no second colour. A soft gradient behind the page is a choice, off at first (1 January 2027). Simple motion, no
  glass.
- **Nothing runs over its edge:** no text leaves its card, button, tab or window, in any language, in the smallest window, with names and errors as
  long as people have them (1 January 2027). `bounds.rs` looks at every page; a new page or dialog belongs into `screens.rs` so that it is seen.
- **Downloads:** the app opens on them; queues are groups in the list. Choose by click, Ctrl, Shift or a drawn box, then right-click. Chosen
  rows are rounded. The summary sits on the side or at the bottom, percentage first.
- **One download:** one card with 8 parts, the percentage in the exact centre and the whole file, both sides the same size, no lines between.
- **Sidebar:** a tree with icons: categories under Downloads, the queues, places under Servers (1 January 2027).
- **Top bar:** search in the centre, large, no frame, no shortcut text, the same space above and below.
- **Files on servers:** one list with drag in, right-click and Download, not two panes. Sync is a tab of a server.
- **Settings:** a page with tabs, the chosen one underlined. Servers has a tab of its own, where it can be switched off as a whole; never under
  Appearance (1 January 2027).
- **Many languages**, not only Arabic, after 0.1.0 as an update (28 December 2026). Each language is a file of its own, so that different models
  can write them; what a file leaves out is shown in English.
- **Missing extension:** tell the person and give the link, but not as a banner across the page.
- **Files show their real icon** where the system gives one, otherwise their type.

## Domain quirks
- Firefox has no `downloads.onDeterminingFilename`; a download can only be cancelled after it began.
- An extension can't be seen from outside the browser. ZDM only knows whether it has ever called.
