# Libraries with a fix of our own

Each change is marked `ZDM:` in the code. To compare, look at the same version in `~/.cargo/registry`.

| Library | Version | Licence | What is different | Can go when |
|---|---|---|---|---|
| `iced_tiny_skia` | 0.14.1 | MIT, in its folder | `src/engine.rs`, `draw_quad`: a shadow is drawn only inside the part that is being redrawn. Before, dialogs turned black on computers without a graphics card | Iced has the same fix |
| `winit` | 0.30.13 | Apache-2.0, in its folder | Windows only. `event_loop.rs`: no freeze when the taskbar is built again; no waiting after the last window closed; a press on the edge of a full-size window no longer blocks moving it. `window.rs`: a full-size window is pulled down at its top edge. The taskbar gets the icon inside the program, where iced gives none. Examples, tests and docs are left out | Iced uses winit 0.31 |
