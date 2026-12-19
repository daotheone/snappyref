//! Overlay mode's window plumbing. Overlay is a Windows feature: the window
//! clears to transparent, ignores the mouse, and answers system-wide hotkeys
//! because it never has keyboard focus while clicks pass through it.
//! Elsewhere the host reports overlay as unsupported and the app hides it.

use eframe::egui;

#[cfg(target_os = "windows")]
mod windows;

/// Global hotkeys. They reach SnappyRef whichever app has focus.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OverlayHotkey {
    /// Ctrl+Shift+O, held while SnappyRef runs.
    Toggle,
    /// Ctrl+Shift+Up, held only while overlay is on.
    OpacityUp,
    /// Ctrl+Shift+Down, held only while overlay is on.
    OpacityDown,
}

/// What the app needs from the platform to run overlay mode.
pub(crate) trait OverlayHost {
    /// False where overlay does not exist. The app then shows no overlay
    /// controls and refuses overlay requests.
    fn supported(&self) -> bool;

    /// Why overlay cannot start on this machine right now, or None when it
    /// can. Overlay must never start without a way back out of it.
    fn unavailable_reason(&self) -> Option<String>;

    /// Hotkeys pressed since the last call, oldest first.
    fn take_hotkeys(&mut self) -> Vec<OverlayHotkey>;

    /// Holds the opacity hotkeys while overlay is on and releases them when
    /// it ends. Returns a message when another app holds them; overlay still
    /// runs because the toggle hotkey still leaves it.
    fn set_active(&mut self, active: bool) -> Option<String>;

    /// Keeps the native window in step with overlay once winit has applied
    /// this frame's viewport commands.
    fn sync_window(&mut self) {}
}

/// Overlay on platforms without it.
pub(crate) struct Unsupported;

pub(crate) const UNSUPPORTED_MESSAGE: &str = "Overlay mode is available on Windows only";

impl OverlayHost for Unsupported {
    fn supported(&self) -> bool {
        false
    }

    fn unavailable_reason(&self) -> Option<String> {
        Some(UNSUPPORTED_MESSAGE.to_owned())
    }

    fn take_hotkeys(&mut self) -> Vec<OverlayHotkey> {
        Vec::new()
    }

    fn set_active(&mut self, _active: bool) -> Option<String> {
        None
    }
}

/// The host for the window `cc` created.
pub(crate) fn install(cc: &eframe::CreationContext<'_>) -> Box<dyn OverlayHost> {
    #[cfg(target_os = "windows")]
    {
        Box::new(windows::WindowsOverlayHost::install(cc))
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = cc;
        Box::new(Unsupported)
    }
}

/// On Windows the window is created see-through and the renderer presents
/// through DirectComposition, the DirectX 12 path whose swapchain carries
/// per-pixel alpha. Outside overlay the app clears to its opaque background,
/// so the window looks as before.
pub(crate) fn configure_native_options(options: &mut eframe::NativeOptions) {
    #[cfg(target_os = "windows")]
    windows::configure_native_options(options);
    #[cfg(not(target_os = "windows"))]
    let _ = options;
}

/// Window commands that turn overlay on or off. Always on top follows
/// `always_on_top || active`, so leaving overlay restores the user's setting.
/// The title bar and frame hide with overlay, so only images float.
pub(crate) fn window_commands(active: bool, always_on_top: bool) -> [egui::ViewportCommand; 3] {
    let level = if active || always_on_top {
        egui::viewport::WindowLevel::AlwaysOnTop
    } else {
        egui::viewport::WindowLevel::Normal
    };
    [
        egui::ViewportCommand::MousePassthrough(active),
        egui::ViewportCommand::WindowLevel(level),
        egui::ViewportCommand::Decorations(!active),
    ]
}
