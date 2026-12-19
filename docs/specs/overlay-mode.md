# Spec: Windows overlay mode

Status: implemented and verified on Windows hardware, with the checks listed under Remaining work still open. Everything below is the agreed design; it was settled with the user in a grilling session and is already in the code.

## Problem Statement

Artists keep SnappyRef open as a reference board while they paint, model or trace in another app. The window already has "Always on top", but the board's background, sidebar and chrome still cover the work underneath, and every click on the board steals focus from the painting app. Users want their reference images to float over the app they're working in, partly see-through, without getting in the way of the mouse, and to switch back to editing the board instantly.

## Solution

On Windows, a new **overlay mode**. Pressing **Ctrl+Shift+O** from any app floats the active board's images over the desktop: the board background disappears entirely, images draw at an adjustable opacity, mouse and keyboard input pass straight through to the app underneath, and the window stays on top. **Ctrl+Shift+Up/Down** change the opacity while overlay is on. Pressing Ctrl+Shift+O again brings the board back exactly as it was. Overlay never survives a restart, so the app can never reopen as a window you can't click. macOS has no overlay mode and shows no overlay controls.

## User Stories

1. As an artist on Windows, I want to press Ctrl+Shift+O while my painting app is focused, so that my references appear over my canvas without switching windows.
2. As an artist, I want the board background to disappear in overlay, so that only my reference images sit over my work.
3. As an artist, I want the background to be truly invisible, not a key colour, so that rotated and scaled images keep smooth edges.
4. As an artist, I want annotations, group frames, selection outlines and loading placeholders hidden in overlay, so that only the imported images show.
5. As an artist, I want images drawn semi-transparent in overlay, so that I can trace or compare against what's underneath.
6. As an artist, I want overlay opacity to start at 60%, so that the first overlay is usable without setup.
7. As an artist, I want Ctrl+Shift+Up and Ctrl+Shift+Down to change opacity in 10% steps while overlay is on, so that I can tune it without leaving my painting app.
8. As an artist, I want opacity limited to between 10% and 100%, so that the overlay can never become fully invisible.
9. As an artist, I want my chosen opacity remembered between sessions, so that the next overlay starts where the last one ended.
10. As an artist, I want an Opacity field in Settings, so that I can set an exact level while editing the board.
11. As an artist, I want clicks and keystrokes to pass through the overlay, so that I can't accidentally move or select references while working.
12. As an artist, I want the overlay to stay on top of other windows, so that my references don't disappear behind my painting app.
13. As an artist, I want to press Ctrl+Shift+O again to leave overlay, so that I can edit the board and come back.
14. As an artist, I want my sidebar, search, open menus' state and status line to come back exactly as they were, so that leaving overlay doesn't lose my place.
15. As an artist who uses Always on top, I want my own setting restored when I leave overlay, so that overlay doesn't change my window preferences.
16. As an artist, I want overlay to always be off when SnappyRef starts, so that I'm never stuck with a window I can't click.
17. As an artist whose other app already uses Ctrl+Shift+O, I want SnappyRef to refuse to enter overlay and tell me why, so that I'm never trapped in overlay with no way out.
18. As an artist whose graphics driver can't draw a see-through window, I want overlay refused with an explanation, so that I don't get a broken half-overlay.
19. As an artist, I want overlay refused while a dialog is open, so that I don't hide a question the app is waiting on.
20. As an artist, I want an Overlay switch in Settings showing its shortcut, so that I can discover the feature.
21. As an artist, I want the Keys page to list the overlay hotkeys, so that I can learn them.
22. As an artist, I want the opacity hotkeys held only while overlay is on, so that other apps keep Ctrl+Shift+Up/Down the rest of the time.
23. As an artist, if another app holds the opacity hotkeys, I want overlay to still work and to be told to use Settings instead, so that a conflict on a secondary key doesn't block the feature.
24. As an artist, I want image loads, detail upgrades and AI-control edits to keep landing during overlay, so that the overlay shows the current board.
25. As a macOS user, I want no overlay controls at all, so that I'm not shown a feature that can't work.
26. As an AI client using SnappyRef's MCP server, I want `set_settings` to accept `overlay` and `overlay_opacity`, so that I can show references to the user over their app.
27. As an AI client, I want `get_settings` to report `overlay` and `overlay_opacity`, so that I know the current state.
28. As an AI client, I want an overlay request refused with the reason and nothing else changed, when the platform lacks overlay or overlay can't start, so that a failed call has no side effects.
29. As a user an AI turned overlay on for, I want Ctrl+Shift+O to always get me out, so that an AI can never trap me.
30. As an artist, I want the window's title bar hidden in overlay, and my images to stay exactly where they were on screen as it hides and returns, so that nothing but my references sits over my work.

