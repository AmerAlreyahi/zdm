# Taking part

Thank you for helping. Small, clear changes are the easiest to say yes to.

**A fault?** Open an issue: what you did, what happened, what you expected, your system and the ZDM version. Leave out private links: a
link can hold a password.

**An idea?** Open an issue before you build it. The plan is in [docs/roadmap.json](docs/roadmap.json).

**A security hole?** Not in an issue, please: [SECURITY.md](SECURITY.md).

## Building

Rust (the version in `rust-toolchain.toml` comes by itself), a C compiler, Python 3, and Node 22.18 or later for the extension.
The libraries for Linux are in the [README](README.md#try-it).

    cargo run -p zdm-desktop                        the window
    cargo run -p zdm-core --example get -- <link> <folder>   the engine alone
    npm --prefix extension run build                the extension

One line checks everything, the same as on GitHub. It is `gate` in [sdlc.json](sdlc.json):

    sh -c "$(python3 -c 'import json;print(json.load(open("sdlc.json"))["gate"])')"

## What we look for

- A test that fails without your change.
- `core` knows nothing about windows. Colours and sizes live only in `ui-kit`, words only in `desktop/src/words.rs`.
- No `unsafe`. New libraries only when a few lines won't do, under a licence that goes with MIT.
- Words a person understands. No codes, no blame.
- How it looks is decided in [design/](design/README.md) first.

What you send is under the [MIT licence](LICENSE) of this project.
