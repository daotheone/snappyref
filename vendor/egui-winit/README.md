# Vendored egui-winit

This is a copy of [egui-winit 0.36.2](https://crates.io/crates/egui-winit/0.36.2)
from the [egui](https://github.com/emilk/egui) repository, licensed under
MIT or Apache-2.0 (see LICENSE-MIT and LICENSE-APACHE). `Cargo.toml` at the
repo root points `egui-winit` at this directory through `[patch.crates-io]`.

## Local patches

The first is in `src/lib.rs`, inside the paste branch of `on_keyboard_input`.
Upstream only pushes `egui::Event::Paste` when the clipboard holds non-empty
text. The patched version always pushes `Paste`, with an empty string when
there is no text. SnappyRef uses that event as the paste trigger and then
reads the clipboard itself, so an image-only clipboard (no text) still pastes.

The second adds `ActionRequested::wants_paint` in `src/lib.rs`. It is this
crate's share of [egui#8571](https://github.com/emilk/egui/pull/8571), which
[vendor/eframe](../eframe/README.md) describes. It goes away with an egui
release that contains that change. The paste change stays.

The third is in `create_winit_window_attributes` in `src/lib.rs`. On Windows a
transparent viewport is created with `with_no_redirection_bitmap(true)`
(`WS_EX_NOREDIRECTIONBITMAP`). SnappyRef's Windows window is transparent and
presents through DirectComposition. Overlay mode makes it click-through, which
makes it a layered window, and a layered window with a redirection surface
shows that surface as opaque white through every see-through pixel. The style
can only be set when the window is created, so it cannot live in SnappyRef's
own code. `tests/overlay_window.rs` checks the created window's style. Keep
this patch on every egui bump.

The fourth is in the `ViewportCommand::Decorations` branch of
`process_viewport_command` in `src/lib.rs`. Upstream requests the
undecorated-window drop shadow whenever decorations go off outside full
screen. On Windows 11 that shadow comes with a rounded gray border. SnappyRef
drops decorations only for overlay, where the border would outline the
see-through window, so the patch never requests the shadow. Keep it while
overlay hides the title bar.

## Refreshing on an egui bump

Follow the shared [vendored-crate refresh procedure](../eframe/README.md#refreshing-the-vendored-crates).
It covers the local patches, including reapplying the screenshot patch until
an upstream release contains #8571. Reapply the no-redirection-surface and
no-shadow patches and run `cargo test --locked --test overlay_window` on
Windows.