## Implementation Decisions

- **Overlay is a session mode, not a setting.** The app holds an "overlay active" flag that is never persisted. Only the opacity level is a saved workspace setting (`overlay_opacity`, default 0.6, clamped to 0.1–1.0 and rounded to whole percent; older libraries without the field load the default).
- **Platform seam: an `OverlayHost` trait** owned by the platform layer:
  - whether the platform supports overlay at all,
  - why overlay can't start right now (or none),
  - hotkeys pressed since the last poll (`Toggle`, `OpacityUp`, `OpacityDown`),
  - turn the opacity hotkeys on or off with overlay (returns a warning if they're taken),
  - keep the native window in step each frame.

  Non-Windows platforms get an `Unsupported` host. The real Windows host is installed at app creation from the eframe creation context.
- **Windows hotkeys** are registered with `RegisterHotKey` (no window) on a dedicated thread with its own message loop, because winit's loop drops thread messages. The thread forwards hotkeys over a channel and wakes egui with `request_repaint`, since the click-through window never gets focus. Ctrl+Shift+O is registered for the app's lifetime, without auto-repeat. Ctrl+Shift+Up/Down are registered only while overlay is on, and auto-repeat (holding a key keeps stepping).
- **Real transparency:** on Windows the window is always created transparent, and the wgpu setup prefers the DirectX 12 adapter, presenting through DirectComposition (`Dx12SwapchainKind::DxgiFromVisual`), the swapchain kind that supports per-pixel alpha (verified in wgpu 30's source). Vulkan comes first in wgpu's adapter order and its Windows swapchains are opaque, hence the custom adapter selector, which falls back to any adapter. If the active adapter isn't DirectX 12, overlay reports itself unavailable. **This renderer change applies to every Windows session**, not only during overlay. Outside overlay the app clears to its opaque background, so it looks as before.
- **No colour key.** The user explicitly rejected the colour-key fallback. If per-pixel transparency is unavailable, overlay refuses.
- **Click-through and always on top** go through egui viewport commands (`MousePassthrough`, `WindowLevel`). The window level is "always on top" while overlay is on or the user's setting is on; leaving overlay reapplies the user's setting. Winit makes a click-through window `WS_EX_LAYERED`, so the Windows host gives it layer attributes at full alpha once the style lands; otherwise a layered window shows nothing.
- **No redirection surface.** A layered window normally keeps a GDI redirection surface under its DirectComposition content, and that surface shows opaque white through every see-through pixel. On real hardware this made the first overlay white. The vendored egui-winit therefore creates a transparent window with `WS_EX_NOREDIRECTIONBITMAP`, which can only be set at creation. Every Windows session already presents through DirectComposition, so nothing else used the surface.
- **Opacity is drawn per image, not set on the window.** The canvas has a presentation, `Board` or `Overlay { opacity }`. In overlay the canvas skips the background, groups, annotations, placeholders, selection and editing aids, and paints only loaded images. The native image pass carries a per-instance opacity, and egui meshes and SVGs use a tint.
- **Title bar:** overlay sends `ViewportCommand::Decorations(false)` with its other window commands, and leaving sends `Decorations(true)`. Without the frame, the window's content area grows and moves (on a maximised 1920x1080 window, from 1920x1057 at y=23 to 1920x1080 at y=0), and the canvas is anchored to that area's centre, so every image would jump. For half a second after each toggle the app cancels any move of the canvas centre on screen by panning the other way. Later moves are the user's, and images move with the window as before. The frameless size is never saved as the window size. The vendored egui-winit never requests the frameless drop shadow, which on Windows 11 would outline the see-through window with a gray border.
- **App frame in overlay:** only the canvas renders (input blocked), plus residency LOD dispatch and debounced persistence. The sidebar, search palette, context menu, status line and dialogs aren't drawn but keep their state (the context menu is closed on entry). The clear colour is fully transparent.
- **Refusal order:** host reason (toggle hotkey taken, or no DirectX 12 see-through surface), then "Close the open dialog before turning on overlay". The first-launch Semantic Search prompt counts as a dialog.
- **Sidebar:** the General page gets an "Overlay" switch (turn-on only, since the sidebar is hidden during overlay), an "Opacity" percent field and a one-line explanation, shown only when the host supports overlay. The Keys page gains an "Overlay (work in any app)" group listing the three hotkeys. New icons: Overlay and Opacity.
- **MCP `set_settings`:** new optional `overlay` (bool) and `overlay_opacity` (number). Refusals (platform unsupported, or overlay can't start) are checked before any field changes, matching the existing atomic behaviour for unknown fields. `get_settings` reports both. Tool schema descriptions say "Windows only".

## Testing Decisions

- **Good tests** drive the app at the boundary users and processes cross: global hotkeys in, and out come window commands, the clear colour, the canvas presentation, painted shapes, saved settings and MCP replies. They use literal expected values, never values computed by the code under test, and pair every absence assertion with a positive case.
- **Main seam: the `OverlayHost` trait.** A `FakeOverlayHost` in the app test support lets tests press hotkeys, make overlay unavailable and read whether the app holds the opacity keys. No other new seam.
- **App tests:** enter and leave restore the board (passthrough on and off, window level back to the user's choice, title bar hidden and back), images keep their screen position while the title bar hides and returns but move with a later user move of the window, the frameless size is not saved, the refusal changes nothing and shows the reason, opacity steps clamp at 100% and 10% and survive a restart while overlay itself doesn't, and the sidebar is hidden and comes back (kittest full-app harness).
- **Canvas test:** the overlay presentation paints exactly one shape, the image mesh, tinted to the overlay opacity. The board presentation paints the background and other shapes. This follows the existing shape-order test in the canvas render tests.
- **MCP tests:** turning overlay on and off with opacity clamping, and atomic refusal off Windows and when the hotkey is taken. These follow the existing `set_settings` tests. The MCP drive validator script and its unit test also know the new fields.
- **Inspect scenario `overlay-mode`** (registered in the scenario runner): drives the hotkeys through the fake host and asserts raw frame alpha: 0 on empty canvas, 153 on the image at 60% and 204 at 80%, with no transparent pixels on the board before and after. The artifact PNGs composite premultiplied pixels a second time, so the overlay frames look darker than on screen; trust the alpha facts.
- **Native window test:** `tests/overlay_window.rs` (Windows only, its own process because winit allows one event loop per process) creates the real transparent window, makes it click-through as overlay does, and asserts the window is layered, click-through and has no redirection surface.
- **Feature map:** `docs/skills/inspect/features/overlay.md` documents the entry points, coverage and gaps.

## Remaining work

Checked on Windows 11 (NVIDIA, DirectX 12) after the redirection-surface fix:

- the board looks as before with the DirectX 12 + DirectComposition renderer
- Ctrl+Shift+O, with another app focused, makes the background see-through with smooth image edges
- clicks reach the app underneath, and the window stays visible and on top while layered
- Ctrl+Shift+Up steps opacity (60% to 80%), and the level survives a restart
- leaving overlay restores click-through, the window level and a maximised window
- fmt, clippy `-D warnings` and the full test suite pass on Windows

Still open:

1. On Windows: startup time against `main` (perf-profiling), resize flashes, the hotkeys over a full-screen app, holding an opacity key to repeat, and the refusal when another app holds Ctrl+Shift+O (covered by app tests, not yet by hand).
2. One un-maximise was seen on entering overlay before the fix (a maximised window came back 960x640); it did not reproduce afterwards. Watch for it.
3. Run the full repo checks from AGENTS.md on macOS (clippy `-D warnings` for macOS hasn't been run; the non-Windows code path was only checked on Linux).

## Out of Scope

- Overlay on macOS (or Linux).
- A colour-key transparency fallback.
- Temporary interaction while in overlay (for example hold a key to click). Overlay is always fully click-through.
- A UI for remapping the overlay hotkeys.
- Per-image or per-board overlay opacity.

## Further Notes

- On Linux, `cargo clippy -D warnings` and some tests already fail on `main` (Linux isn't a shipping target). Building there also needs libjpeg-turbo 3 and a local onnxruntime 1.24.2, because the ort-sys CDN may be blocked.
- The Windows code was type-checked and clippy-clean on `x86_64-pc-windows-gnu` (with `DOCS_RS=1 --no-default-features` to skip the native-library builds), but has never run.
