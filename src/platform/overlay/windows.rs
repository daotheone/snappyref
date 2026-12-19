//! Windows overlay host. Global hotkeys live on their own thread with its own
//! message queue: RegisterHotKey without a window posts WM_HOTKEY to the
//! registering thread, and winit's loop would drop thread messages.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey,
    VK_DOWN, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetMessageW, GetWindowLongPtrW, LWA_ALPHA, MSG, PM_NOREMOVE, PeekMessageW,
    PostThreadMessageW, SetLayeredWindowAttributes, WM_APP, WM_HOTKEY, WM_USER, WS_EX_LAYERED,
};

use super::{OverlayHost, OverlayHotkey};

const TOGGLE_ID: i32 = 1;
const OPACITY_UP_ID: i32 = 2;
const OPACITY_DOWN_ID: i32 = 3;
const REGISTER_OPACITY_KEYS: u32 = WM_APP + 1;
const UNREGISTER_OPACITY_KEYS: u32 = WM_APP + 2;
const REPLY_TIMEOUT: Duration = Duration::from_secs(1);

pub(super) fn configure_native_options(options: &mut eframe::NativeOptions) {
    // The vendored egui-winit creates a transparent window without a
    // redirection surface; see vendor/egui-winit/README.md.
    options.viewport = std::mem::take(&mut options.viewport).with_transparent(true);
    let mut setup = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup
        .instance_descriptor
        .backend_options
        .dx12
        .presentation_system = eframe::wgpu::Dx12SwapchainKind::DxgiFromVisual;
    // Vulkan comes before DirectX 12 in wgpu's adapter order, and its Windows
    // swapchains are opaque. Prefer DirectX 12; any other adapter still runs
    // the app, with overlay reported unavailable.
    setup.native_adapter_selector = Some(Arc::new(|adapters, _surface| {
        adapters
            .iter()
            .find(|adapter| adapter.get_info().backend == eframe::wgpu::Backend::Dx12)
            .or_else(|| adapters.first())
            .cloned()
            .ok_or_else(|| "No graphics adapter found".to_owned())
    }));
    options.wgpu_options.wgpu_setup = eframe::egui_wgpu::WgpuSetup::CreateNew(setup);
}

enum Reply {
    Started { thread_id: u32, toggle: bool },
    OpacityKeys(bool),
}

struct HotkeyThread {
    thread_id: u32,
    pressed: Receiver<OverlayHotkey>,
    replies: Receiver<Reply>,
}

pub(super) struct WindowsOverlayHost {
    hotkeys: Option<HotkeyThread>,
    toggle_held: bool,
    transparent: bool,
    hwnd: Option<isize>,
    active: bool,
    layered_ready: bool,
}

impl WindowsOverlayHost {
    pub(super) fn install(cc: &eframe::CreationContext<'_>) -> Self {
        let transparent = cc
            .wgpu_render_state
            .as_ref()
            .is_some_and(|state| state.adapter.get_info().backend == eframe::wgpu::Backend::Dx12);
        let hwnd = cc
            .window_handle()
            .ok()
            .and_then(|handle| match handle.as_raw() {
                RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
                _ => None,
            });
        let (hotkeys, toggle_held) = match spawn_hotkey_thread(cc.egui_ctx.clone()) {
            Some((thread, toggle_held)) => (Some(thread), toggle_held),
            None => (None, false),
        };
        Self {
            hotkeys,
            toggle_held,
            transparent,
            hwnd,
            active: false,
            layered_ready: false,
        }
    }

    fn hwnd(&self) -> Option<HWND> {
        self.hwnd.map(|hwnd| HWND(hwnd as *mut _))
    }
}

impl OverlayHost for WindowsOverlayHost {
    fn supported(&self) -> bool {
        true
    }

    fn unavailable_reason(&self) -> Option<String> {
        if !self.toggle_held {
            return Some(
                "Overlay needs Ctrl+Shift+O, and another app holds it. Free it there and \
                 restart SnappyRef."
                    .to_owned(),
            );
        }
        if !self.transparent {
            return Some(
                "Overlay needs a DirectX 12 graphics driver that can draw a see-through window."
                    .to_owned(),
            );
        }
        None
    }

    fn take_hotkeys(&mut self) -> Vec<OverlayHotkey> {
        self.hotkeys
            .as_ref()
            .map(|thread| thread.pressed.try_iter().collect())
            .unwrap_or_default()
    }

