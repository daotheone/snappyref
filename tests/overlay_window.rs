//! The real Windows window overlay mode turns click-through. A layered window
//! that keeps a redirection surface shows it as opaque white behind every
//! see-through pixel, so overlay never became see-through. This runs in its own
//! process because winit allows one event loop per process.
#![cfg(windows)]

use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowLongPtrW, WS_EX_LAYERED, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TRANSPARENT,
};
use winit::application::ApplicationHandler;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::platform::windows::EventLoopBuilderExtWindows as _;

/// (layered, click-through, no redirection surface)
type Style = (bool, bool, bool);

#[derive(Default)]
struct OverlayWindow {
    board: Option<Style>,
    overlay: Option<Style>,
}

fn style(window: &winit::window::Window) -> Style {
    let RawWindowHandle::Win32(handle) = window.window_handle().unwrap().as_raw() else {
        panic!("a Windows window has a Win32 handle");
    };
    let style = unsafe { GetWindowLongPtrW(HWND(handle.hwnd.get() as *mut _), GWL_EXSTYLE) };
    let has = |flag: u32| style & flag as isize != 0;
    (
        has(WS_EX_LAYERED.0),
        has(WS_EX_TRANSPARENT.0),
        has(WS_EX_NOREDIRECTIONBITMAP.0),
    )
}

impl ApplicationHandler for OverlayWindow {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.overlay.is_some() {
            return;
        }
        // SnappyRef's Windows viewport is transparent (platform::overlay).
        let viewport = egui::ViewportBuilder::default()
            .with_visible(false)
            .with_transparent(true);
        let attributes =
            egui_winit::create_winit_window_attributes(&egui::Context::default(), viewport);
        let window = event_loop.create_window(attributes).unwrap();
        self.board = Some(style(&window));
        // What ViewportCommand::MousePassthrough(true) does on entering overlay.
        window.set_cursor_hittest(false).unwrap();
        self.overlay = Some(style(&window));
        event_loop.exit();
    }

    fn window_event(
        &mut self,
        _: &ActiveEventLoop,
        _: winit::window::WindowId,
        _: winit::event::WindowEvent,
    ) {
    }
}

#[test]
fn click_through_overlay_window_has_no_redirection_surface() {
    let mut app = OverlayWindow::default();
    EventLoop::builder()
        .with_any_thread(true)
        .build()
        .unwrap()
        .run_app(&mut app)
        .unwrap();
    assert_eq!(app.board, Some((false, false, true)));
    assert_eq!(app.overlay, Some((true, true, true)));
}
