# Libraries with a fix of our own

| Library | Version | Licence | What is different | Can go when |
|---|---|---|---|---|
| `iced_tiny_skia` | 0.14.1 | MIT, in its folder | `src/engine.rs`, `draw_quad`: a shadow is drawn only inside the part that is being redrawn. Before, dialogs turned black on computers without a graphics card | Iced has the same fix |

Each change is marked `ZDM:` in the code. To compare: `cargo download iced_tiny_skia==0.14.1` or the copy in `~/.cargo/registry`.