    fn set_active(&mut self, active: bool) -> Option<String> {
        self.active = active;
        self.layered_ready = false;
        let thread = self.hotkeys.as_ref()?;
        let message = if active {
            REGISTER_OPACITY_KEYS
        } else {
            UNREGISTER_OPACITY_KEYS
        };
        let posted =
            unsafe { PostThreadMessageW(thread.thread_id, message, WPARAM(0), LPARAM(0)).is_ok() };
        if !active {
            return None;
        }
        let held = posted
            && loop {
                match thread.replies.recv_timeout(REPLY_TIMEOUT) {
                    Ok(Reply::OpacityKeys(held)) => break held,
                    Ok(Reply::Started { .. }) => continue,
                    Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                        break false;
                    }
                }
            };
        (!held).then(|| {
            "Another app holds Ctrl+Shift+Up or Down. Set opacity in Settings instead.".to_owned()
        })
    }

    /// winit marks a click-through window WS_EX_LAYERED. A layered window
    /// shows nothing until it has layer attributes, so give it full alpha
    /// once the style lands; overlay opacity is drawn per image instead.
    fn sync_window(&mut self) {
        if !self.active || self.layered_ready {
            return;
        }
        let Some(hwnd) = self.hwnd() else {
            return;
        };
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        if style & WS_EX_LAYERED.0 as isize == 0 {
            return;
        }
        self.layered_ready =
            unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA) }.is_ok();
    }
}

fn spawn_hotkey_thread(ctx: egui::Context) -> Option<(HotkeyThread, bool)> {
    let (pressed_tx, pressed) = mpsc::channel();
    let (reply_tx, replies) = mpsc::channel();
    std::thread::Builder::new()
        .name("snappyref-overlay-hotkeys".to_owned())
        .spawn(move || run_hotkey_thread(&ctx, &pressed_tx, &reply_tx))
        .ok()?;
    match replies.recv_timeout(REPLY_TIMEOUT).ok()? {
        Reply::Started { thread_id, toggle } => Some((
            HotkeyThread {
                thread_id,
                pressed,
                replies,
            },
            toggle,
        )),
        Reply::OpacityKeys(_) => None,
    }
}

fn run_hotkey_thread(
    ctx: &egui::Context,
    pressed: &Sender<OverlayHotkey>,
    replies: &Sender<Reply>,
) {
    let mut msg = MSG::default();
    // Creates this thread's message queue before anyone posts to it.
    unsafe {
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
    }
    let thread_id = unsafe { GetCurrentThreadId() };
    let toggle = register(TOGGLE_ID, MOD_NOREPEAT, u32::from(b'O'));
    if replies.send(Reply::Started { thread_id, toggle }).is_err() {
        return;
    }
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        match msg.message {
            WM_HOTKEY => {
                let hotkey = match msg.wParam.0 as i32 {
                    TOGGLE_ID => OverlayHotkey::Toggle,
                    OPACITY_UP_ID => OverlayHotkey::OpacityUp,
                    OPACITY_DOWN_ID => OverlayHotkey::OpacityDown,
                    _ => continue,
                };
                if pressed.send(hotkey).is_err() {
                    return;
                }
                // The window is click-through and unfocused: nothing else
                // wakes the app to apply the hotkey.
                ctx.request_repaint();
            }
            REGISTER_OPACITY_KEYS => {
                // Holding a step key keeps stepping, so these repeat.
                let up = register(OPACITY_UP_ID, HOT_KEY_MODIFIERS(0), u32::from(VK_UP.0));
                let down = register(OPACITY_DOWN_ID, HOT_KEY_MODIFIERS(0), u32::from(VK_DOWN.0));
                let _ = replies.send(Reply::OpacityKeys(up && down));
            }
            UNREGISTER_OPACITY_KEYS => unsafe {
                let _ = UnregisterHotKey(None, OPACITY_UP_ID);
                let _ = UnregisterHotKey(None, OPACITY_DOWN_ID);
            },
            _ => {}
        }
    }
}

/// Registers Ctrl+Shift+`key` for this thread. False when another app holds it.
fn register(id: i32, extra: HOT_KEY_MODIFIERS, key: u32) -> bool {
    unsafe { RegisterHotKey(None, id, MOD_CONTROL | MOD_SHIFT | extra, key) }.is_ok()
}
