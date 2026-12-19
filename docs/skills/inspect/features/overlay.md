# Overlay mode

On Windows, overlay mode floats the active board's images over other apps.
The window clears to see-through, images draw at a shared opacity, clicks and
keys pass through to the app underneath, and the window stays on top. Global
hotkeys run it because the window never has focus while it is on. Overlay is
a session mode: it is never saved, so every launch opens on the board. Its
opacity is a saved setting. macOS has no overlay and shows no overlay controls.

## Sub-features

- `overlay-toggle` uses Ctrl+Shift+O, a global hotkey SnappyRef holds while it
  runs, so it works with any app focused. It turns overlay on and off. On,
  the canvas paints only loaded images: no background, annotations, group
  frames, selection or loading placeholders. The title bar hides, and the
  images keep their screen position while it hides and returns. The sidebar,
  search palette, status line and dialogs are hidden but keep their state.
  Off, the title bar returns and the window returns to the user's Always on
  top setting.
- `overlay-opacity` uses Ctrl+Shift+Up and Ctrl+Shift+Down while overlay is
  on. Each press steps 10%, between 10% and 100%, and saves the level. These
  two hotkeys are held only during overlay. The Settings "Opacity" field sets
  the same level.
- `overlay-refusal` keeps overlay off and shows why in the status line when
  another app holds Ctrl+Shift+O, when the GPU path cannot draw a see-through
  window (anything but DirectX 12), or while a dialog is open.

## How to get to it (user POV)

- Press Ctrl+Shift+O in any app.
- Settings, General, Window: the "Overlay" switch and the "Opacity" field.
  The Keys page lists the three overlay hotkeys under "Overlay".
- An AI client calls `set_settings` with `overlay` and `overlay_opacity`. See
  [AI control](./ai-control.md). Off Windows the call is refused.

## Driving it with inspect

Preconditions:

- `doctor.sh` exits 0.

- **Toggle and opacity.** Run `run-scenario.sh overlay-mode`. A fake overlay
  host stands in for the Windows one. The board is seeded with an image, an
  arrow and the Settings sidebar open. The scenario presses the toggle and two
  opacity-up hotkeys through the host, then the toggle again. Assertions read
  raw frame alpha: 0 on empty canvas, 153 on the image at 60%, 204 at 80%,
  and no transparent pixels on the board before and after. Frames are
  `board`, `overlay`, `overlay-80` and `board-again`.
- Rust tests in `src/app/tests/overlay.rs` cover the window commands, the
  restored Always on top level, the refusal, saved opacity across a restart,
  and the hidden sidebar. `src/app/tests/control.rs` covers `set_settings`.

## Gotchas

- No scenario proves the native window. `tests/overlay_window.rs` checks its
  style on Windows: click-through makes it layered, and it has no redirection
  surface. Without that, see-through pixels show opaque white. Whether pixels
  really come out see-through, and whether Windows delivers the global
  hotkeys, still needs a check on Windows with
  [use-windows](../../use-windows/SKILL.md).
- Artifact frames composite the raw frame over the board background as if it
  were unpremultiplied, so overlay frames look darker than on screen. Trust
  the alpha facts.
- On Windows the renderer now prefers the DirectX 12 adapter and presents
  through DirectComposition for every session, overlay or not.
- The first-launch Semantic Search prompt counts as a dialog, so overlay
  waits for it.
